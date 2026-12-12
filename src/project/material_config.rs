use anyhow::Result;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use crate::compiler::macro_define::MacroDefine;
use crate::material::platform::ShaderPlatform;
use crate::project::compiler_type::CompilerType;
use crate::project::shader_file_overwrite::ShaderFileOverwrite;

#[derive(Debug, Clone)]
pub struct MaterialConfig {
    pub compiler_type: CompilerType,
    pub compiler_options: Vec<String>,
    pub macro_overwrite_pass: BTreeMap<String, Vec<MacroDefine>>,
    pub macro_overwrite_flags: BTreeMap<String, BTreeMap<String, Vec<MacroDefine>>>,
    pub file_overwrite_default: ShaderFileOverwrite,
    pub file_overwrite_pass: BTreeMap<String, ShaderFileOverwrite>,
    pub supported_platforms: HashSet<ShaderPlatform>,
}

impl Default for MaterialConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl MaterialConfig {
    pub fn new() -> Self {
        Self {
            compiler_type: CompilerType::Shaderc,
            compiler_options: Vec::new(),
            macro_overwrite_pass: BTreeMap::new(),
            macro_overwrite_flags: BTreeMap::new(),
            file_overwrite_default: ShaderFileOverwrite::new(),
            file_overwrite_pass: BTreeMap::new(),
            supported_platforms: ShaderPlatform::all().into_iter().collect(),
        }
    }

    pub fn read_from_json_file(&mut self, file_path: &Path) -> Result<()> {
        if !file_path.is_file() {
            return Ok(());
        }
        let content = fs::read_to_string(file_path)?;
        let mat_json: Value = json5::from_str(&content)?;
        self.read_json(&mat_json)
    }

    pub fn read_json(&mut self, json_data: &Value) -> Result<()> {
        if let Some(compiler_cfg) = json_data.get("compiler") {
            if let Some(t) = compiler_cfg.get("type").and_then(|v| v.as_str()) {
                if let Some(ct) = CompilerType::from_name(t) {
                    self.compiler_type = ct;
                }
            }
            if let Some(opts) = compiler_cfg.get("options").and_then(|v| v.as_array()) {
                self.compiler_options = opts
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect();
            }
        }

        if let Some(macro_overwrite) = json_data.get("macro_overwrite") {
            if let Some(flags_obj) = macro_overwrite.get("flags").and_then(|v| v.as_object()) {
                self.macro_overwrite_flags.clear();
                for (flag_name, values_val) in flags_obj {
                    if let Some(values_obj) = values_val.as_object() {
                        let mut val_map = BTreeMap::new();
                        for (val_key, macros_val) in values_obj {
                            let defines = Self::parse_macro_list(macros_val);
                            val_map.insert(val_key.clone(), defines);
                        }
                        self.macro_overwrite_flags
                            .insert(flag_name.clone(), val_map);
                    }
                }
            }

            if let Some(passes_obj) = macro_overwrite.get("passes").and_then(|v| v.as_object()) {
                self.macro_overwrite_pass.clear();
                for (pass_key, macros_val) in passes_obj {
                    let defines = Self::parse_macro_list(macros_val);
                    self.macro_overwrite_pass.insert(pass_key.clone(), defines);
                }
            }
        }

        if let Some(file_overwrite) = json_data.get("file_overwrite") {
            if let Some(def_val) = file_overwrite.get("default") {
                self.file_overwrite_default.read_json(def_val);
            }
            if let Some(passes_obj) = file_overwrite.get("passes").and_then(|v| v.as_object()) {
                self.file_overwrite_pass.clear();
                for (pass_key, pass_val) in passes_obj {
                    let mut fo = self.file_overwrite_default.clone();
                    fo.read_json(pass_val);
                    self.file_overwrite_pass.insert(pass_key.clone(), fo);
                }
            }
        }

        if let Some(plats_arr) = json_data
            .get("supported_platforms")
            .and_then(|v| v.as_array())
        {
            self.supported_platforms.clear();
            for p_val in plats_arr {
                if let Some(p_str) = p_val.as_str() {
                    self.supported_platforms
                        .insert(ShaderPlatform::from_name(p_str)?);
                }
            }
        }

        Ok(())
    }

    fn parse_macro_list(val: &Value) -> Vec<MacroDefine> {
        if let Some(s) = val.as_str() {
            vec![MacroDefine::from_string(s)]
        } else if let Some(arr) = val.as_array() {
            arr.iter()
                .filter_map(|v| v.as_str().map(MacroDefine::from_string))
                .collect()
        } else {
            Vec::new()
        }
    }
}
