use anyhow::Result;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::compiler::macro_define::MacroDefine;
use crate::material::platform::ShaderPlatform;
use crate::material::Material;

#[derive(Debug, Clone)]
pub struct ProjectConfig {
    pub macros: Vec<MacroDefine>,
    pub platforms: Vec<ShaderPlatform>,
    pub merge_source: Vec<PathBuf>,
    pub include_patterns: Vec<String>,
    pub exclude_patterns: Vec<String>,
    pub include_search_paths: Vec<String>,
    pub format_version_iteration: Option<i32>,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl ProjectConfig {
    pub fn new() -> Self {
        Self {
            macros: Vec::new(),
            platforms: Vec::new(),
            merge_source: Vec::new(),
            include_patterns: vec!["*".to_string()],
            exclude_patterns: vec![".*".to_string(), "_*".to_string()],
            include_search_paths: Vec::new(),
            format_version_iteration: None,
        }
    }

    fn normalize_path(path: &Path) -> PathBuf {
        let mut components = Vec::new();
        for comp in path.components() {
            match comp {
                Component::CurDir => {}
                Component::ParentDir => {
                    if let Some(Component::Normal(_)) = components.last() {
                        components.pop();
                    } else {
                        components.push(comp);
                    }
                }
                _ => components.push(comp),
            }
        }
        components.iter().collect()
    }

    pub fn read_json_file(&mut self, path: &Path, profiles: &[String]) -> Result<()> {
        if !path.is_file() {
            return Ok(());
        }
        let content = fs::read_to_string(path)?;
        let json_data: Value = json5::from_str(&content)?;
        let project_folder = path.parent().unwrap_or_else(|| Path::new("."));

        let prop_names = [
            "macros",
            "platforms",
            "merge_source",
            "include_patterns",
            "exclude_patterns",
            "include_search_paths",
            "format_version_iteration",
        ];
        let mut updated: HashMap<&str, bool> = prop_names.iter().map(|&k| (k, false)).collect();

        if let Some(json_profiles) = json_data.get("profiles").and_then(|v| v.as_object()) {
            for profile_name in profiles {
                let Some(profile_val) = json_profiles.get(profile_name) else {
                    println!("Warning: profile \"{}\" was not found!", profile_name);
                    continue;
                };

                if let Some(fi) = profile_val
                    .get("format_version_iteration")
                    .and_then(|v| v.as_i64())
                {
                    self.format_version_iteration = Some(fi as i32);
                }

                for &prop in &prop_names {
                    if let Some(val) = profile_val.get(prop) {
                        let is_upd = *updated.get(prop).unwrap_or(&false);
                        self.apply_property(prop, val, is_upd, project_folder)?;
                        updated.insert(prop, true);
                    }
                }
            }
        }

        if let Some(base_profile) = json_data.get("base_profile") {
            for &prop in &prop_names {
                if let Some(val) = base_profile.get(prop) {
                    if !*updated.get(prop).unwrap_or(&false) {
                        self.apply_property(prop, val, false, project_folder)?;
                    }
                }
            }
        }

        let mut new_merge_source = Vec::new();
        for merge_path in &self.merge_source {
            let joined = Self::normalize_path(&project_folder.join(merge_path));
            let s = joined.to_string_lossy();
            if joined.is_file()
                && !new_merge_source.contains(&joined)
                && (s.ends_with(Material::EXTENSION) || s.ends_with(Material::JSON_EXTENSION))
            {
                new_merge_source.push(joined);
            } else if joined.is_dir() {
                for entry in fs::read_dir(&joined)? {
                    let entry = entry?;
                    let ep = entry.path();
                    let es = ep.to_string_lossy();
                    if ep.is_file()
                        && !new_merge_source.contains(&ep)
                        && (es.ends_with(Material::EXTENSION)
                            || es.ends_with(Material::JSON_EXTENSION))
                    {
                        new_merge_source.push(ep);
                    }
                }
            } else {
                println!("Warning: merge path {:?} was not found", joined);
            }
        }
        self.merge_source = new_merge_source;

        Ok(())
    }

    fn apply_property(
        &mut self,
        prop: &str,
        val: &Value,
        update: bool,
        project_folder: &Path,
    ) -> Result<()> {
        match prop {
            "macros" => {
                let items: Vec<MacroDefine> = val
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(MacroDefine::from_string))
                            .collect()
                    })
                    .unwrap_or_default();
                if update {
                    for item in items {
                        if !self.macros.contains(&item) {
                            self.macros.push(item);
                        }
                    }
                } else {
                    self.macros = items;
                }
            }
            "platforms" => {
                let mut items = Vec::new();
                if let Some(arr) = val.as_array() {
                    for x in arr {
                        if let Some(s) = x.as_str() {
                            items.push(ShaderPlatform::from_name(s)?);
                        }
                    }
                }
                if update {
                    for item in items {
                        if !self.platforms.contains(&item) {
                            self.platforms.push(item);
                        }
                    }
                } else {
                    self.platforms = items;
                }
            }
            "merge_source" => {
                let items: Vec<PathBuf> = val
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(PathBuf::from))
                            .collect()
                    })
                    .unwrap_or_default();
                if update {
                    for item in items {
                        if !self.merge_source.contains(&item) {
                            self.merge_source.push(item);
                        }
                    }
                } else {
                    self.merge_source = items;
                }
            }
            "include_patterns" => {
                let items: Vec<String> = val
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                if update {
                    for item in items {
                        if !self.include_patterns.contains(&item) {
                            self.include_patterns.push(item);
                        }
                    }
                } else {
                    self.include_patterns = items;
                }
            }
            "exclude_patterns" => {
                let items: Vec<String> = val
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                if update {
                    for item in items {
                        if !self.exclude_patterns.contains(&item) {
                            self.exclude_patterns.push(item);
                        }
                    }
                } else {
                    self.exclude_patterns = items;
                }
            }
            "include_search_paths" => {
                let items: Vec<String> = val
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| {
                                x.as_str().map(|s| {
                                    Self::normalize_path(&project_folder.join(s))
                                        .to_string_lossy()
                                        .to_string()
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if update {
                    for item in items {
                        if !self.include_search_paths.contains(&item) {
                            self.include_search_paths.push(item);
                        }
                    }
                } else {
                    self.include_search_paths = items;
                }
            }
            "format_version_iteration" => {
                self.format_version_iteration = val.as_i64().map(|v| v as i32);
            }
            _ => {}
        }
        Ok(())
    }
}
