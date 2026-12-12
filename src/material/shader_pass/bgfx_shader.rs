use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use crate::material::platform::ShaderPlatform;
use crate::material::stage::ShaderStage;
use crate::util;

#[derive(Debug, Clone)]
pub struct BgfxUniform {
    pub name: String,
    pub type_bits: u8,
    pub count: u8,
    pub reg_index: u16,
    pub reg_count: u16,
}

impl Default for BgfxUniform {
    fn default() -> Self {
        Self::new()
    }
}

impl BgfxUniform {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            type_bits: 0,
            count: 0,
            reg_index: 0,
            reg_count: 0,
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R) -> Result<()> {
        let len = util::read_u8(r)? as usize;
        let mut buf = vec![0u8; len];
        r.read_exact(&mut buf)?;
        self.name = String::from_utf8(buf)?;
        self.type_bits = util::read_u8(r)?;
        self.count = util::read_u8(r)?;
        self.reg_index = util::read_u16(r)?;
        self.reg_count = util::read_u16(r)?;
        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W) -> Result<()> {
        util::write_u8(w, self.name.len() as u8)?;
        w.write_all(self.name.as_bytes())?;
        util::write_u8(w, self.type_bits)?;
        util::write_u8(w, self.count)?;
        util::write_u16(w, self.reg_index)?;
        util::write_u16(w, self.reg_count)?;
        Ok(())
    }

    pub fn serialize_properties(&self) -> Value {
        json!({
            "name": self.name,
            "type_bits": self.type_bits,
            "count": self.count,
            "reg_index": self.reg_index,
            "reg_count": self.reg_count,
        })
    }

    pub fn load(&mut self, obj: &Value) -> Result<()> {
        self.name = obj["name"].as_str().unwrap_or_default().to_string();
        self.type_bits = obj["type_bits"].as_u64().unwrap_or(0) as u8;
        self.count = obj["count"].as_u64().unwrap_or(0) as u8;
        self.reg_index = obj["reg_index"].as_u64().unwrap_or(0) as u16;
        self.reg_count = obj["reg_count"].as_u64().unwrap_or(0) as u16;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct BgfxShader {
    pub hash: u32,
    pub uniforms: Vec<BgfxUniform>,
    pub group_size: Vec<u16>,
    pub shader_bytes: Vec<u8>,
    pub attributes: Vec<u16>,
    pub size: i32,
}

impl Default for BgfxShader {
    fn default() -> Self {
        Self::new()
    }
}

impl BgfxShader {
    pub fn new() -> Self {
        Self {
            hash: 0,
            uniforms: Vec::new(),
            group_size: Vec::new(),
            shader_bytes: Vec::new(),
            attributes: Vec::new(),
            size: 0,
        }
    }

    pub fn read<R: Read>(
        &mut self,
        r: &mut R,
        platform: ShaderPlatform,
        stage: ShaderStage,
    ) -> Result<()> {
        let mut header_buf = [0u8; 3];
        r.read_exact(&mut header_buf)?;
        let header = std::str::from_utf8(&header_buf)?;
        if !matches!(header, "VSH" | "FSH" | "CSH") {
            return Err(anyhow!("Unrecognized BGFX shader bin header \"{}\"", header));
        }

        let version = util::read_u8(r)?;
        if !(version == 5 || (version == 3 && header == "CSH")) {
            return Err(anyhow!("Unsupported BGFX shader bin version: {}", version));
        }

        self.hash = util::read_u32(r)?;
        let uniform_count = util::read_u16(r)? as usize;
        self.uniforms = Vec::with_capacity(uniform_count);
        for _ in 0..uniform_count {
            let mut u = BgfxUniform::new();
            u.read(r)?;
            self.uniforms.push(u);
        }

        if platform == ShaderPlatform::Metal && stage == ShaderStage::Compute {
            self.group_size = vec![util::read_u16(r)?, util::read_u16(r)?, util::read_u16(r)?];
        } else {
            self.group_size.clear();
        }

        let shader_len = util::read_u32(r)? as usize;
        self.shader_bytes = vec![0u8; shader_len];
        r.read_exact(&mut self.shader_bytes)?;
        let _padding = util::read_u8(r)?;

        let mut attr_count_buf = [0u8; 1];
        if r.read(&mut attr_count_buf)? != 0 {
            let attr_count = attr_count_buf[0] as usize;
            self.attributes = Vec::with_capacity(attr_count);
            for _ in 0..attr_count {
                self.attributes.push(util::read_u16(r)?);
            }
            self.size = util::read_u16(r)? as i32;
        } else {
            self.attributes.clear();
            self.size = -1;
        }

        Ok(())
    }

    pub fn write<W: Write>(
        &self,
        w: &mut W,
        platform: ShaderPlatform,
        stage: ShaderStage,
    ) -> Result<()> {
        let (header, version) = match stage {
            ShaderStage::Vertex => ("VSH", 5u8),
            ShaderStage::Compute => ("CSH", 3u8),
            _ => ("FSH", 5u8),
        };

        w.write_all(header.as_bytes())?;
        util::write_u8(w, version)?;
        util::write_u32(w, self.hash)?;

        util::write_u16(w, self.uniforms.len() as u16)?;
        for uniform in &self.uniforms {
            uniform.write(w)?;
        }

        if platform == ShaderPlatform::Metal && stage == ShaderStage::Compute {
            for i in 0..3 {
                let val = self.group_size.get(i).copied().unwrap_or(0);
                util::write_u16(w, val)?;
            }
        }

        util::write_u32(w, self.shader_bytes.len() as u32)?;
        w.write_all(&self.shader_bytes)?;
        util::write_u8(w, 0)?;

        if self.size != -1 {
            util::write_u8(w, self.attributes.len() as u8)?;
            for &attr in &self.attributes {
                util::write_u16(w, attr)?;
            }
            util::write_u16(w, self.size as u16)?;
        }

        Ok(())
    }

    pub fn serialize_properties(&self) -> Value {
        json!({
            "hash": self.hash,
            "uniforms": self.uniforms.iter().map(|u| u.serialize_properties()).collect::<Vec<_>>(),
            "group_size": self.group_size,
            "attributes": self.attributes,
            "size": self.size,
        })
    }

    pub fn load(&mut self, obj: &Value, path: &Path) -> Result<()> {
        let bgfx_obj = &obj["bgfx_shader"];
        self.hash = bgfx_obj["hash"].as_u64().unwrap_or(0) as u32;
        if let Some(arr) = bgfx_obj["uniforms"].as_array() {
            self.uniforms.clear();
            for u_val in arr {
                let mut u = BgfxUniform::new();
                u.load(u_val)?;
                self.uniforms.push(u);
            }
        }
        if let Some(arr) = bgfx_obj["group_size"].as_array() {
            self.group_size = arr.iter().filter_map(|v| v.as_u64().map(|n| n as u16)).collect();
        }
        if let Some(arr) = bgfx_obj["attributes"].as_array() {
            self.attributes = arr.iter().filter_map(|v| v.as_u64().map(|n| n as u16)).collect();
        }
        self.size = bgfx_obj["size"].as_i64().unwrap_or(0) as i32;

        if let Some(file_name) = obj.get("file_name").and_then(|v| v.as_str()) {
            self.shader_bytes = fs::read(path.join(file_name))?;
        }

        Ok(())
    }
}
