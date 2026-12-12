use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use crate::material::format_version::FormatVersion;
use crate::material::platform::ShaderPlatform;
use crate::material::shader_pass::bgfx_shader::BgfxShader;
use crate::material::shader_pass::shader_input::ShaderInput;
use crate::material::stage::ShaderStage;
use crate::util;

#[derive(Debug, Clone)]
pub struct ShaderDefinition {
    pub stage: ShaderStage,
    pub platform: ShaderPlatform,
    pub inputs: Vec<ShaderInput>,
    pub hash: u64,
    pub bgfx_shader: BgfxShader,
    pub bgfx_shader_index: Option<u32>,
}

impl Default for ShaderDefinition {
    fn default() -> Self {
        Self::new()
    }
}

impl ShaderDefinition {
    pub fn new() -> Self {
        Self {
            stage: ShaderStage::Unknown,
            platform: ShaderPlatform::Unknown,
            inputs: Vec::new(),
            hash: 0,
            bgfx_shader: BgfxShader::new(),
            bgfx_shader_index: None,
        }
    }

    pub fn read<R: Read>(&mut self, r: &mut R, format: FormatVersion) -> Result<()> {
        if format.greater_or_equal(28, 0) {
            self.stage = ShaderStage::from_u8(util::read_u8(r)?)?;
            self.platform = ShaderPlatform::from_value(util::read_u8(r)?, format)?;
        } else {
            self.stage = ShaderStage::from_name(&util::read_string(r)?)?;
            self.platform = ShaderPlatform::from_name(&util::read_string(r)?)?;

            let stage_index = util::read_u8(r)?;
            if (self.stage as u8) != stage_index {
                return Err(anyhow!(
                    "Stage name \"{}\" and index \"{}\" do not match! Index \"{}\" was expected.",
                    self.stage.name(),
                    stage_index,
                    self.stage as u8
                ));
            }

            let platform_index = util::read_u8(r)?;
            let expected_platform_idx = self.platform.get_value(format)?;
            if expected_platform_idx != platform_index {
                return Err(anyhow!(
                    "Platform name \"{}\" and index \"{}\" do not match! Index \"{}\" was expected.",
                    self.platform.name(),
                    platform_index,
                    expected_platform_idx
                ));
            }
        }

        let input_count = util::read_u16(r)? as usize;
        self.inputs = Vec::with_capacity(input_count);
        for _ in 0..input_count {
            let mut inp = ShaderInput::new();
            inp.read(r)?;
            self.inputs.push(inp);
        }

        self.hash = util::read_u64(r)?;

        if format.greater_or_equal(28, 0) {
            self.bgfx_shader_index = Some(util::read_u32(r)?);
        } else {
            let arr = util::read_array(r)?;
            let mut cursor = Cursor::new(arr);
            self.bgfx_shader
                .read(&mut cursor, self.platform, self.stage)?;
        }

        Ok(())
    }

    pub fn write<W: Write>(&self, w: &mut W, format: FormatVersion) -> Result<()> {
        if !format.greater_or_equal(28, 0) {
            util::write_string(w, self.stage.name())?;
            util::write_string(w, self.platform.get_name(format)?)?;
        }

        util::write_u8(w, self.stage as u8)?;
        util::write_u8(w, self.platform.get_value(format)?)?;

        util::write_u16(w, self.inputs.len() as u16)?;
        for inp in &self.inputs {
            inp.write(w)?;
        }

        util::write_u64(w, self.hash)?;

        if format.greater_or_equal(28, 0) {
            util::write_u32(w, self.bgfx_shader_index.unwrap_or(0))?;
        } else {
            let mut buf = Vec::new();
            self.bgfx_shader
                .write(&mut buf, self.platform, self.stage)?;
            util::write_array(w, &buf)?;
        }

        Ok(())
    }

    pub fn get_shader_file_name(&self, index: usize) -> String {
        format!(
            "{}.{}.{}.{}",
            index,
            self.platform.name(),
            self.stage.name(),
            self.platform.file_extension()
        )
    }

