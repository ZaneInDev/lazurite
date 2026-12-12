use anyhow::{anyhow, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Precision {
    None,
    Lowp,
    Mediump,
    Highp,
}

impl Precision {
    pub fn from_u8(val: u8) -> Result<Self> {
        match val {
            0 => Ok(Precision::Lowp),
            1 => Ok(Precision::Mediump),
            2 => Ok(Precision::Highp),
            _ => Err(anyhow!("Unknown precision value: {}", val)),
        }
    }

    pub fn to_u8(&self) -> Option<u8> {
        match self {
            Precision::None => None,
            Precision::Lowp => Some(0),
            Precision::Mediump => Some(1),
            Precision::Highp => Some(2),
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "" | "none" => Ok(Precision::None),
            "lowp" => Ok(Precision::Lowp),
            "mediump" => Ok(Precision::Mediump),
            "highp" => Ok(Precision::Highp),
            _ => Err(anyhow!("Unknown precision name: {}", name)),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Precision::None => "none",
            Precision::Lowp => "lowp",
            Precision::Mediump => "mediump",
            Precision::Highp => "highp",
        }
    }
}
