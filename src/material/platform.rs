use anyhow::{anyhow, Result};
use crate::material::format_version::FormatVersion;

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShaderPlatform {
    Direct3D_SM40,
    Direct3D_SM50,
    Direct3D_SM60,
    Direct3D_SM65,
    Direct3D_XB1,
    Direct3D_XBX,
    GLSL_120,
    GLSL_430,
    ESSL_100,
    ESSL_300,
    ESSL_310,
    ESSL_320,
    Metal,
    Vulkan,
    Nvn,
    PSSL,
    Unknown,
}

enum PlatformMapEntry {
    Id(u8),
    Redirect(ShaderPlatform),
}

impl ShaderPlatform {
    pub fn all() -> [ShaderPlatform; 17] {
        [
            ShaderPlatform::Direct3D_SM40,
            ShaderPlatform::Direct3D_SM50,
            ShaderPlatform::Direct3D_SM60,
            ShaderPlatform::Direct3D_SM65,
            ShaderPlatform::Direct3D_XB1,
            ShaderPlatform::Direct3D_XBX,
            ShaderPlatform::GLSL_120,
            ShaderPlatform::GLSL_430,
            ShaderPlatform::ESSL_100,
            ShaderPlatform::ESSL_300,
            ShaderPlatform::ESSL_310,
            ShaderPlatform::ESSL_320,
            ShaderPlatform::Metal,
            ShaderPlatform::Vulkan,
            ShaderPlatform::Nvn,
            ShaderPlatform::PSSL,
            ShaderPlatform::Unknown,
        ]
    }

    pub fn name(&self) -> &'static str {
        match self {
            ShaderPlatform::Direct3D_SM40 => "Direct3D_SM40",
            ShaderPlatform::Direct3D_SM50 => "Direct3D_SM50",
            ShaderPlatform::Direct3D_SM60 => "Direct3D_SM60",
            ShaderPlatform::Direct3D_SM65 => "Direct3D_SM65",
            ShaderPlatform::Direct3D_XB1 => "Direct3D_XB1",
            ShaderPlatform::Direct3D_XBX => "Direct3D_XBX",
            ShaderPlatform::GLSL_120 => "GLSL_120",
            ShaderPlatform::GLSL_430 => "GLSL_430",
            ShaderPlatform::ESSL_100 => "ESSL_100",
            ShaderPlatform::ESSL_300 => "ESSL_300",
            ShaderPlatform::ESSL_310 => "ESSL_310",
            ShaderPlatform::ESSL_320 => "ESSL_320",
            ShaderPlatform::Metal => "Metal",
            ShaderPlatform::Vulkan => "Vulkan",
            ShaderPlatform::Nvn => "Nvn",
            ShaderPlatform::PSSL => "PSSL",
            ShaderPlatform::Unknown => "Unknown",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        Self::all()
            .into_iter()
            .find(|p| p.name() == name)
            .ok_or_else(|| anyhow!("Unknown shader platform: {}", name))
    }

    pub fn minimal_id(&self) -> u8 {
        match self {
            ShaderPlatform::Direct3D_SM40 => 1,
            ShaderPlatform::Direct3D_SM50 => 2,
            ShaderPlatform::Direct3D_SM60 => 3,
            ShaderPlatform::Direct3D_SM65 => 4,
            ShaderPlatform::Direct3D_XB1 => 5,
            ShaderPlatform::Direct3D_XBX => 6,
            ShaderPlatform::GLSL_120 => 7,
            ShaderPlatform::GLSL_430 => 8,
            ShaderPlatform::ESSL_100 => 9,
            ShaderPlatform::ESSL_300 => 10,
            ShaderPlatform::ESSL_310 => 11,
            ShaderPlatform::ESSL_320 => 12,
            ShaderPlatform::Metal => 13,
            ShaderPlatform::Vulkan => 14,
            ShaderPlatform::Nvn => 15,
            ShaderPlatform::PSSL => 16,
            ShaderPlatform::Unknown => 17,
        }
    }

    pub fn from_minimal_id(id: u8) -> Result<Self> {
        Self::all()
            .into_iter()
            .find(|p| p.minimal_id() == id)
            .ok_or_else(|| anyhow!("Unknown minimal platform id: {}", id))
    }

