use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use crate::material::format_version::FormatVersion;
use crate::material::platform::ShaderPlatform;
use crate::material::shader_pass::blend_mode::BlendMode;
use crate::material::shader_pass::shader_input::ShaderInput;
use crate::material::shader_pass::supported_platforms::SupportedPlatforms;
use crate::material::shader_pass::variant::Variant;
use crate::material::stage::ShaderStage;
use crate::util;

#[derive(Debug, Clone)]
pub struct Pass {
    pub name: String,
    pub supported_platforms: SupportedPlatforms,
    pub fallback_pass: String,
    pub default_blend_mode: BlendMode,
    pub flag_domain: BTreeMap<String, Vec<String>>,
    pub output_binding_signature: u32,
    pub variants: Vec<Variant>,
}

impl Default for Pass {
    fn default() -> Self {
        Self::new()
    }
}

impl Pass {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            supported_platforms: SupportedPlatforms::new(),
            fallback_pass: String::new(),
            default_blend_mode: BlendMode::Unspecified,
            flag_domain: BTreeMap::new(),
            output_binding_signature: 0,
            variants: Vec::new(),
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R, format: FormatVersion) -> Result<()> {
        self.name = util::read_string(r)?;
        self.supported_platforms
            .parse_bit_string(&util::read_string(r)?, format)?;
        self.fallback_pass = util::read_string(r)?;

        if util::read_bool(r)? {
            self.default_blend_mode = BlendMode::from_u16(util::read_u16(r)?)?;
        }

        self.flag_domain.clear();
        if format.greater_or_equal(26, 0) {
            let count = util::read_u16(r)? as usize;
            for _ in 0..count {
                let key = util::read_string(r)?;
                let val_count = util::read_u16(r)? as usize;
                let mut vals = Vec::with_capacity(val_count);
                for _ in 0..val_count {
                    vals.push(util::read_string(r)?);
                }
                self.flag_domain.insert(key, vals);
            }
        } else {
            let count = util::read_u16(r)? as usize;
            for _ in 0..count {
                let key = util::read_string(r)?;
                let val = util::read_string(r)?;
                self.flag_domain.insert(key, vec![val]);
            }
        }

        if format.greater_or_equal(23, 0) {
            self.output_binding_signature = util::read_u32(r)?;
        }

        let variant_count = util::read_u16(r)? as usize;
        self.variants = Vec::with_capacity(variant_count);
        for _ in 0..variant_count {
            let mut v = Variant::new();
            v.read(r, format)?;
            self.variants.push(v);
        }

        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W, format: FormatVersion) -> Result<()> {
        util::write_string(w, &self.name)?;
        util::write_string(w, &self.supported_platforms.get_bit_string(format))?;
        util::write_string(w, &self.fallback_pass)?;

        util::write_bool(w, self.default_blend_mode != BlendMode::Unspecified)?;
        if let Some(bm) = self.default_blend_mode.to_u16() {
            util::write_u16(w, bm)?;
        }

        if format.greater_or_equal(26, 0) {
            util::write_u16(w, self.flag_domain.len() as u16)?;
            for (key, values) in &self.flag_domain {
                util::write_string(w, key)?;
                util::write_u16(w, values.len() as u16)?;
                for value in values {
                    util::write_string(w, value)?;
                }
            }
        } else {
            util::write_u16(w, self.flag_domain.len() as u16)?;
            for (key, values) in &self.flag_domain {
                util::write_string(w, key)?;
                util::write_string(w, values.first().map(|s| s.as_str()).unwrap_or(""))?;
            }
        }

        if format.greater_or_equal(23, 0) {
            util::write_u32(w, self.output_binding_signature)?;
        }

        util::write_u16(w, self.variants.len() as u16)?;
        for variant in &self.variants {
            variant.write(w, format)?;
        }

        Ok(())
    }

    pub fn serialize_properties(&self, format: FormatVersion) -> Value {
        json!({
            "name": self.name,
            "supported_platforms": self.supported_platforms.serialize(format),
            "fallback_pass": self.fallback_pass,
            "default_blend_mode": self.default_blend_mode.name(),
            "flag_domain": self.flag_domain,
            "output_binding_signature": self.output_binding_signature,
            "variants": self.variants.iter().enumerate().map(|(i, v)| v.serialize_properties(i)).collect::<Vec<_>>(),
        })
    }

    pub fn serialize_minimal(
        &self,
        flag_definitions: &BTreeMap<String, Vec<String>>,
        input_definitions: &[ShaderInput],
        format: FormatVersion,
    ) -> Value {
        let bm_val = match self.default_blend_mode.to_u16() {
            Some(v) => json!(v),
            None => json!(""),
        };
        json!([
            self.name,
            self.supported_platforms.get_bit_string(format),
            self.fallback_pass,
            bm_val,
            self.flag_domain,
            self.output_binding_signature,
            self.variants
                .iter()
                .map(|v| v.serialize_minimal(flag_definitions, input_definitions))
                .collect::<Vec<_>>(),
        ])
    }

    pub fn load_minimal(
        &mut self,
        obj: &Value,
        flag_definitions: &BTreeMap<String, Vec<String>>,
        input_definitions: &[ShaderInput],
        format: FormatVersion,
    ) -> Result<()> {
        let arr = obj
            .as_array()
            .ok_or_else(|| anyhow!("Expected array for Pass"))?;
        self.name = arr[0].as_str().unwrap_or_default().to_string();
        self.supported_platforms
            .parse_bit_string(arr[1].as_str().unwrap_or_default(), format)?;
        self.fallback_pass = arr[2].as_str().unwrap_or_default().to_string();
        self.default_blend_mode = if let Some(n) = arr[3].as_u64() {
            BlendMode::from_u16(n as u16)?
        } else {
            BlendMode::Unspecified
        };

        self.flag_domain.clear();
        if let Some(fd_obj) = arr[4].as_object() {
            for (k, v) in fd_obj {
                let vals = v
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                self.flag_domain.insert(k.clone(), vals);
            }
        }

        self.output_binding_signature = arr[5].as_u64().unwrap_or(0) as u32;
        self.variants.clear();
        if let Some(v_arr) = arr[6].as_array() {
            for v_val in v_arr {
                let mut v = Variant::new();
                v.load_minimal(v_val, flag_definitions, input_definitions)?;
                self.variants.push(v);
            }
        }

        Ok(())
    }

    pub fn store(&self, format: FormatVersion, path: &Path, skip_shaders: bool) -> Result<()> {
        let pass_dir = path.join(&self.name);
        let json_path = path.join(format!("{}.json", self.name));
        fs::write(
            json_path,
            serde_json::to_string_pretty(&self.serialize_properties(format))?,
        )?;

        if skip_shaders {
            return Ok(());
        }

        fs::create_dir(&pass_dir)?;
        for (i, variant) in self.variants.iter().enumerate() {
            for shader in &variant.shaders {
                let shader_path = pass_dir.join(shader.get_shader_file_name(i));
                fs::write(shader_path, &shader.bgfx_shader.shader_bytes)?;
            }
        }

        Ok(())
    }

    pub fn load(&mut self, obj: &Value, path: &Path) -> Result<()> {
        if let Some(v) = obj.get("name").and_then(|v| v.as_str()) {
            self.name = v.to_string();
        }
        if let Some(sp_obj) = obj.get("supported_platforms").and_then(|v| v.as_object()) {
            self.supported_platforms.load(sp_obj)?;
        }
        if let Some(v) = obj.get("fallback_pass").and_then(|v| v.as_str()) {
            self.fallback_pass = v.to_string();
        }
        if let Some(mode) = obj.get("default_blend_mode").and_then(|v| v.as_str()) {
            self.default_blend_mode = BlendMode::from_name(mode)?;
        }
        if let Some(fd_obj) = obj.get("flag_domain").and_then(|v| v.as_object()) {
            self.flag_domain.clear();
            for (k, v) in fd_obj {
                let vals = v
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                self.flag_domain.insert(k.clone(), vals);
            }
        }
        if let Some(v_arr) = obj.get("variants").and_then(|v| v.as_array()) {
            let sub_path = path.join(&self.name);
            self.variants.clear();
            for v_val in v_arr {
                let mut v = Variant::new();
                v.load(v_val, &sub_path)?;
                self.variants.push(v);
            }
        }
        if let Some(sig) = obj.get("output_binding_signature").and_then(|v| v.as_u64()) {
            self.output_binding_signature = sig as u32;
        }
        Ok(())
    }

    pub fn label(&mut self, material_name: &str) {
        for (i, variant) in self.variants.iter_mut().enumerate() {
            variant.label(material_name, &self.name, i);
        }
    }

    pub fn sort_variants(&mut self) {
        // BTreeMap keeps flag_domain and variant.flags sorted automatically
        self.variants.sort_by(|a, b| a.flags.cmp(&b.flags));
    }

    pub fn get_platforms(&self) -> HashSet<ShaderPlatform> {
        let mut platforms = HashSet::new();
        for variant in &self.variants {
            platforms.extend(variant.get_platforms());
        }
        platforms
    }

    pub fn get_stages(&self) -> HashSet<ShaderStage> {
        let mut stages = HashSet::new();
        for variant in &self.variants {
            stages.extend(variant.get_stages());
        }
        stages
    }

    pub fn merge_variants(&mut self, other: &Pass) {
        for other_variant in &other.variants {
            if let Some(matching) = self
                .variants
                .iter_mut()
                .find(|v| v.flags == other_variant.flags)
            {
                matching.merge_variant(other_variant);
            } else {
                self.variants.push(other_variant.clone());
            }
        }
    }

    pub fn get_flag_definitions(&self) -> BTreeMap<String, HashSet<String>> {
        let mut defs: BTreeMap<String, HashSet<String>> = BTreeMap::new();
        for (key, values) in &self.flag_domain {
            if let Some(first) = values.first() {
                defs.entry(key.clone()).or_default().insert(first.clone());
            }
        }
        for variant in &self.variants {
            for (key, value) in &variant.flags {
                defs.entry(key.clone()).or_default().insert(value.clone());
            }
        }
        defs
    }

    pub fn add_platforms(&mut self, platforms: &HashSet<ShaderPlatform>) {
        for variant in &mut self.variants {
            variant.add_platforms(platforms);
        }
    }

    pub fn remove_platforms(&mut self, platforms: &HashSet<ShaderPlatform>) {
        for variant in &mut self.variants {
            variant.remove_platforms(platforms);
        }
    }
}
