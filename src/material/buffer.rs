use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use crate::material::format_version::FormatVersion;
use crate::material::precision::Precision;
use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFilter {
    Point = 0,
    Bilinear = 1,
}

impl TextureFilter {
    pub fn name(&self) -> &'static str {
        match self {
            TextureFilter::Point => "Point",
            TextureFilter::Bilinear => "Bilinear",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "Point" => Ok(TextureFilter::Point),
            "Bilinear" => Ok(TextureFilter::Bilinear),
            _ => Err(anyhow!("Unknown TextureFilter: {}", name)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureWrap {
    Clamp = 0,
    Repeat = 1,
}

impl TextureWrap {
    pub fn name(&self) -> &'static str {
        match self {
            TextureWrap::Clamp => "Clamp",
            TextureWrap::Repeat => "Repeat",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "Clamp" => Ok(TextureWrap::Clamp),
            "Repeat" => Ok(TextureWrap::Repeat),
            _ => Err(anyhow!("Unknown TextureWrap: {}", name)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SamplerState {
    pub filter: TextureFilter,
    pub wrapping: TextureWrap,
}

impl SamplerState {
    pub fn from_value(value: u8) -> Result<Self> {
        if value > 3 {
            return Err(anyhow!(
                "Sampler state intrinsic value {} is outside of accepted range!",
                value
            ));
        }
        let filter = if (value & 1) == 0 {
            TextureFilter::Point
        } else {
            TextureFilter::Bilinear
        };
        let wrapping = if ((value >> 1) & 1) == 0 {
            TextureWrap::Clamp
        } else {
            TextureWrap::Repeat
        };
        Ok(Self { filter, wrapping })
    }

    pub fn get_value(&self) -> u8 {
        (self.filter as u8) | ((self.wrapping as u8) << 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferAccess {
    Undefined = 0,
    Readonly = 1,
    Writeonly = 2,
    Readwrite = 3,
}

impl BufferAccess {
    pub fn from_u8(val: u8) -> Result<Self> {
        match val {
            0 => Ok(BufferAccess::Undefined),
            1 => Ok(BufferAccess::Readonly),
            2 => Ok(BufferAccess::Writeonly),
            3 => Ok(BufferAccess::Readwrite),
            _ => Err(anyhow!("Unknown BufferAccess: {}", val)),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            BufferAccess::Undefined => "undefined",
            BufferAccess::Readonly => "readonly",
            BufferAccess::Writeonly => "writeonly",
            BufferAccess::Readwrite => "readwrite",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "undefined" => Ok(BufferAccess::Undefined),
            "readonly" => Ok(BufferAccess::Readonly),
            "writeonly" => Ok(BufferAccess::Writeonly),
            "readwrite" => Ok(BufferAccess::Readwrite),
            _ => Err(anyhow!("Unknown BufferAccess name: {}", name)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferType {
    Texture2D = 0,
    Texture2DArray = 1,
    External2D = 2,
    Texture3D = 3,
    TextureCube = 4,
    TextureCubeArray = 5,
    StructBuffer = 6,
    RawBuffer = 7,
    AccelerationStructure = 8,
    Shadow2D = 9,
    Shadow2DArray = 10,
}

impl BufferType {
    pub fn from_u8(val: u8) -> Result<Self> {
        match val {
            0 => Ok(BufferType::Texture2D),
            1 => Ok(BufferType::Texture2DArray),
            2 => Ok(BufferType::External2D),
            3 => Ok(BufferType::Texture3D),
            4 => Ok(BufferType::TextureCube),
            5 => Ok(BufferType::TextureCubeArray),
            6 => Ok(BufferType::StructBuffer),
            7 => Ok(BufferType::RawBuffer),
            8 => Ok(BufferType::AccelerationStructure),
            9 => Ok(BufferType::Shadow2D),
            10 => Ok(BufferType::Shadow2DArray),
            _ => Err(anyhow!("Unknown BufferType: {}", val)),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            BufferType::Texture2D => "texture2D",
            BufferType::Texture2DArray => "texture2DArray",
            BufferType::External2D => "external2D",
            BufferType::Texture3D => "texture3D",
            BufferType::TextureCube => "textureCube",
            BufferType::TextureCubeArray => "textureCubeArray",
            BufferType::StructBuffer => "structBuffer",
            BufferType::RawBuffer => "rawBuffer",
            BufferType::AccelerationStructure => "accelerationStructure",
            BufferType::Shadow2D => "shadow2D",
            BufferType::Shadow2DArray => "shadow2DArray",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "texture2D" => Ok(BufferType::Texture2D),
            "texture2DArray" => Ok(BufferType::Texture2DArray),
            "external2D" => Ok(BufferType::External2D),
            "texture3D" => Ok(BufferType::Texture3D),
            "textureCube" => Ok(BufferType::TextureCube),
            "textureCubeArray" => Ok(BufferType::TextureCubeArray),
            "structBuffer" => Ok(BufferType::StructBuffer),
            "rawBuffer" => Ok(BufferType::RawBuffer),
            "accelerationStructure" => Ok(BufferType::AccelerationStructure),
            "shadow2D" => Ok(BufferType::Shadow2D),
            "shadow2DArray" => Ok(BufferType::Shadow2DArray),
            _ => Err(anyhow!("Unknown BufferType name: {}", name)),
        }
    }

    pub fn to_glsl_syntax(&self, format: &str) -> String {
        let g = if format == "uint" || format == "int" {
            &format[..1]
        } else {
            ""
        };
        match self {
            BufferType::Texture2D => format!("{}sampler2D", g),
            BufferType::Texture2DArray => format!("{}sampler2DArray", g),
            BufferType::External2D => self.name().to_string(),
            BufferType::Texture3D => format!("{}sampler3D", g),
            BufferType::TextureCube => format!("{}samplerCube", g),
            BufferType::TextureCubeArray => format!("{}samplerCubeArray", g),
            BufferType::StructBuffer => self.name().to_string(),
            BufferType::RawBuffer => self.name().to_string(),
            BufferType::AccelerationStructure => "accelerationStructureEXT".to_string(),
            BufferType::Shadow2D => "sampler2DShadow".to_string(),
            BufferType::Shadow2DArray => "sampler2DArrayShadow".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomTypeInfo {
    pub struct_name: String,
    pub size: u32,
}

#[derive(Debug, Clone)]
pub struct Buffer {
    pub name: String,
    pub register_slot: u16,
    pub access: BufferAccess,
    pub precision: Precision,
    pub unordered_access: bool,
    pub buffer_type: BufferType,
    pub texture_format: String,
    pub slot_count: u32,
    pub binding_slot: u8,
    pub unknown: u32,
    pub sampler_state: Option<SamplerState>,
    pub default_texture: String,
    pub texture_path: String,
    pub custom_type_info: Option<CustomTypeInfo>,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            register_slot: 0,
            access: BufferAccess::Readonly,
            precision: Precision::Lowp,
            unordered_access: false,
            buffer_type: BufferType::Texture2D,
            texture_format: String::new(),
            slot_count: 1,
            binding_slot: 0,
            unknown: 0,
            sampler_state: None,
            default_texture: String::new(),
            texture_path: String::new(),
            custom_type_info: None,
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R, format: FormatVersion) -> Result<()> {
        self.name = util::read_string(r)?;
        self.register_slot = util::read_u16(r)?;
        self.access = BufferAccess::from_u8(util::read_u8(r)?)?;
        self.precision = Precision::from_u8(util::read_u8(r)?)?;
        self.unordered_access = util::read_bool(r)?;
        self.buffer_type = BufferType::from_u8(util::read_u8(r)?)?;
        self.texture_format = util::read_string(r)?;
        self.slot_count = util::read_u32(r)?;
        self.binding_slot = util::read_u8(r)?;

        if format.greater_or_equal(26, 1) {
            self.unknown = util::read_u32(r)?;
        }

        if format.greater_or_equal(22, 1) && util::read_bool(r)? {
            self.sampler_state = Some(SamplerState::from_value(util::read_u8(r)?)?);
        }

        if util::read_bool(r)? {
            self.default_texture = util::read_string(r)?;
        } else {
            self.default_texture = String::new();
        }

        if util::read_bool(r)? {
            self.texture_path = util::read_string(r)?;
        }

        if util::read_bool(r)? {
            let struct_name = util::read_string(r)?;
            let size = util::read_u32(r)?;
            self.custom_type_info = Some(CustomTypeInfo { struct_name, size });
        }

        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W, format: FormatVersion) -> Result<()> {
        util::write_string(w, &self.name)?;
        util::write_u16(w, self.register_slot)?;
        util::write_u8(w, self.access as u8)?;
        util::write_u8(w, self.precision.to_u8().unwrap_or(0))?;
        util::write_bool(w, self.unordered_access)?;
        util::write_u8(w, self.buffer_type as u8)?;
        util::write_string(w, &self.texture_format)?;
        util::write_u32(w, self.slot_count)?;
        util::write_u8(w, self.binding_slot)?;

        if format.greater_or_equal(26, 1) {
            util::write_u32(w, self.unknown)?;
        }

        if format.greater_or_equal(22, 1) {
            util::write_bool(w, self.sampler_state.is_some())?;
            if let Some(ss) = &self.sampler_state {
                util::write_u8(w, ss.get_value())?;
            }
        }

        util::write_bool(w, !self.default_texture.is_empty())?;
        if !self.default_texture.is_empty() {
            util::write_string(w, &self.default_texture)?;
        }

        util::write_bool(w, !self.texture_path.is_empty())?;
        if !self.texture_path.is_empty() {
            util::write_string(w, &self.texture_path)?;
        }

        util::write_bool(w, self.custom_type_info.is_some())?;
        if let Some(cti) = &self.custom_type_info {
            util::write_string(w, &cti.struct_name)?;
            util::write_u32(w, cti.size)?;
        }

        Ok(())
    }

    pub fn serialize_properties(&self) -> Value {
        let custom_type_info = match &self.custom_type_info {
            Some(cti) => json!({
                "struct": cti.struct_name,
                "size": cti.size,
            }),
            None => json!({}),
        };
        let sampler_state = match &self.sampler_state {
            Some(ss) => json!({
                "filter": ss.filter.name(),
                "wrapping": ss.wrapping.name(),
            }),
            None => json!({}),
        };

        json!({
            "name": self.name,
            "register_slot": self.register_slot,
            "binding_slot": self.binding_slot,
            "type": self.buffer_type.name(),
            "precision": self.precision.name(),
            "access": self.access.name(),
            "texture_format": self.texture_format,
            "default_texture": self.default_texture,
            "unordered_access": self.unordered_access,
            "slot_count": self.slot_count,
            "texture_path": self.texture_path,
            "unknown": self.unknown,
            "sampler_state": sampler_state,
            "custom_type_info": custom_type_info,
        })
    }

    pub fn store(&self, _format: FormatVersion, path: &Path) -> Result<()> {
        let file_path = path.join(format!("{}.json", self.name));
        let content = serde_json::to_string_pretty(&self.serialize_properties())?;
        fs::write(file_path, content)?;
        Ok(())
    }

    pub fn serialize_minimal(&self) -> Value {
        let mut arr = vec![
            json!(self.name),
            json!(self.register_slot),
            json!(self.binding_slot),
            json!(self.buffer_type as u8),
            json!(self.precision.to_u8().unwrap_or(0)),
            json!(self.access as u8),
            json!(self.texture_format),
            json!(self.default_texture),
            json!(if self.unordered_access { 1 } else { 0 }),
            json!(self.slot_count),
            json!(self.texture_path),
            json!(self.unknown),
            json!(self
                .sampler_state
                .map(|s| s.get_value() as i32)
                .unwrap_or(-1)),
        ];
        if let Some(cti) = &self.custom_type_info {
            arr.push(json!(cti.struct_name));
            arr.push(json!(cti.size));
        }
        Value::Array(arr)
    }

    pub fn load_minimal(&mut self, obj: &Value) -> Result<()> {
        let arr = obj.as_array().ok_or_else(|| anyhow!("Expected array for Buffer"))?;
        self.name = arr[0].as_str().unwrap_or_default().to_string();
        self.register_slot = arr[1].as_u64().unwrap_or(0) as u16;
        self.binding_slot = arr[2].as_u64().unwrap_or(0) as u8;
        self.buffer_type = BufferType::from_u8(arr[3].as_u64().unwrap_or(0) as u8)?;
        self.precision = Precision::from_u8(arr[4].as_u64().unwrap_or(0) as u8)?;
        self.access = BufferAccess::from_u8(arr[5].as_u64().unwrap_or(0) as u8)?;
        self.texture_format = arr[6].as_str().unwrap_or_default().to_string();
        self.default_texture = arr[7].as_str().unwrap_or_default().to_string();
        self.unordered_access = arr[8].as_i64().unwrap_or(0) != 0;
        self.slot_count = arr[9].as_u64().unwrap_or(1) as u32;
        self.texture_path = arr[10].as_str().unwrap_or_default().to_string();
        self.unknown = arr[11].as_u64().unwrap_or(0) as u32;
        let ss_val = arr[12].as_i64().unwrap_or(-1);
        self.sampler_state = if ss_val != -1 {
            Some(SamplerState::from_value(ss_val as u8)?)
        } else {
            None
        };

        if arr.len() > 13 {
            self.custom_type_info = Some(CustomTypeInfo {
                struct_name: arr[13].as_str().unwrap_or_default().to_string(),
                size: arr[14].as_u64().unwrap_or(0) as u32,
            });
        }
        Ok(())
    }

    pub fn load(&mut self, obj: &Value) -> Result<()> {
        if let Some(v) = obj.get("name").and_then(|v| v.as_str()) {
            self.name = v.to_string();
        }
        if let Some(v) = obj.get("register_slot").and_then(|v| v.as_u64()) {
            self.register_slot = v as u16;
        }
        if let Some(v) = obj.get("access").and_then(|v| v.as_str()) {
            self.access = BufferAccess::from_name(v)?;
        }
        if let Some(v) = obj.get("precision").and_then(|v| v.as_str()) {
            self.precision = Precision::from_name(v)?;
        }
        if let Some(v) = obj.get("unordered_access").and_then(|v| v.as_bool()) {
            self.unordered_access = v;
        }
        if let Some(v) = obj.get("type").and_then(|v| v.as_str()) {
            self.buffer_type = BufferType::from_name(v)?;
        }
        if let Some(v) = obj.get("texture_format").and_then(|v| v.as_str()) {
            self.texture_format = v.to_string();
        }
        if let Some(v) = obj.get("slot_count").and_then(|v| v.as_u64()) {
            self.slot_count = v as u32;
        }
        if let Some(v) = obj.get("texture_path").and_then(|v| v.as_str()) {
            self.texture_path = v.to_string();
        }
        if let Some(v) = obj.get("binding_slot").and_then(|v| v.as_u64()) {
            self.binding_slot = v as u8;
        }
        if let Some(v) = obj.get("unknown").and_then(|v| v.as_u64()) {
            self.unknown = v as u32;
        }
        if let Some(v) = obj.get("default_texture").and_then(|v| v.as_str()) {
            self.default_texture = v.to_string();
        }

        if let Some(cti_obj) = obj.get("custom_type_info").and_then(|v| v.as_object()) {
            if !cti_obj.is_empty() {
                let cti = self.custom_type_info.get_or_insert(CustomTypeInfo {
                    struct_name: String::new(),
                    size: 0,
                });
                if let Some(s) = cti_obj.get("struct").and_then(|v| v.as_str()) {
                    cti.struct_name = s.to_string();
                }
                if let Some(sz) = cti_obj.get("size").and_then(|v| v.as_u64()) {
                    cti.size = sz as u32;
                }
            } else {
                self.custom_type_info = None;
            }
        }

        if let Some(ss_obj) = obj.get("sampler_state").and_then(|v| v.as_object()) {
            if !ss_obj.is_empty() {
                let ss = self.sampler_state.get_or_insert(SamplerState {
                    filter: TextureFilter::Point,
                    wrapping: TextureWrap::Clamp,
                });
                if let Some(f) = ss_obj.get("filter").and_then(|v| v.as_str()) {
                    ss.filter = TextureFilter::from_name(f)?;
                }
                if let Some(w) = ss_obj.get("wrapping").and_then(|v| v.as_str()) {
                    ss.wrapping = TextureWrap::from_name(w)?;
                }
            } else {
                self.sampler_state = None;
            }
        }

        Ok(())
    }

    pub fn format_to_glsl(&self) -> String {
        if matches!(
            self.buffer_type,
            BufferType::StructBuffer | BufferType::RawBuffer
        ) {
            let struct_name = self
                .custom_type_info
                .as_ref()
                .map(|c| c.struct_name.as_str())
                .unwrap_or("");
            if matches!(
                self.access,
                BufferAccess::Readonly | BufferAccess::Writeonly
            ) && self.buffer_type == BufferType::RawBuffer
            {
                return format!(
                    "layout(binding = {}, std430) {} buffer s_{}Buffer {{ {} s_{}[]; }};",
                    self.register_slot,
                    self.access.name(),
                    self.name,
                    struct_name,
                    self.name
                );
            } else {
                return format!(
                    "layout(binding = {}, std430) buffer s_{}Buffer {{ {} s_{}[]; }};",
                    self.register_slot, self.name, struct_name, self.name
                );
            }
        }

        format!(
            "uniform {} {} s_{};",
            self.precision.name(),
            self.buffer_type.to_glsl_syntax(&self.texture_format),
            self.name
        )
    }
}
