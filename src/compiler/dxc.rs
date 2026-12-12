use anyhow::{anyhow, Result};
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::NamedTempFile;

use crate::compiler::macro_define::MacroDefine;
use crate::material::platform::ShaderPlatform;
use crate::material::stage::ShaderStage;

#[derive(Debug, Clone)]
pub struct DxcCompiler {
    pub dxc_path: String,
}

impl DxcCompiler {
    pub fn new(dxc_path: Option<&str>) -> Result<Self> {
        let paths: Vec<String> = match dxc_path {
            None => vec!["./dxc".to_string(), "dxc".to_string()],
            Some(p) => vec![p.to_string()],
        };

        for path in &paths {
            if let Ok(output) = Command::new(path).arg("-help").output() {
                if !output.status.success() {
                    println!("{}", String::from_utf8_lossy(&output.stdout));
                    eprintln!("{}", String::from_utf8_lossy(&output.stderr));
                    return Err(anyhow!("DXC returned non-zero status on -help"));
                }
                return Ok(Self {
                    dxc_path: path.clone(),
                });
            }
        }

        Err(anyhow!(
            "Error! No valid DXC compiler was found in the list {:?}",
            paths
        ))
    }

    pub fn compile(
        &self,
        file: &Path,
        platform: ShaderPlatform,
        stage: ShaderStage,
        entry_point: Option<&str>,
        include: &[String],
        defines: &[MacroDefine],
        options: &[String],
    ) -> Result<Vec<u8>> {
        let p_name = platform.name();
        if !p_name.starts_with("Direct3D_SM") {
            return Err(anyhow!(
                "{} shaders cannot be compiled with DXC compiler!",
                p_name
            ));
        }

        let mut args: Vec<String> = vec![file.to_string_lossy().to_string()];

        let profile = match stage {
            ShaderStage::Compute => "cs",
            ShaderStage::Vertex => "vs",
            _ => "ps",
        };
        let version = p_name.strip_prefix("Direct3D_SM").unwrap_or("65");
        let chars: Vec<String> = version.chars().map(|c| c.to_string()).collect();
        let target = format!("{}_{}", profile, chars.join("_"));
        args.extend(["-T".to_string(), target]);

        if let Some(ep) = entry_point {
            if !ep.is_empty() {
                args.extend(["-E".to_string(), ep.to_string()]);
            }
        }

        for item in include {
            args.extend(["-I".to_string(), item.clone()]);
        }

        for define in defines {
            args.extend(["-D".to_string(), define.format_dxc()]);
        }

        args.extend(options.iter().cloned());

        let temp_file = NamedTempFile::new()?;
        let temp_path = temp_file.path().to_path_buf();
        args.extend(["-Fo".to_string(), temp_path.to_string_lossy().to_string()]);

        let output = Command::new(&self.dxc_path).args(&args).output()?;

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
        full_log.push(format!("Command: {} {}", self.dxc_path, args.join(" ")));
        let joined = full_log.join("\n\n");

        if !output.status.success() {
            return Err(anyhow!(joined));
        }

        if has_log {
            println!("{}", joined);
        }

        let bytes = fs::read(&temp_path)?;
        Ok(bytes)
    }
}
