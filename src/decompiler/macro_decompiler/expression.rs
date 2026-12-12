use std::collections::{BTreeMap, BTreeSet};

use crate::util;

pub fn get_expression_from_flags(
    flags: &BTreeMap<String, String>,
    value_groups: &BTreeMap<String, BTreeSet<String>>,
) -> String {
    let mut expressions = Vec::new();
    for (flag, value) in flags {
        let is_bool = value_groups
            .get(flag)
            .map(|g| g.len() == 2 && g.contains("Off") && g.contains("On"))
            .unwrap_or(false);

        if is_bool {
            let mut key = flag.clone();
            if let Some(stripped) = key.strip_prefix("f_") {
                key = stripped.to_string();
            }
            let macro_name = util::generate_flag_name_macro(&key, "", true);
            if value == "Off" {
                expressions.push(format!("!defined({})", macro_name));
            } else {
                expressions.push(format!("defined({})", macro_name));
            }
        } else if flag == "pass" {
            let macro_name = util::generate_pass_name_macro(value);
            expressions.push(format!("defined({})", macro_name));
        } else {
            let mut key = flag.clone();
            if let Some(stripped) = key.strip_prefix("f_") {
                key = stripped.to_string();
            }
            let macro_name = util::generate_flag_name_macro(&key, value, false);
            expressions.push(format!("defined({})", macro_name));
        }
    }
    expressions.join(" && ")
}

#[derive(Debug, Clone)]
enum ExprNode {
    Atom(String),
    Not(Box<ExprNode>),
    And(Vec<ExprNode>),
    Or(Vec<ExprNode>),
}

impl ExprNode {
    fn from_raw(raw: &str) -> Self {
        let trimmed = raw.trim();
        let or_parts: Vec<&str> = trimmed.split(" || ").collect();
        if or_parts.len() > 1 {
            return ExprNode::Or(or_parts.into_iter().map(ExprNode::from_raw).collect());
        }
        let and_parts: Vec<&str> = trimmed.split(" && ").collect();
        if and_parts.len() > 1 {
            return ExprNode::And(and_parts.into_iter().map(ExprNode::from_raw).collect());
        }
        if let Some(rest) = trimmed.strip_prefix('!') {
            return ExprNode::Not(Box::new(ExprNode::Atom(rest.to_string())));
        }
        ExprNode::Atom(trimmed.to_string())
    }

    fn simplify(&self, flag_groups: &BTreeMap<String, BTreeSet<String>>) -> Self {
        match self {
            ExprNode::Atom(s) => ExprNode::Atom(s.clone()),
            ExprNode::Not(inner) => match inner.simplify(flag_groups) {
                ExprNode::Not(x) => *x,
                other => ExprNode::Not(Box::new(other)),
            },
            ExprNode::And(children) => {
                let mut flat: Vec<ExprNode> = Vec::new();
                for c in children {
                    match c.simplify(flag_groups) {
                        ExprNode::And(sub) => flat.extend(sub),
                        other => flat.push(other),
                    }
                }
                // Deduplicate
                let mut unique: Vec<ExprNode> = Vec::new();
                for item in flat {
                    if !unique.iter().any(|u| u.canonical() == item.canonical()) {
                        unique.push(item);
                    }
                }
                if unique.len() == 1 {
                    unique.pop().unwrap()
                } else {
                    ExprNode::And(unique)
                }
            }
            ExprNode::Or(children) => {
                let mut flat: Vec<ExprNode> = Vec::new();
                for c in children {
                    match c.simplify(flag_groups) {
                        ExprNode::Or(sub) => flat.extend(sub),
                        other => flat.push(other),
                    }
                }

                // Deduplicate
                let mut unique: Vec<ExprNode> = Vec::new();
                for item in flat {
                    if !unique.iter().any(|u| u.canonical() == item.canonical()) {
                        unique.push(item);
                    }
                }

                // Factor common terms across OR branches: (A && B) || (A && C) => A && (B || C)
                let conjunctions: Vec<Vec<ExprNode>> = unique
                    .iter()
                    .map(|u| match u {
                        ExprNode::And(sub) => sub.clone(),
                        other => vec![other.clone()],
                    })
                    .collect();

                if conjunctions.len() > 1 {
                    let first_set: Vec<String> =
                        conjunctions[0].iter().map(|n| n.canonical()).collect();
                    let common_keys: Vec<String> = first_set
                        .into_iter()
                        .filter(|k| {
                            conjunctions[1..]
                                .iter()
                                .all(|conj| conj.iter().any(|n| &n.canonical() == k))
                        })
                        .collect();

                    if !common_keys.is_empty() {
                        let mut common_nodes = Vec::new();
                        for k in &common_keys {
                            if let Some(node) =
                                conjunctions[0].iter().find(|n| &n.canonical() == k)
                            {
                                common_nodes.push(node.clone());
                            }
                        }

                        let mut remainders = Vec::new();
                        for conj in &conjunctions {
                            let rem: Vec<ExprNode> = conj
                                .iter()
                                .filter(|n| !common_keys.contains(&n.canonical()))
                                .cloned()
                                .collect();
                            if rem.is_empty() {
                                // A || (A && B) == A
                                return if common_nodes.len() == 1 {
                                    common_nodes.pop().unwrap()
                                } else {
                                    ExprNode::And(common_nodes)
                                }
                                .simplify(flag_groups);
                            } else if rem.len() == 1 {
                                remainders.push(rem[0].clone());
                            } else {
                                remainders.push(ExprNode::And(rem));
                            }
                        }

                        let or_rem = ExprNode::Or(remainders).simplify(flag_groups);
                        // If or_rem simplifies to True (Atom("1")), just return common_nodes
                        if or_rem.canonical() == "1" {
                            return if common_nodes.len() == 1 {
                                common_nodes.pop().unwrap()
                            } else {
                                ExprNode::And(common_nodes)
                            };
                        }
                        common_nodes.push(or_rem);
                        return ExprNode::And(common_nodes).simplify(flag_groups);
                    }
                }

                // Check complementary pairs: A || !A => 1
                for item in &unique {
                    if let ExprNode::Not(inner) = item {
                        if unique.iter().any(|u| u.canonical() == inner.canonical()) {
                            return ExprNode::Atom("1".to_string());
                        }
                    }
                }

                // Check complete flag group coverage: all values in a group OR'd together => 1
                let atom_names: BTreeSet<String> = unique
                    .iter()
                    .filter_map(|u| match u {
                        ExprNode::Atom(s) => Some(s.clone()),
                        _ => None,
                    })
                    .collect();

                for group in flag_groups.values() {
                    if !group.is_empty() && group.is_subset(&atom_names) {
                        let remaining: Vec<ExprNode> = unique
                            .into_iter()
                            .filter(|u| match u {
                                ExprNode::Atom(s) => !group.contains(s),
                                _ => true,
                            })
                            .collect();
                        if remaining.is_empty() {
                            return ExprNode::Atom("1".to_string());
                        }
                    }
                }

                if unique.len() == 1 {
                    unique.pop().unwrap()
                } else {
                    ExprNode::Or(unique)
                }
            }
        }
    }

