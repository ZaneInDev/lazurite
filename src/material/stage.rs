use anyhow::{anyhow, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShaderStage {
    Vertex = 0,
    Fragment = 1,
    Compute = 2,
    Unknown = 3,
}

impl ShaderStage {
    pub fn all() -> [ShaderStage; 4] {
        [
            ShaderStage::Vertex,
            ShaderStage::Fragment,
            ShaderStage::Compute,
            ShaderStage::Unknown,
        ]
    }

    pub fn from_u8(val: u8) -> Result<Self> {
        match val {
            0 => Ok(ShaderStage::Vertex),
            1 => Ok(ShaderStage::Fragment),
            2 => Ok(ShaderStage::Compute),
            3 => Ok(ShaderStage::Unknown),
            _ => Err(anyhow!("Unknown shader stage index: {}", val)),
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "Vertex" => Ok(ShaderStage::Vertex),
            "Fragment" => Ok(ShaderStage::Fragment),
            "Compute" => Ok(ShaderStage::Compute),
            "Unknown" => Ok(ShaderStage::Unknown),
            _ => Err(anyhow!("Unknown shader stage name: {}", name)),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ShaderStage::Vertex => "Vertex",
            ShaderStage::Fragment => "Fragment",
            ShaderStage::Compute => "Compute",
            ShaderStage::Unknown => "Unknown",
        }
    }
}
