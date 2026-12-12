use anyhow::{anyhow, Result};
use std::collections::BTreeMap;

use crate::material::format_version::FormatVersion;
use crate::material::platform::ShaderPlatform;

#[derive(Debug, Clone)]
pub struct SupportedPlatforms {
    pub platforms: BTreeMap<ShaderPlatform, bool>,
}

impl Default for SupportedPlatforms {
    fn default() -> Self {
        Self::new()
    }
}

impl SupportedPlatforms {
    pub fn new() -> Self {
        let mut platforms = BTreeMap::new();
        for p in ShaderPlatform::all() {
            platforms.insert(p, true);
        }
        Self { platforms }
    }

    fn validate_bit_string(bit_string: &str, length: usize) -> Result<()> {
        if bit_string.chars().any(|c| c != '0' && c != '1') {
            return Err(anyhow!(
                "Error: Invalid characters in the supported platforms bit field \"{}\"",
                bit_string
            ));
        }
        if bit_string.len() != length {
            return Err(anyhow!(
                "Error: Platform bit string of unexpected size {} (expected {})",
                bit_string.len(),
                length
            ));
        }
        Ok(())
    }

    fn format_bit_string(bit_string: &str, length: usize) -> String {
        let truncated = if bit_string.len() > length {
            &bit_string[..length]
        } else {
            bit_string
        };
        if truncated.len() < length {
            format!("{:0>width$}", truncated, width = length)
        } else {
            truncated.to_string()
        }
    }

    pub fn parse_bit_string(&mut self, bit_string: &str, format: FormatVersion) -> Result<()> {
        let platform_list = ShaderPlatform::get_list(format);
        let length = platform_list.len();
        Self::validate_bit_string(bit_string, length)?;
        let formatted = Self::format_bit_string(bit_string, length);

        for (platform, bit) in platform_list.into_iter().zip(formatted.chars()) {
            self.platforms.insert(platform, bit == '1');
        }
        Ok(())
    }

    pub fn get_bit_string(&self, format: FormatVersion) -> String {
        ShaderPlatform::get_list(format)
            .into_iter()
            .map(|p| {
                if *self.platforms.get(&p).unwrap_or(&false) {
                    '1'
                } else {
                    '0'
                }
            })
            .collect()
    }

    pub fn load(&mut self, json_data: &serde_json::Map<String, serde_json::Value>) -> Result<()> {
        for (key, val) in json_data {
            let platform = ShaderPlatform::from_name(key)?;
            if let Some(b) = val.as_bool() {
                self.platforms.insert(platform, b);
            }
        }
        Ok(())
    }

    pub fn serialize(&self, format: FormatVersion) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        for p in ShaderPlatform::get_list(format) {
            let enabled = *self.platforms.get(&p).unwrap_or(&false);
            map.insert(p.name().to_string(), serde_json::Value::Bool(enabled));
        }
        serde_json::Value::Object(map)
    }
}
