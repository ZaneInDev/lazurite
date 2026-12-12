use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;

use crate::material::format_version::FormatVersion;
use crate::material::platform::ShaderPlatform;
use crate::material::shader_pass::bgfx_shader::BgfxShader;
use crate::material::shader_pass::shader_definition::ShaderDefinition;
use crate::material::shader_pass::shader_input::ShaderInput;
use crate::material::stage::ShaderStage;
use crate::util;

#[derive(Debug, Clone)]
pub struct Variant {
    pub is_supported: bool,
    pub flags: BTreeMap<String, String>,
    pub shaders: Vec<ShaderDefinition>,
}

impl Default for Variant {
    fn default() -> Self {
        Self::new()
    }
}

impl Variant {
    pub fn new() -> Self {
        Self {
            is_supported: false,
            flags: BTreeMap::new(),
            shaders: Vec::new(),
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R, format: FormatVersion) -> Result<()> {
        self.is_supported = util::read_bool(r)?;
        let flag_count = util::read_u16(r)? as usize;
        let shader_count = util::read_u16(r)? as usize;

        self.flags.clear();
        for _ in 0..flag_count {
            let key = util::read_string(r)?;
            let val = util::read_string(r)?;
            self.flags.insert(key, val);
        }

        self.shaders = Vec::with_capacity(shader_count);
        for _ in 0..shader_count {
            let mut sd = ShaderDefinition::new();
            sd.read(r, format)?;
            self.shaders.push(sd);
        }

        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W, format: FormatVersion) -> Result<()> {
        util::write_bool(w, self.is_supported)?;
        util::write_u16(w, self.flags.len() as u16)?;
        util::write_u16(w, self.shaders.len() as u16)?;

        for (key, val) in &self.flags {
            util::write_string(w, key)?;
            util::write_string(w, val)?;
        }

        for shader in &self.shaders {
            shader.write(w, format)?;
        }

        Ok(())
    }

    pub fn serialize_properties(&self, index: usize) -> Value {
        json!({
            "is_supported": self.is_supported,
            "flags": self.flags,
            "shaders": self.shaders.iter().map(|s| s.serialize_properties(Some(index))).collect::<Vec<_>>(),
        })
    }

    pub fn serialize_minimal(
        &self,
        flag_definitions: &BTreeMap<String, Vec<String>>,
        input_definitions: &[ShaderInput],
    ) -> Value {
        let flag_keys: Vec<&String> = flag_definitions.keys().collect();
        let mut flag_map = serde_json::Map::new();
        for (k, v) in &self.flags {
            if let Some(key_idx) = flag_keys.iter().position(|x| *x == k) {
                if let Some(val_idx) = flag_definitions[k].iter().position(|y| y == v) {
                    flag_map.insert(key_idx.to_string(), json!(val_idx));
                }
            }
        }
        json!([
            if self.is_supported { 1 } else { 0 },
            Value::Object(flag_map),
            self.shaders.iter().map(|s| s.serialize_minimal(input_definitions)).collect::<Vec<_>>(),
        ])
    }

    pub fn load_minimal(
        &mut self,
        obj: &Value,
        flag_definitions: &BTreeMap<String, Vec<String>>,
        input_definitions: &[ShaderInput],
    ) -> Result<()> {
        let arr = obj
            .as_array()
            .ok_or_else(|| anyhow!("Expected array for Variant"))?;
        self.is_supported = arr[0].as_i64().unwrap_or(0) != 0;

        let flag_keys: Vec<&String> = flag_definitions.keys().collect();
        self.flags.clear();
        if let Some(f_map) = arr[1].as_object() {
            for (k_str, v_val) in f_map {
                let k_idx: usize = k_str.parse()?;
                let v_idx = v_val.as_u64().unwrap_or(0) as usize;
                let key = flag_keys[k_idx].clone();
                let val = flag_definitions[&key][v_idx].clone();
                self.flags.insert(key, val);
            }
        }

        self.shaders.clear();
        if let Some(s_arr) = arr[2].as_array() {
            for s_val in s_arr {
                let mut sd = ShaderDefinition::new();
                sd.load_minimal(s_val, input_definitions)?;
                self.shaders.push(sd);
            }
        }

        Ok(())
    }

    pub fn load(&mut self, obj: &Value, path: &Path) -> Result<()> {
        if let Some(b) = obj.get("is_supported").and_then(|v| v.as_bool()) {
            self.is_supported = b;
        }
        if let Some(f_obj) = obj.get("flags").and_then(|v| v.as_object()) {
            self.flags.clear();
            for (k, v) in f_obj {
                if let Some(s) = v.as_str() {
                    self.flags.insert(k.clone(), s.to_string());
                }
            }
        }
        if let Some(s_arr) = obj.get("shaders").and_then(|v| v.as_array()) {
            self.shaders.clear();
            for s_val in s_arr {
                let mut sd = ShaderDefinition::new();
                sd.load(s_val, path)?;
                self.shaders.push(sd);
            }
        }
        Ok(())
    }

    pub fn label(&mut self, material_name: &str, pass_name: &str, variant_index: usize) {
        for shader in &mut self.shaders {
            shader.label(
                material_name,
                pass_name,
                variant_index,
                self.is_supported,
                &self.flags,
            );
        }
    }

    pub fn get_platforms(&self) -> HashSet<ShaderPlatform> {
        self.shaders.iter().map(|s| s.platform).collect()
    }

    pub fn get_stages(&self) -> HashSet<ShaderStage> {
        self.shaders.iter().map(|s| s.stage).collect()
    }

    pub fn merge_variant(&mut self, other: &Variant) {
        for other_shader in &other.shaders {
            let exists = self.shaders.iter().any(|s| {
                s.platform == other_shader.platform && s.stage == other_shader.stage
            });
            if !exists {
                self.shaders.push(other_shader.clone());
            }
        }
    }

    pub fn add_platforms(&mut self, platforms: &HashSet<ShaderPlatform>) {
        let current_platforms = self.get_platforms();
        let missing_platforms: Vec<ShaderPlatform> = platforms
            .difference(&current_platforms)
            .copied()
            .collect();
        let stages = self.get_stages();

        for platform in missing_platforms {
            for stage in &stages {
                let mut shader = self
                    .shaders
                    .iter()
                    .find(|x| x.stage == *stage)
                    .cloned()
                    .unwrap_or_default();
                shader.stage = *stage;
                shader.platform = platform;
                shader.bgfx_shader = BgfxShader::new();
                self.shaders.push(shader);
            }
        }
    }

    pub fn remove_platforms(&mut self, platforms: &HashSet<ShaderPlatform>) {
        self.shaders.retain(|s| !platforms.contains(&s.platform));
    }
}
