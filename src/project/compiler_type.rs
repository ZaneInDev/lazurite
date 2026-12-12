#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilerType {
    Shaderc,
    Dxc,
}

impl CompilerType {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "shaderc" => Some(CompilerType::Shaderc),
            "dxc" => Some(CompilerType::Dxc),
            _ => None,
        }
    }
}
