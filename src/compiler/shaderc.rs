use anyhow::{anyhow, Result};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::process::Command;
use tempfile::NamedTempFile;

use crate::compiler::macro_define::MacroDefine;
use crate::material::platform::ShaderPlatform;
use crate::material::shader_pass::bgfx_shader::BgfxShader;
use crate::material::stage::ShaderStage;

#[derive(Debug, Clone)]
pub struct ShadercCompiler {
    pub shaderc_path: String,
}

impl ShadercCompiler {
    pub fn new(shaderc_path: Option<&str>) -> Result<Self> {
        let paths: Vec<String> = match shaderc_path {
            None => vec!["./shaderc".to_string(), "shaderc".to_string()],
            Some(p) => vec![p.to_string()],
        };

        for path in &paths {
            if let Ok(output) = Command::new(path).arg("-v").output() {
                if !output.status.success() {
                    println!("{}", String::from_utf8_lossy(&output.stdout));
                    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
                    return Err(anyhow!("SHADERC returned non-zero status on -v"));
                }
                return Ok(Self {
                    shaderc_path: path.clone(),
                });
            }
        }

        Err(anyhow!(
            "Error! No valid SHADERC compiler was found in the list {:?}",
            paths
        ))
    }

    pub fn compile(
        &self,
        file: &Path,
        platform: ShaderPlatform,
        stage: ShaderStage,
        varying_def: Option<&Path>,
        include: &[String],
        defines: &[MacroDefine],
        options: &[String],
    ) -> Result<BgfxShader> {
        let mut args = vec!["-f".to_string(), file.to_string_lossy().to_string()];

        let p_name = platform.name();
        let device = if platform == ShaderPlatform::Metal {
            "ios"
        } else if p_name.starts_with("ESSL") {
            "android"
        } else if p_name.starts_with("GLSL") {
            "linux"
        } else if p_name.starts_with("Direct3D") {
            "windows"
        } else {
            ""
        };
        if !device.is_empty() {
            args.extend(["--platform".to_string(), device.to_string()]);
        }

        let profile = if platform == ShaderPlatform::Direct3D_SM40 {
            "s_4_0".to_string()
        } else if platform == ShaderPlatform::Vulkan {
            "spirv".to_string()
        } else if matches!(platform, ShaderPlatform::Metal | ShaderPlatform::PSSL) {
            p_name.to_lowercase()
        } else if p_name.starts_with("Direct3D_SM") {
            "s_5_0".to_string()
        } else if let Some(ver) = p_name.strip_prefix("GLSL_") {
            ver.to_string()
        } else if let Some(ver) = p_name.strip_prefix("ESSL_") {
            format!("{}_es", ver)
        } else {
            String::new()
        };
        if !profile.is_empty() {
            args.extend(["-p".to_string(), profile]);
        }

        args.push("--type".to_string());
        match stage {
            ShaderStage::Compute => args.push("compute".to_string()),
            ShaderStage::Vertex => args.push("vertex".to_string()),
            _ => args.push("fragment".to_string()),
        }

        if let Some(vdef) = varying_def {
            args.extend([
                "--varyingdef".to_string(),
                vdef.to_string_lossy().to_string(),
            ]);
        }

        for item in include {
            args.extend(["-i".to_string(), item.clone()]);
        }

        if !defines.is_empty() {
            let joined = defines
                .iter()
                .map(|d| d.format_bgfx())
                .collect::<Vec<_>>()
                .join(";");
            args.extend(["--define".to_string(), joined]);
        }

        args.extend(options.iter().cloned());

        let temp_file = NamedTempFile::new()?;
        let temp_path = temp_file.path().to_path_buf();
        args.extend(["-o".to_string(), temp_path.to_string_lossy().to_string()]);

        let output = Command::new(&self.shaderc_path).args(&args).output()?;

        let mut log = Vec::new();
        if !output.stdout.is_empty() {
            log.push(String::from_utf8_lossy(&output.stdout).to_string());
        }
        if !output.stderr.is_empty() {
            log.push(String::from_utf8_lossy(&output.stderr).to_string());
        }

        let has_log = !log.is_empty();
        let mut full_log = vec![String::new()];
        full_log.extend(log);
        full_log.push(format!("Command: {} {}", self.shaderc_path, args.join(" ")));
        let joined = full_log.join("\n\n");

        if !output.status.success() {
            return Err(anyhow!(joined));
        }

        if has_log {
            println!("{}", joined);
        }

        let mut reader = BufReader::new(File::open(&temp_path)?);
        let mut bgfx_shader = BgfxShader::new();
        bgfx_shader.read(&mut reader, platform, stage)?;
        Ok(bgfx_shader)
    }
}

