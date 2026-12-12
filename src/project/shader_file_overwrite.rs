use serde_json::Value;
use crate::material::stage::ShaderStage;

#[derive(Debug, Clone)]
pub struct ShaderFileOverwrite {
    pub entry_point: String,
    pub fragment: String,
    pub vertex: String,
    pub compute: String,
    pub unknown: String,
    pub varying: String,
}

impl Default for ShaderFileOverwrite {
    fn default() -> Self {
        Self::new()
    }
}

impl ShaderFileOverwrite {
    pub fn new() -> Self {
        Self {
            entry_point: String::new(),
            fragment: "shaders/fragment.sc".to_string(),
            vertex: "shaders/vertex.sc".to_string(),
            compute: "shaders/compute.sc".to_string(),
            unknown: "shaders/unknown.sc".to_string(),
            varying: "shaders/varying.def.sc".to_string(),
        }
    }

    pub fn read_json(&mut self, json_data: &Value) {
        if let Some(v) = json_data.get("entry_point").and_then(|v| v.as_str()) {
            self.entry_point = v.to_string();
        }
        if let Some(v) = json_data.get("fragment").and_then(|v| v.as_str()) {
            self.fragment = v.to_string();
        }
        if let Some(v) = json_data.get("vertex").and_then(|v| v.as_str()) {
            self.vertex = v.to_string();
        }
        if let Some(v) = json_data.get("compute").and_then(|v| v.as_str()) {
            self.compute = v.to_string();
        }
        if let Some(v) = json_data.get("unknown").and_then(|v| v.as_str()) {
            self.unknown = v.to_string();
        }
        if let Some(v) = json_data.get("varying").and_then(|v| v.as_str()) {
            self.varying = v.to_string();
        }
    }

    pub fn get_stage(&self, stage: ShaderStage) -> &str {
        match stage {
            ShaderStage::Fragment => &self.fragment,
            ShaderStage::Vertex => &self.vertex,
            ShaderStage::Compute => &self.compute,
            ShaderStage::Unknown => &self.unknown,
        }
    }
}
