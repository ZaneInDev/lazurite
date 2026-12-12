#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MacroDefine {
    pub name: String,
    pub value: Option<String>,
}

impl MacroDefine {
    pub fn new(name: impl Into<String>, value: Option<String>) -> Self {
        Self {
            name: name.into(),
            value,
        }
    }

    pub fn new_int(name: impl Into<String>, value: i64) -> Self {
        Self {
            name: name.into(),
            value: Some(value.to_string()),
        }
    }

    pub fn format_bgfx(&self) -> String {
        match &self.value {
            None => self.name.clone(),
            Some(v) => format!("{}={}", self.name, v),
        }
    }

    pub fn format_dxc(&self) -> String {
        match &self.value {
            None => self.name.clone(),
            Some(v) => format!("{}={}", self.name, v),
        }
    }

    pub fn format_cpp(&self) -> String {
        match &self.value {
            None => self.name.clone(),
            Some(v) => format!("{} {}", self.name, v),
        }
    }

    pub fn from_string(s: &str) -> Self {
        let mut parts = s.splitn(2, ' ');
        let name = parts.next().unwrap_or("").to_string();
        let value = parts.next().map(|v| v.to_string());
        Self { name, value }
    }
}
