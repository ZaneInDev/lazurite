use anyhow::{anyhow, Result};
use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::sync::Mutex;

use crate::material::platform::ShaderPlatform;

// Reading binary files.
pub fn read_u64<R: Read>(r: &mut R) -> Result<u64> {
    Ok(r.read_u64::<LittleEndian>()?)
}

pub fn read_u32<R: Read>(r: &mut R) -> Result<u32> {
    Ok(r.read_u32::<LittleEndian>()?)
}

pub fn read_bool<R: Read>(r: &mut R) -> Result<bool> {
    Ok(r.read_u8()? != 0)
}

pub fn read_u8<R: Read>(r: &mut R) -> Result<u8> {
    Ok(r.read_u8()?)
}

pub fn read_u16<R: Read>(r: &mut R) -> Result<u16> {
    Ok(r.read_u16::<LittleEndian>()?)
}

pub fn read_array<R: Read>(r: &mut R) -> Result<Vec<u8>> {
    let len = r.read_u32::<LittleEndian>()? as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn read_string<R: Read>(r: &mut R) -> Result<String> {
    let bytes = read_array(r)?;
    String::from_utf8(bytes).map_err(|e| anyhow!("Invalid UTF-8 string: {}", e))
}

// Writing binary files.
pub fn write_u64<W: Write>(w: &mut W, val: u64) -> Result<()> {
    w.write_u64::<LittleEndian>(val)?;
    Ok(())
}

pub fn write_u32<W: Write>(w: &mut W, val: u32) -> Result<()> {
    w.write_u32::<LittleEndian>(val)?;
    Ok(())
}

pub fn write_bool<W: Write>(w: &mut W, val: bool) -> Result<()> {
    w.write_u8(if val { 1 } else { 0 })?;
    Ok(())
}

pub fn write_u8<W: Write>(w: &mut W, val: u8) -> Result<()> {
    w.write_u8(val)?;
    Ok(())
}

pub fn write_u16<W: Write>(w: &mut W, val: u16) -> Result<()> {
    w.write_u16::<LittleEndian>(val)?;
    Ok(())
}

pub fn write_array<W: Write>(w: &mut W, val: &[u8]) -> Result<()> {
    w.write_u32::<LittleEndian>(val.len() as u32)?;
    w.write_all(val)?;
    Ok(())
}

pub fn write_string<W: Write>(w: &mut W, val: &str) -> Result<()> {
    write_array(w, val.as_bytes())
}

pub fn format_definition_name(name: &str) -> String {
    static RE_LOWER_UPPER: Lazy<Regex> = Lazy::new(|| Regex::new(r"([a-z]+)([A-Z])").unwrap());
    static RE_UPPER_UPPER_LOWER: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"([A-Z]+)([A-Z][a-z])").unwrap());
    static RE_DIGIT_ALPHA: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\d+)([a-zA-Z])").unwrap());

    let s = RE_LOWER_UPPER.replace_all(name, "${1}_${2}");
    let s = RE_UPPER_UPPER_LOWER.replace_all(&s, "${1}_${2}");
    let s = RE_DIGIT_ALPHA.replace_all(&s, "${1}_${2}");
    s.to_uppercase()
}

pub fn generate_flag_name_macro(key: &str, value: &str, is_bool: bool) -> String {
    if is_bool {
        format_definition_name(key)
    } else {
        format_definition_name(&format!("{}__{}", key, value))
    }
}

pub fn generate_pass_name_macro(name: &str) -> String {
    let formatted = format_definition_name(name);
    if formatted.ends_with("_PASS") {
        formatted
    } else {
        format!("{}_PASS", formatted)
    }
}

pub fn insert_header_comment(code: &str, comment: &str) -> String {
    if code.starts_with("#version") {
        if let Some(pos) = code.find('\n') {
            let (first, rest) = code.split_at(pos + 1);
            return format!("{}\n{}\n\n{}", first, comment, rest);
        }
    }
    format!("{}\n\n{}", comment, code)
}

pub fn insert_version_directive(code: &str, platform: ShaderPlatform) -> String {
    static RE_VERSION: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^\s*#\s*version\s+").unwrap());
    if !RE_VERSION.is_match(code) {
        let p_name = platform.name();
        let mut version_string = p_name[p_name.len().saturating_sub(3)..].to_string();
        if matches!(platform, ShaderPlatform::ESSL_300 | ShaderPlatform::ESSL_310) {
            version_string.push_str(" es");
        }
        return format!("#version {}\n{}", version_string, code);
    }
    code.to_string()
}

