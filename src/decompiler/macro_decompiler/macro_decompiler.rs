use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::decompiler::macro_decompiler::expression::{
    format_expression, get_expression_from_flags, simplify_expression,
};
use crate::decompiler::macro_decompiler::hash_util::sha256_str;
use crate::decompiler::macro_decompiler::post_process::post_process_code;
use crate::decompiler::macro_decompiler::pre_process::pre_process_code;
use crate::decompiler::macro_decompiler::sequence_alignment::{align_sequences, Sequence};
use crate::util;

#[derive(Debug, Clone)]
pub struct InputVariant {
    pub flags: BTreeMap<String, String>,
    pub code: String,
}

fn build_flag_groups(
    variants: &[InputVariant],
) -> (
    BTreeMap<String, BTreeSet<String>>,
    BTreeMap<String, BTreeSet<String>>,
) {
    let mut value_groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for v in variants {
        for (k, val) in &v.flags {
            value_groups.entry(k.clone()).or_default().insert(val.clone());
        }
    }

    let mut macro_groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (flag, values) in &value_groups {
        let is_bool = values.len() == 2 && values.contains("Off") && values.contains("On");
        if is_bool {
            continue;
        }
        let mut macros = BTreeSet::new();
        for val in values {
            let m = if flag == "pass" {
                util::generate_pass_name_macro(val)
            } else {
                let key = flag.strip_prefix("f_").unwrap_or(flag);
                util::generate_flag_name_macro(key, val, false)
            };
            macros.insert(format!("defined({})", m));
        }
        if macros.len() > 1 {
            macro_groups.insert(flag.clone(), macros);
        }
    }

    (value_groups, macro_groups)
}

fn extract_used_macros(code: &str) -> HashSet<String> {
    static RE_MACRO: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?:#ifdef|#ifndef|defined\s*\()\s*([A-Z0-9_]+)").unwrap());
    let mut used = HashSet::new();
    for caps in RE_MACRO.captures_iter(code) {
        if let Some(m) = caps.get(1) {
            used.insert(m.as_str().to_string());
        }
    }
    used
}

pub fn restore_code(
    variants: &[InputVariant],
    remove_versions: bool,
    process_shaders: bool,
    search_timeout: f64,
) -> (HashSet<String>, String) {
    if variants.is_empty() {
        return (HashSet::new(), String::new());
    }

    let (value_groups, macro_groups) = build_flag_groups(variants);

    // Group identical shader outputs by SHA-256 hash
    let mut unique_codes: Vec<String> = Vec::new();
    let mut hash_to_idx: HashMap<[u8; 32], usize> = HashMap::new();
    let mut grouped_expressions: Vec<Vec<String>> = Vec::new();

    for variant in variants {
        let processed = pre_process_code(&variant.code, true, remove_versions);
        let h = sha256_str(&processed);
        let expr = get_expression_from_flags(&variant.flags, &value_groups);

        if let Some(&idx) = hash_to_idx.get(&h) {
            if !expr.is_empty() && !grouped_expressions[idx].contains(&expr) {
                grouped_expressions[idx].push(expr);
            }
        } else {
            let idx = unique_codes.len();
            hash_to_idx.insert(h, idx);
            unique_codes.push(processed);
            grouped_expressions.push(if expr.is_empty() {
                Vec::new()
            } else {
                vec![expr]
            });
        }
    }

    // Build sequences for alignment
    let mut sequences: Vec<Sequence> = Vec::with_capacity(unique_codes.len());
    for (code, exprs) in unique_codes.into_iter().zip(grouped_expressions.into_iter()) {
        let lines: Vec<String> = code.lines().map(|l| l.to_string()).collect();
        sequences.push(Sequence {
            lines,
            flags: exprs,
        });
    }

    let aligned = align_sequences(&sequences, search_timeout);

    let mut output_lines: Vec<String> = Vec::new();
    let mut prev_condition: Option<String> = None;

    for (lines, exprs) in aligned {
        if lines.is_empty() {
            continue;
        }

        let raw_expr = exprs.join(" || ");
        let simplified = simplify_expression(&raw_expr, &macro_groups);

        if simplified.is_empty() {
            if prev_condition.is_some() {
                output_lines.push("#endif".to_string());
                prev_condition = None;
            }
            output_lines.extend(lines);
        } else {
            if let Some(ref prev) = prev_condition {
                if prev == &simplified {
                    output_lines.extend(lines);
                    continue;
                } else {
                    output_lines.push("#endif".to_string());
                }
            }
            output_lines.push(format_expression(&simplified, false));
            output_lines.extend(lines);
            prev_condition = Some(simplified);
        }
    }

    if prev_condition.is_some() {
        output_lines.push("#endif".to_string());
    }

    let mut restored = output_lines.join("\n");
    if process_shaders {
        restored = post_process_code(&restored, true);
    }

    let used_macros = extract_used_macros(&restored);
    (used_macros, restored)
}