    fn platform_mapping(format: FormatVersion) -> Vec<(ShaderPlatform, PlatformMapEntry)> {
        use PlatformMapEntry::*;
        use ShaderPlatform::*;
        if format.greater_or_equal(26, 2) {
            vec![
                (Direct3D_SM40, Id(0)),
                (Direct3D_SM50, Id(1)),
                (Direct3D_SM60, Id(2)),
                (Direct3D_SM65, Id(3)),
                (Direct3D_XB1, Id(4)),
                (Direct3D_XBX, Id(5)),
                (GLSL_120, Id(6)),
                (GLSL_430, Id(7)),
                (ESSL_310, Id(8)),
                (ESSL_320, Id(9)),
                (Metal, Id(10)),
                (Vulkan, Id(11)),
                (PSSL, Id(12)),
                (Unknown, Id(13)),
                (ESSL_300, Redirect(ESSL_310)),
            ]
        } else if format.greater_or_equal(25, 1) {
            vec![
                (Direct3D_SM40, Id(0)),
                (Direct3D_SM50, Id(1)),
                (Direct3D_SM60, Id(2)),
                (Direct3D_SM65, Id(3)),
                (Direct3D_XB1, Id(4)),
                (Direct3D_XBX, Id(5)),
                (GLSL_120, Id(6)),
                (GLSL_430, Id(7)),
                (ESSL_310, Id(8)),
                (Metal, Id(9)),
                (Vulkan, Id(10)),
                (PSSL, Id(11)),
                (Unknown, Id(12)),
                (ESSL_300, Redirect(ESSL_310)),
            ]
        } else if format.greater_or_equal(25, 0) {
            vec![
                (Direct3D_SM40, Id(0)),
                (Direct3D_SM50, Id(1)),
                (Direct3D_SM60, Id(2)),
                (Direct3D_SM65, Id(3)),
                (Direct3D_XB1, Id(4)),
                (Direct3D_XBX, Id(5)),
                (GLSL_120, Id(6)),
                (GLSL_430, Id(7)),
                (ESSL_310, Id(8)),
                (Metal, Id(9)),
                (Vulkan, Id(10)),
                (Nvn, Id(11)),
                (PSSL, Id(12)),
                (Unknown, Id(13)),
                (ESSL_300, Redirect(ESSL_310)),
            ]
        } else if format.greater_or_equal(22, 2) {
            vec![
                (Direct3D_SM40, Id(0)),
                (Direct3D_SM50, Id(1)),
                (Direct3D_SM60, Id(2)),
                (Direct3D_SM65, Id(3)),
                (Direct3D_XB1, Id(4)),
                (Direct3D_XBX, Id(5)),
                (GLSL_120, Id(6)),
                (GLSL_430, Id(7)),
                (ESSL_300, Id(8)),
                (ESSL_310, Id(9)),
                (Metal, Id(10)),
                (Vulkan, Id(11)),
                (Nvn, Id(12)),
                (PSSL, Id(13)),
                (Unknown, Id(14)),
            ]
        } else {
            vec![
                (Direct3D_SM40, Id(0)),
                (Direct3D_SM50, Id(1)),
                (Direct3D_SM60, Id(2)),
                (Direct3D_SM65, Id(3)),
                (Direct3D_XB1, Id(4)),
                (Direct3D_XBX, Id(5)),
                (GLSL_120, Id(6)),
                (GLSL_430, Id(7)),
                (ESSL_100, Id(8)),
                (ESSL_300, Id(9)),
                (ESSL_310, Id(10)),
                (Metal, Id(11)),
                (Vulkan, Id(12)),
                (Nvn, Id(13)),
                (PSSL, Id(14)),
                (Unknown, Id(15)),
            ]
        }
    }

    pub fn get_value(&self, format: FormatVersion) -> Result<u8> {
        let mapping = Self::platform_mapping(format);
        let entry = mapping.iter().find(|(p, _)| p == self).map(|(_, e)| e);
        match entry {
            Some(PlatformMapEntry::Id(v)) => Ok(*v),
            Some(PlatformMapEntry::Redirect(target)) => target.get_value(format),
            None => Err(anyhow!(
                "Platform {:?} is not supported in version {:?}!",
                self,
                format
            )),
        }
    }

    pub fn from_value(value: u8, format: FormatVersion) -> Result<Self> {
        let mapping = Self::platform_mapping(format);
        for (p, entry) in mapping {
            if let PlatformMapEntry::Id(v) = entry {
                if v == value {
                    return Ok(p);
                }
            }
        }
        Err(anyhow!(
            "Invalid platform value {} for version {:?}",
            value,
            format
        ))
    }

    pub fn get_name(&self, format: FormatVersion) -> Result<&'static str> {
        let mapping = Self::platform_mapping(format);
        let entry = mapping.iter().find(|(p, _)| p == self).map(|(_, e)| e);
        match entry {
            Some(PlatformMapEntry::Id(_)) => Ok(self.name()),
            Some(PlatformMapEntry::Redirect(target)) => Ok(target.name()),
            None => Err(anyhow!(
                "Platform {:?} is not supported in version {:?}!",
                self,
                format
            )),
        }
    }

    pub fn get_list(format: FormatVersion) -> Vec<ShaderPlatform> {
        Self::platform_mapping(format)
            .into_iter()
            .filter_map(|(p, e)| match e {
                PlatformMapEntry::Id(_) => Some(p),
                PlatformMapEntry::Redirect(_) => None,
            })
            .collect()
    }

    pub fn file_extension(&self) -> &'static str {
        let n = self.name();
        if n.starts_with("Direct3D") {
            "dxbc"
        } else if n.starts_with("GLSL") || n.starts_with("ESSL") {
            "glsl"
        } else if n == "Metal" {
            "metal"
        } else if n == "Vulkan" {
            "spirv"
        } else {
            "bin"
        }
    }
}