    fn canonical(&self) -> String {
        match self {
            ExprNode::Atom(s) => s.clone(),
            ExprNode::Not(inner) => format!("!{}", inner.canonical()),
            ExprNode::And(children) => {
                let mut parts: Vec<String> = children.iter().map(|c| c.canonical()).collect();
                parts.sort();
                format!("({})", parts.join(" && "))
            }
            ExprNode::Or(children) => {
                let mut parts: Vec<String> = children.iter().map(|c| c.canonical()).collect();
                parts.sort();
                format!("({})", parts.join(" || "))
            }
        }
    }

    fn format_glsl(&self, parent_is_and: bool) -> String {
        match self {
            ExprNode::Atom(s) => s.clone(),
            ExprNode::Not(inner) => match inner.as_ref() {
                ExprNode::Atom(s) => format!("!{}", s),
                other => format!("!({})", other.format_glsl(false)),
            },
            ExprNode::And(children) => {
                let parts: Vec<String> = children.iter().map(|c| c.format_glsl(true)).collect();
                parts.join(" && ")
            }
            ExprNode::Or(children) => {
                let parts: Vec<String> = children.iter().map(|c| c.format_glsl(false)).collect();
                let joined = parts.join(" || ");
                if parent_is_and {
                    format!("({})", joined)
                } else {
                    joined
                }
            }
        }
    }
}

pub fn simplify_expression(
    raw_expression: &str,
    flag_groups: &BTreeMap<String, BTreeSet<String>>,
) -> String {
    if raw_expression.is_empty() {
        return String::new();
    }
    let ast = ExprNode::from_raw(raw_expression);
    let simplified = ast.simplify(flag_groups);
    if simplified.canonical() == "1" {
        return String::new();
    }
    simplified.format_glsl(false)
}

pub fn format_expression(expression: &str, is_inverted: bool) -> String {
    let mut expr = expression.trim().to_string();
    if is_inverted {
        let mut can_invert = false;
        if let Some(rest) = expr.strip_prefix('!') {
            expr = rest.to_string();
            can_invert = true;
        } else if !expr.contains("&&") && !expr.contains("||") {
            expr = format!("!{}", expr);
            can_invert = true;
        }

        if can_invert {
            if let Some(inner) = expr
                .strip_prefix("!defined(")
                .and_then(|s| s.strip_suffix(')'))
            {
                return format!("#ifndef {}", inner);
            } else if let Some(inner) = expr
                .strip_prefix("defined(")
                .and_then(|s| s.strip_suffix(')'))
            {
                return format!("#ifdef {}", inner);
            }
            return format!("#if {}", expr);
        } else {
            return format!("#if !({})", expr);
        }
    }

    if let Some(inner) = expr
        .strip_prefix("!defined(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return format!("#ifndef {}", inner);
    } else if let Some(inner) = expr
        .strip_prefix("defined(")
        .and_then(|s| s.strip_suffix(')'))
    {
        return format!("#ifdef {}", inner);
    }

    format!("#if {}", expr)
}
