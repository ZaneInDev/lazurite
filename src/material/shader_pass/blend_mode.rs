use anyhow::{anyhow, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendMode {
    NoneMode = 0,
    Unspecified = 255,
    Replace = 1,
    AlphaBlend = 2,
    ColorBlendAlphaAdd = 3,
    PreMultiplied = 4,
    InvertColor = 5,
    Additive = 6,
    AdditiveAlpha = 7,
    Multiply = 8,
    MultiplyBoth = 9,
    InverseSrcAlpha = 10,
    SrcAlpha = 11,
}

impl BlendMode {
    pub fn from_u16(val: u16) -> Result<Self> {
        match val {
            0 => Ok(BlendMode::NoneMode),
            1 => Ok(BlendMode::Replace),
            2 => Ok(BlendMode::AlphaBlend),
            3 => Ok(BlendMode::ColorBlendAlphaAdd),
            4 => Ok(BlendMode::PreMultiplied),
            5 => Ok(BlendMode::InvertColor),
            6 => Ok(BlendMode::Additive),
            7 => Ok(BlendMode::AdditiveAlpha),
            8 => Ok(BlendMode::Multiply),
            9 => Ok(BlendMode::MultiplyBoth),
            10 => Ok(BlendMode::InverseSrcAlpha),
            11 => Ok(BlendMode::SrcAlpha),
            _ => Err(anyhow!("Unknown BlendMode value: {}", val)),
        }
    }

    pub fn to_u16(&self) -> Option<u16> {
        match self {
            BlendMode::Unspecified => None,
            BlendMode::NoneMode => Some(0),
            BlendMode::Replace => Some(1),
            BlendMode::AlphaBlend => Some(2),
            BlendMode::ColorBlendAlphaAdd => Some(3),
            BlendMode::PreMultiplied => Some(4),
            BlendMode::InvertColor => Some(5),
            BlendMode::Additive => Some(6),
            BlendMode::AdditiveAlpha => Some(7),
            BlendMode::Multiply => Some(8),
            BlendMode::MultiplyBoth => Some(9),
            BlendMode::InverseSrcAlpha => Some(10),
            BlendMode::SrcAlpha => Some(11),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            BlendMode::Unspecified => "",
            BlendMode::NoneMode => "NoneMode",
            BlendMode::Replace => "Replace",
            BlendMode::AlphaBlend => "AlphaBlend",
            BlendMode::ColorBlendAlphaAdd => "ColorBlendAlphaAdd",
            BlendMode::PreMultiplied => "PreMultiplied",
            BlendMode::InvertColor => "InvertColor",
            BlendMode::Additive => "Additive",
            BlendMode::AdditiveAlpha => "AdditiveAlpha",
            BlendMode::Multiply => "Multiply",
            BlendMode::MultiplyBoth => "MultiplyBoth",
            BlendMode::InverseSrcAlpha => "InverseSrcAlpha",
            BlendMode::SrcAlpha => "SrcAlpha",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name {
            "" | "Unspecified" => Ok(BlendMode::Unspecified),
            "NoneMode" => Ok(BlendMode::NoneMode),
            "Replace" => Ok(BlendMode::Replace),
            "AlphaBlend" => Ok(BlendMode::AlphaBlend),
            "ColorBlendAlphaAdd" => Ok(BlendMode::ColorBlendAlphaAdd),
            "PreMultiplied" => Ok(BlendMode::PreMultiplied),
            "InvertColor" => Ok(BlendMode::InvertColor),
            "Additive" => Ok(BlendMode::Additive),
            "AdditiveAlpha" => Ok(BlendMode::AdditiveAlpha),
            "Multiply" => Ok(BlendMode::Multiply),
            "MultiplyBoth" => Ok(BlendMode::MultiplyBoth),
            "InverseSrcAlpha" => Ok(BlendMode::InverseSrcAlpha),
            "SrcAlpha" => Ok(BlendMode::SrcAlpha),
            _ => Err(anyhow!("Unknown BlendMode name: {}", name)),
        }
    }
}
