use anyhow::{anyhow, Result};
use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use crate::material::format_version::FormatVersion;
use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UniformType {
    Vec4 = 2,
    Mat3 = 3,
    Mat4 = 4,
    External = 5,
}

impl UniformType {
    pub fn from_u16(val: u16) -> Result<Self> {
        match val {
            2 => Ok(UniformType::Vec4),
            3 => Ok(UniformType::Mat3),
            4 => Ok(UniformType::Mat4),
            5 => Ok(UniformType::External),
            _ => Err(anyhow!("Unrecognized uniform type \"{}\"", val)),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            UniformType::Vec4 => "vec4",
            UniformType::Mat3 => "mat3",
            UniformType::Mat4 => "mat4",
            UniformType::External => "external",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "vec4" => Ok(UniformType::Vec4),
            "mat3" => Ok(UniformType::Mat3),
            "mat4" => Ok(UniformType::Mat4),
            "external" => Ok(UniformType::External),
            _ => Err(anyhow!("Unrecognized uniform type name \"{}\"", name)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Uniform {
    pub name: String,
    pub uniform_type: UniformType,
    pub count: u32,
    pub default: Vec<f32>,
}

impl Default for Uniform {
    fn default() -> Self {
        Self::new()
    }
}

impl Uniform {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            uniform_type: UniformType::Vec4,
            count: 0,
            default: Vec::new(),
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R, _format: FormatVersion) -> Result<()> {
        self.name = util::read_string(r)?;
        self.uniform_type = UniformType::from_u16(util::read_u16(r)?)?;
        self.default.clear();

        let type_val = self.uniform_type as u16;
        let mut has_data = false;
        if (2..=4).contains(&type_val) {
            self.count = util::read_u32(r)?;
            has_data = util::read_bool(r)?;
        }

        match self.uniform_type {
            UniformType::Vec4 => {
                if has_data {
                    for _ in 0..4 {
                        self.default.push(r.read_f32::<LittleEndian>()?);
                    }
                }
            }
            UniformType::Mat3 => {
                if has_data {
                    for _ in 0..9 {
                        self.default.push(r.read_f32::<LittleEndian>()?);
                    }
                }
            }
            UniformType::Mat4 => {
                if has_data {
                    for _ in 0..16 {
                        self.default.push(r.read_f32::<LittleEndian>()?);
                    }
                }
            }
            UniformType::External => {}
        }

        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W, _format: FormatVersion) -> Result<()> {
        util::write_string(w, &self.name)?;
        let type_val = self.uniform_type as u16;
        util::write_u16(w, type_val)?;

        if (2..=4).contains(&type_val) {
            util::write_u32(w, self.count)?;
            util::write_bool(w, !self.default.is_empty())?;
        }

        for val in &self.default {
            w.write_f32::<LittleEndian>(*val)?;
        }

        Ok(())
    }

    pub fn serialize_properties(&self) -> Value {
        json!({
            "name": self.name,
            "type": self.uniform_type.name(),
            "count": self.count,
            "default": self.default,
        })
    }

    pub fn store(&self, _format: FormatVersion, path: &Path) -> Result<()> {
        let file_path = path.join(format!("{}.json", self.name));
        let content = serde_json::to_string_pretty(&self.serialize_properties())?;
        fs::write(file_path, content)?;
        Ok(())
    }

    pub fn serialize_minimal(&self) -> Value {
        json!([
            self.name,
            self.uniform_type as u16,
            self.count,
            self.default
        ])
    }

    pub fn load_minimal(&mut self, obj: &Value) -> Result<()> {
        let arr = obj
            .as_array()
            .ok_or_else(|| anyhow!("Expected array for Uniform"))?;
        self.name = arr[0].as_str().unwrap_or_default().to_string();
        self.uniform_type = UniformType::from_u16(arr[1].as_u64().unwrap_or(2) as u16)?;
        self.count = arr[2].as_u64().unwrap_or(0) as u32;
        self.default = arr[3]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_f64().map(|f| f as f32)).collect())
            .unwrap_or_default();
        Ok(())
    }

    pub fn load(&mut self, obj: &Value) -> Result<()> {
        if let Some(v) = obj.get("name").and_then(|v| v.as_str()) {
            self.name = v.to_string();
        }
        if let Some(v) = obj.get("type").and_then(|v| v.as_str()) {
            self.uniform_type = UniformType::from_name(v)?;
        }
        if let Some(v) = obj.get("count").and_then(|v| v.as_u64()) {
            self.count = v as u32;
        }
        if let Some(arr) = obj.get("default").and_then(|v| v.as_array()) {
            self.default = arr
                .iter()
                .filter_map(|v| v.as_f64().map(|f| f as f32))
                .collect();
        }
        Ok(())
    }

    pub fn format_to_glsl(&self) -> String {
        let suffix = if self.count > 1 {
            format!("[{}]", self.count)
        } else {
            String::new()
        };
        format!("uniform {} {}{};", self.uniform_type.name(), self.name, suffix)
    }
}
