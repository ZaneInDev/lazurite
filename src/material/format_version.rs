#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatVersion {
    pub version: u64,
    pub iteration: i32,
}

impl FormatVersion {
    pub fn new(version: u64, iteration: i32) -> Self {
        Self { version, iteration }
    }

    pub fn greater_or_equal(&self, version: u64, iteration: i32) -> bool {
        self.version > version || (self.version == version && self.iteration >= iteration)
    }
}
