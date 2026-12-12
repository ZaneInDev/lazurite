use anyhow::{anyhow, Result};
use std::io::Write;
use std::process::{Command, Stdio};

use crate::material::platform::ShaderPlatform;
use crate::material::stage::ShaderStage;

#[derive(Debug, Clone)]
pub struct Glslang {
    pub glslang_path: String,
}

impl Glslang {
    pub fn new(glslang_path: Option<&str>) -> Result<Self> {
        let paths: Vec<String> = match glslang_path {
            None => vec!["./glslang".to_string(), "glslang".to_string()],
            Some(p) => vec![p.to_string()],
        };

        for path in &paths {
            let mut cmd = Command::new(path);
            cmd.args(["--stdin", "-S", "frag"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            if let Ok(mut child) = cmd.spawn() {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(b"");
                }
                if let Ok(output) = child.wait_with_output() {
                    if !output.status.success() {
                        println!("{}", String::from_utf8_lossy(&output.stdout));
                        eprintln!("{}", String::from_utf8_lossy(&output.stderr));
                        return Err(anyhow!("glslang check returned non-zero status"));
                    }
                    return Ok(Self {
                        glslang_path: path.clone(),
                    });
                }
            }
        }

        Err(anyhow!(
            "Error! No valid GLSLANG validator was found in the list {:?}",
            paths
        ))
    }

    pub fn validate(
        &self,
        code: &[u8],
        platform: ShaderPlatform,
        stage: ShaderStage,
    ) -> Result<String> {
        let p_name = platform.name();
        if !p_name.starts_with("GLSL") && !p_name.starts_with("ESSL") {
            return Err(anyhow!(
                "Invalid platform \"{}\", only GLSL and ESSL platforms support glslang validation.",
                p_name
            ));
        }

        let stage_arg = match stage {
            ShaderStage::Compute => "comp",
            ShaderStage::Vertex => "vert",
            _ => "frag",
        };

        let mut version_string = p_name[p_name.len().saturating_sub(3)..].to_string();
        if matches!(
            platform,
            ShaderPlatform::ESSL_300 | ShaderPlatform::ESSL_310 | ShaderPlatform::ESSL_320
        ) {
            version_string.push_str("es");
        }

        let args = vec![
            "--stdin".to_string(),
            "-S".to_string(),
            stage_arg.to_string(),
            "--glsl-version".to_string(),
            version_string,
        ];

        let mut child = Command::new(&self.glslang_path)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(code)?;
        }

        let output = child.wait_with_output()?;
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
        full_log.push(format!("Command: {} {}", self.glslang_path, args.join(" ")));
        let joined = full_log.join("\n\n");

        if !output.status.success() {
            return Err(anyhow!(joined));
        }

        Ok(if has_log { joined } else { String::new() })
    }
}