    pub fn serialize_properties(&self, index: Option<usize>) -> Value {
        let mut map = serde_json::Map::new();
        if let Some(idx) = index {
            map.insert(
                "file_name".to_string(),
                Value::String(self.get_shader_file_name(idx)),
            );
        }
        map.insert(
            "stage".to_string(),
            Value::String(self.stage.name().to_string()),
        );
        map.insert(
            "platform".to_string(),
            Value::String(self.platform.name().to_string()),
        );
        map.insert(
            "inputs".to_string(),
            Value::Array(self.inputs.iter().map(|i| i.serialize_properties()).collect()),
        );
        map.insert("hash".to_string(), json!(self.hash));
        map.insert(
            "bgfx_shader".to_string(),
            self.bgfx_shader.serialize_properties(),
        );
        Value::Object(map)
    }

    pub fn serialize_minimal(&self, input_definitions: &[ShaderInput]) -> Value {
        let indices: Vec<usize> = self
            .inputs
            .iter()
            .filter_map(|inp| input_definitions.iter().position(|x| x == inp))
            .collect();
        json!([
            self.stage as u8,
            self.platform.minimal_id(),
            indices
        ])
    }

    pub fn load_minimal(&mut self, obj: &Value, input_definitions: &[ShaderInput]) -> Result<()> {
        let arr = obj
            .as_array()
            .ok_or_else(|| anyhow!("Expected array for ShaderDefinition"))?;
        self.stage = ShaderStage::from_u8(arr[0].as_u64().unwrap_or(3) as u8)?;
        self.platform = ShaderPlatform::from_minimal_id(arr[1].as_u64().unwrap_or(17) as u8)?;
        self.inputs.clear();
        if let Some(idx_arr) = arr[2].as_array() {
            for idx_val in idx_arr {
                if let Some(idx) = idx_val.as_u64() {
                    if let Some(inp) = input_definitions.get(idx as usize) {
                        self.inputs.push(inp.clone());
                    }
                }
            }
        }
        Ok(())
    }

    pub fn load(&mut self, obj: &Value, path: &Path) -> Result<()> {
        self.stage = ShaderStage::from_name(obj["stage"].as_str().unwrap_or("Unknown"))?;
        self.platform =
            ShaderPlatform::from_name(obj["platform"].as_str().unwrap_or("Unknown"))?;
        self.inputs.clear();
        if let Some(arr) = obj["inputs"].as_array() {
            for inp_val in arr {
                let mut inp = ShaderInput::new();
                inp.load(inp_val)?;
                self.inputs.push(inp);
            }
        }
        self.hash = obj["hash"].as_u64().unwrap_or(0);
        self.bgfx_shader = BgfxShader::new();
        self.bgfx_shader.load(obj, path)?;
        Ok(())
    }

    pub fn label(
        &mut self,
        material_name: &str,
        pass_name: &str,
        variant_index: usize,
        is_supported: bool,
        flags: &BTreeMap<String, String>,
    ) {
        let p_name = self.platform.name();
        if !["ESSL", "GLSL", "Metal"]
            .iter()
            .any(|prefix| p_name.starts_with(prefix))
        {
            return;
        }

        let mut comment = format!(
            "// Shader Information:\n\
             // - Name: {}\n\
             // - Pass: {}\n\
             // - Platform: {}\n\
             // - Stage: {}\n\
             // - Variant: {}\n\
             // - Variant Supported: {}\n",
            material_name,
            pass_name,
            p_name,
            self.stage.name(),
            variant_index,
            is_supported
        );

        if !flags.is_empty() {
            comment.push_str("// - Variant Flags: \n");
            let lines: Vec<String> = flags
                .iter()
                .map(|(k, v)| format!("//    - {}: {}", k, v))
                .collect();
            comment.push_str(&lines.join("\n"));
        }

        if let Ok(code) = String::from_utf8(self.bgfx_shader.shader_bytes.clone()) {
            let new_code = util::insert_header_comment(&code, &comment);
            self.bgfx_shader.shader_bytes = new_code.into_bytes();
        }
    }
}
