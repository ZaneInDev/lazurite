use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::io::{Read, Write};

use crate::material::precision::Precision;
use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    Flat = 0,
    None = 255,
    Smooth = 1,
    Noperspective = 2,
    Centroid = 3,
}

impl Interpolation {
    pub fn from_u8(val: u8) -> Result<Self> {
        match val {
            0 => Ok(Interpolation::Flat),
            1 => Ok(Interpolation::Smooth),
            2 => Ok(Interpolation::Noperspective),
            3 => Ok(Interpolation::Centroid),
            _ => Err(anyhow!("Unknown Interpolation value: {}", val)),
        }
    }

    pub fn to_u8(&self) -> Option<u8> {
        match self {
            Interpolation::None => None,
            Interpolation::Flat => Some(0),
            Interpolation::Smooth => Some(1),
            Interpolation::Noperspective => Some(2),
            Interpolation::Centroid => Some(3),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Interpolation::None => "none",
            Interpolation::Flat => "flat",
            Interpolation::Smooth => "smooth",
            Interpolation::Noperspective => "noperspective",
            Interpolation::Centroid => "centroid",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "" | "none" => Ok(Interpolation::None),
            "flat" => Ok(Interpolation::Flat),
            "smooth" => Ok(Interpolation::Smooth),
            "noperspective" => Ok(Interpolation::Noperspective),
            "centroid" => Ok(Interpolation::Centroid),
            _ => Err(anyhow!("Unknown Interpolation name: {}", name)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputType {
    Float = 0,
    Vec2 = 1,
    Vec3 = 2,
    Vec4 = 3,
    Int = 4,
    Ivec2 = 5,
    Ivec3 = 6,
    Ivec4 = 7,
    Uint = 8,
    Uvec2 = 9,
    Uvec3 = 10,
    Uvec4 = 11,
    Mat4 = 12,
}

impl InputType {
    pub fn from_u8(val: u8) -> Result<Self> {
        match val {
            0 => Ok(InputType::Float),
            1 => Ok(InputType::Vec2),
            2 => Ok(InputType::Vec3),
            3 => Ok(InputType::Vec4),
            4 => Ok(InputType::Int),
            5 => Ok(InputType::Ivec2),
            6 => Ok(InputType::Ivec3),
            7 => Ok(InputType::Ivec4),
            8 => Ok(InputType::Uint),
            9 => Ok(InputType::Uvec2),
            10 => Ok(InputType::Uvec3),
            11 => Ok(InputType::Uvec4),
            12 => Ok(InputType::Mat4),
            _ => Err(anyhow!("Unknown InputType: {}", val)),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            InputType::Float => "float",
            InputType::Vec2 => "vec2",
            InputType::Vec3 => "vec3",
            InputType::Vec4 => "vec4",
            InputType::Int => "int",
            InputType::Ivec2 => "ivec2",
            InputType::Ivec3 => "ivec3",
            InputType::Ivec4 => "ivec4",
            InputType::Uint => "uint",
            InputType::Uvec2 => "uvec2",
            InputType::Uvec3 => "uvec3",
            InputType::Uvec4 => "uvec4",
            InputType::Mat4 => "mat4",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "float" => Ok(InputType::Float),
            "vec2" => Ok(InputType::Vec2),
            "vec3" => Ok(InputType::Vec3),
            "vec4" => Ok(InputType::Vec4),
            "int" => Ok(InputType::Int),
            "ivec2" => Ok(InputType::Ivec2),
            "ivec3" => Ok(InputType::Ivec3),
            "ivec4" => Ok(InputType::Ivec4),
            "uint" => Ok(InputType::Uint),
            "uvec2" => Ok(InputType::Uvec2),
            "uvec3" => Ok(InputType::Uvec3),
            "uvec4" => Ok(InputType::Uvec4),
            "mat4" => Ok(InputType::Mat4),
            _ => Err(anyhow!("Unknown InputType name: {}", name)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputSemantic {
    pub index: u8,
    pub sub_index: u8,
}

impl InputSemantic {
    const TYPES: [(&'static str, &'static str, bool); 10] = [
        ("POSITION", "position", false),
        ("NORMAL", "normal", false),
        ("TANGENT", "tangent", false),
        ("BITANGENT", "bitangent", false),
        ("COLOR", "color", true),
        ("BLENDINDICES", "indices", false),
        ("BLENDWEIGHT", "weight", false),
        ("TEXCOORD", "texcoord", true),
        ("UNKNOWN", "unknown", true),
        ("FRONTFACING", "frontFacing", false),
    ];

    pub fn get_name(&self) -> String {
        let (name, _, is_ranged) = Self::TYPES
            .get(self.index as usize)
            .copied()
            .unwrap_or(("UNKNOWN", "unknown", true));
        if is_ranged {
            format!("{}{}", name, self.sub_index)
        } else {
            name.to_string()
        }
    }

    pub fn get_variable_name(&self) -> String {
        let (_, name, is_ranged) = Self::TYPES
            .get(self.index as usize)
            .copied()
            .unwrap_or(("UNKNOWN", "unknown", true));
        if is_ranged {
            format!("{}{}", name, self.sub_index)
        } else {
            name.to_string()
        }
    }

    pub fn from_name(name: &str) -> Self {
        let mut semantic = Self::default();
        for (i, (attr_type, _, _)) in Self::TYPES.iter().enumerate() {
            if let Some(rest) = name.strip_prefix(attr_type) {
                semantic.index = i as u8;
                if !rest.is_empty() {
                    if let Ok(sub) = rest.parse::<u8>() {
                        semantic.sub_index = sub;
                    }
                }
                break;
            }
        }
        semantic
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaderInput {
    pub name: String,
    pub input_type: InputType,
    pub semantic: InputSemantic,
    pub per_instance: bool,
    pub precision: Precision,
    pub interpolation: Interpolation,
}

impl Default for ShaderInput {
    fn default() -> Self {
        Self::new()
    }
}

impl ShaderInput {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            input_type: InputType::Float,
            semantic: InputSemantic::default(),
            per_instance: false,
            precision: Precision::None,
            interpolation: Interpolation::None,
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R) -> Result<()> {
        self.name = util::read_string(r)?;
        self.input_type = InputType::from_u8(util::read_u8(r)?)?;
        self.semantic = InputSemantic {
            index: util::read_u8(r)?,
            sub_index: util::read_u8(r)?,
        };
        self.per_instance = util::read_bool(r)?;

        self.precision = if util::read_bool(r)? {
            Precision::from_u8(util::read_u8(r)?)?
        } else {
            Precision::None
        };

        self.interpolation = if util::read_bool(r)? {
            Interpolation::from_u8(util::read_u8(r)?)?
        } else {
            Interpolation::None
        };

        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W) -> Result<()> {
        util::write_string(w, &self.name)?;
        util::write_u8(w, self.input_type as u8)?;
        util::write_u8(w, self.semantic.index)?;
        util::write_u8(w, self.semantic.sub_index)?;
        util::write_bool(w, self.per_instance)?;

        util::write_bool(w, self.precision != Precision::None)?;
        if let Some(p) = self.precision.to_u8() {
            util::write_u8(w, p)?;
        }

        util::write_bool(w, self.interpolation != Interpolation::None)?;
        if let Some(i) = self.interpolation.to_u8() {
            util::write_u8(w, i)?;
        }

        Ok(())
    }

    pub fn serialize_properties(&self) -> Value {
        json!({
            "name": self.name,
            "type": self.input_type.name(),
            "semantic": self.semantic.get_name(),
            "per_instance": self.per_instance,
            "precision": if self.precision != Precision::None { self.precision.name() } else { "" },
            "interpolation": if self.interpolation != Interpolation::None { self.interpolation.name() } else { "" },
        })
    }

    pub fn load(&mut self, obj: &Value) -> Result<()> {
        self.name = obj["name"].as_str().unwrap_or_default().to_string();
        self.input_type = InputType::from_name(obj["type"].as_str().unwrap_or("float"))?;
        self.semantic = InputSemantic::from_name(obj["semantic"].as_str().unwrap_or(""));
        self.per_instance = obj["per_instance"].as_bool().unwrap_or(false);
        self.precision = Precision::from_name(obj["precision"].as_str().unwrap_or(""))?;
        self.interpolation =
            Interpolation::from_name(obj["interpolation"].as_str().unwrap_or(""))?;
        Ok(())
    }

    pub fn serialize_minimal(&self) -> Value {
        json!([
            self.name,
            self.input_type as u8,
            self.semantic.index,
            self.semantic.sub_index,
            if self.per_instance { 1 } else { 0 },
            self.precision.to_u8().map(|v| v as i32).unwrap_or(-1),
            self.interpolation.to_u8().map(|v| v as i32).unwrap_or(-1),
        ])
    }

    pub fn load_minimal(&mut self, obj: &Value) -> Result<()> {
        let arr = obj
            .as_array()
            .ok_or_else(|| anyhow!("Expected array for ShaderInput"))?;
        self.name = arr[0].as_str().unwrap_or_default().to_string();
        self.input_type = InputType::from_u8(arr[1].as_u64().unwrap_or(0) as u8)?;
        self.semantic.index = arr[2].as_u64().unwrap_or(0) as u8;
        self.semantic.sub_index = arr[3].as_u64().unwrap_or(0) as u8;
        self.per_instance = arr[4].as_i64().unwrap_or(0) != 0;
        let p = arr[5].as_i64().unwrap_or(-1);
        self.precision = if p != -1 {
            Precision::from_u8(p as u8)?
        } else {
            Precision::None
        };
        let interp = arr[6].as_i64().unwrap_or(-1);
        self.interpolation = if interp != -1 {
            Interpolation::from_u8(interp as u8)?
        } else {
            Interpolation::None
        };
        Ok(())
    }
}