pub fn generate_shader_header_comment(comment_data: &BTreeMap<String, Vec<String>>) -> String {
    let mut lines = vec!["/*".to_string()];
    for (label, values) in comment_data {
        lines.push(format!("* {}:", label));
        for value in values {
            lines.push(format!("* - {}", value));
        }
        lines.push("*".to_string());
    }
    if lines.last().map(|s| s == "*").unwrap_or(false) {
        lines.pop();
    }
    lines.push("*/".to_string());
    lines.join("\n")
}

pub fn hash_murmur2a(data: &[u8], seed: u32) -> u32 {
    const M: u32 = 0x5BD1E995;
    const R: u32 = 24;

    let mmix = |mut h: u32, mut k: u32| -> u32 {
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
        h
    };

    let l = data.len() as u32;
    let mut h = seed;

    let chunks = data.len() / 4;
    for i in 0..chunks {
        let idx = i * 4;
        let k = u32::from_le_bytes([data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]);
        h = mmix(h, k);
    }

    let rem = data.len() % 4;
    let mut t: u32 = 0;
    for i in (1..=rem).rev() {
        t ^= (data[i + chunks * 4 - 1] as u32) << ((i - 1) * 8);
    }

    h = mmix(h, t);
    h = mmix(h, l);

    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;

    h
}

pub fn hash_fnv1_64(s: &str) -> u64 {
    const OFFSET: u64 = 0xCBF29CE484222325;
    const PRIME: u64 = 0x100000001B3;

    let mut hash = OFFSET;
    for b in s.as_bytes() {
        hash = hash.wrapping_mul(PRIME);
        hash ^= *b as u64;
    }
    hash
}

#[allow(dead_code)]
pub fn get_output_binding_signature(
    named_fragment_outputs: &[String],
    sort_intermediate_hashes: bool,
) -> u32 {
    let mut hashes: Vec<u64> = named_fragment_outputs
        .iter()
        .map(|x| hash_fnv1_64(x))
        .collect();

    if sort_intermediate_hashes {
        hashes.sort_unstable();
    }

    let mut data = Vec::with_capacity(hashes.len() * 8);
    for h in hashes {
        // Python: hash.to_bytes(8, 'big')[::-1] == little-endian bytes
        data.extend_from_slice(&h.to_le_bytes());
    }

    hash_murmur2a(&data, 0)
}

static RECONSTRUCT_CACHE: Lazy<Mutex<HashMap<u32, Option<Vec<String>>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

pub fn reconstruct_fragment_outputs(output_binding_signature: u32) -> Option<Vec<String>> {
    if let Ok(cache) = RECONSTRUCT_CACHE.lock() {
        if let Some(cached) = cache.get(&output_binding_signature) {
            return cached.clone();
        }
    }

    let result = if output_binding_signature == 0 {
        Some(Vec::new())
    } else {
        const INDICES_TO_CHECK: usize = 8;
        const MAX_FRAGMENT_OUTPUTS: usize = 4;
        let mut found = None;

        'outer: for binding_count in 1..MAX_FRAGMENT_OUTPUTS {
            let total_combinations = INDICES_TO_CHECK.pow(binding_count as u32);
            for i in 0..total_combinations {
                let mut data = Vec::with_capacity(binding_count * 8);
                let mut packed = i;
                for _ in 0..binding_count {
                    let index = packed % INDICES_TO_CHECK;
                    let h = hash_fnv1_64(&format!("Color{}", index));
                    data.extend_from_slice(&h.to_le_bytes());
                    packed /= INDICES_TO_CHECK;
                }

                if hash_murmur2a(&data, 0) == output_binding_signature {
                    let mut named_outputs = Vec::with_capacity(binding_count);
                    let mut packed = i;
                    for _ in 0..binding_count {
                        let index = packed % INDICES_TO_CHECK;
                        named_outputs.push(format!("Color{}", index));
                        packed /= INDICES_TO_CHECK;
                    }
                    found = Some(named_outputs);
                    break 'outer;
                }
            }
        }
        found
    };

    if let Ok(mut cache) = RECONSTRUCT_CACHE.lock() {
        cache.insert(output_binding_signature, result.clone());
    }

    result
}