pub fn generate_bgfx_defines(platform: ShaderPlatform, stage: ShaderStage) -> Vec<MacroDefine> {
    let keys = [
        "BX_PLATFORM_ANDROID",
        "BX_PLATFORM_EMSCRIPTEN",
        "BX_PLATFORM_IOS",
        "BX_PLATFORM_LINUX",
        "BX_PLATFORM_OSX",
        "BX_PLATFORM_PS4",
        "BX_PLATFORM_WINDOWS",
        "BX_PLATFORM_XBOXONE",
        "BGFX_SHADER_LANGUAGE_GLSL",
        "BGFX_SHADER_LANGUAGE_HLSL",
        "BGFX_SHADER_LANGUAGE_METAL",
        "BGFX_SHADER_LANGUAGE_PSSL",
        "BGFX_SHADER_LANGUAGE_SPIRV",
        "BGFX_SHADER_TYPE_COMPUTE",
        "BGFX_SHADER_TYPE_FRAGMENT",
        "BGFX_SHADER_TYPE_VERTEX",
    ];

    let mut defines: BTreeMap<&str, i64> = keys.into_iter().map(|k| (k, 0)).collect();

    match stage {
        ShaderStage::Compute => {
            defines.insert("BGFX_SHADER_TYPE_COMPUTE", 1);
        }
        ShaderStage::Vertex => {
            defines.insert("BGFX_SHADER_TYPE_VERTEX", 1);
        }
        _ => {
            defines.insert("BGFX_SHADER_TYPE_FRAGMENT", 1);
        }
    }

    let p_name = platform.name();
    if platform == ShaderPlatform::Metal {
        defines.insert("BX_PLATFORM_IOS", 1);
        defines.insert("BGFX_SHADER_LANGUAGE_METAL", 1);
    } else if let Some(ver) = p_name.strip_prefix("ESSL_") {
        defines.insert("BX_PLATFORM_ANDROID", 1);
        defines.insert("BGFX_SHADER_LANGUAGE_GLSL", ver.parse().unwrap_or(0));
    } else if let Some(ver) = p_name.strip_prefix("GLSL_") {
        defines.insert("BX_PLATFORM_LINUX", 1);
        defines.insert("BGFX_SHADER_LANGUAGE_GLSL", ver.parse().unwrap_or(0));
    } else if p_name.starts_with("Direct3D") {
        defines.insert("BX_PLATFORM_WINDOWS", 1);
        defines.insert(
            "BGFX_SHADER_LANGUAGE_HLSL",
            if platform == ShaderPlatform::Direct3D_SM40 {
                400
            } else {
                500
            },
        );
    } else if platform == ShaderPlatform::PSSL {
        defines.insert("BX_PLATFORM_PS4", 1);
        defines.insert("BGFX_SHADER_LANGUAGE_PSSL", 1);
    } else if platform == ShaderPlatform::Vulkan {
        defines.insert("BGFX_SHADER_LANGUAGE_SPIRV", 1);
    }

    defines
        .into_iter()
        .map(|(k, v)| MacroDefine::new_int(k, v))
        .collect()
}
