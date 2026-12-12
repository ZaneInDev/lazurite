use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Aes256Gcm, Nonce};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::decompiler::macro_decompiler::{restore_code, InputVariant};
use crate::decompiler::varying_decompiler::{generate_varying_line, restore_varying};
use crate::material::buffer::Buffer;
use crate::material::encryption::EncryptionType;
use crate::material::format_version::FormatVersion;
use crate::material::platform::ShaderPlatform;
use crate::material::shader_pass::shader_input::ShaderInput;
use crate::material::shader_pass::Pass;
use crate::material::stage::ShaderStage;
use crate::material::uniform::Uniform;
use crate::util;

#[derive(Debug, Clone)]
pub struct Material {
    pub version: u64,
    pub format_version_iteration: i32,
    pub name: String,
    pub encryption: EncryptionType,
    pub parent: String,
    pub buffers: Vec<Buffer>,
    pub uniforms: Vec<Uniform>,
    pub uniform_overrides: BTreeMap<String, String>,
    pub passes: Vec<Pass>,
    pub encryption_key: Vec<u8>,
    pub encryption_nonce: Vec<u8>,
}

impl Default for Material {
    fn default() -> Self {
        Self::new()
    }
}

impl Material {
    pub const MAGIC: u64 = 168942106;
    pub const COMPILED_MATERIAL_DEFINITION: &'static str =
        "RenderDragon.CompiledMaterialDefinition";
    pub const INITIAL_VERSION: u64 = 22;
    pub const LATEST_VERSION: u64 = 28;
    pub const JSON_FORMAT_VERSION: u64 = 4;
    pub const EXTENSION: &'static str = ".material.bin";
    pub const JSON_EXTENSION: &'static str = ".material.json";

    pub fn new() -> Self {
        Self {
            version: Self::LATEST_VERSION,
            format_version_iteration: -1,
            name: String::new(),
            encryption: EncryptionType::None,
            parent: String::new(),
            buffers: Vec::new(),
            uniforms: Vec::new(),
            uniform_overrides: BTreeMap::new(),
            passes: Vec::new(),
            encryption_key: Vec::new(),
            encryption_nonce: Vec::new(),
        }
    }

    pub fn max_iteration_for_version(version: u64) -> Result<i32> {
        match version {
            22 => Ok(3),
            23 => Ok(0),
            25 => Ok(1),
            26 => Ok(2),
            28 => Ok(0),
            _ => Err(anyhow!("Unsupported material version: {}", version)),
        }
    }

    pub fn get_format_iteration_normalized(&self) -> i32 {
        let mut iteration = self.format_version_iteration;
        if iteration < 0 {
            let max_it = Self::max_iteration_for_version(self.version).unwrap_or(0);
            iteration = (iteration + max_it + 1).max(0);
        }
        iteration
    }

    pub fn get_format_version(&self) -> FormatVersion {
        FormatVersion::new(self.version, self.get_format_iteration_normalized())
    }

    pub fn read<R: Read + Seek>(&mut self, r: &mut R, format_iteration: Option<i32>) -> Result<()> {
        self.validate_magic(r)?;
        self.validate_definition(r)?;
        self.version = util::read_u64(r)?;
        self.validate_version()?;

        let max_iteration = Self::max_iteration_for_version(self.version)?;
        let iterations_to_check: Vec<i32> = match format_iteration {
            None => (0..=max_iteration).rev().collect(),
            Some(fi) => {
                let mut it = fi;
                if fi < 0 {
                    it += max_iteration + 1;
                }
                it = it.clamp(0, max_iteration);
                vec![it]
            }
        };

        let offset = r.stream_position()?;
        let mut first_err = None;

        for iteration in iterations_to_check {
            self.format_version_iteration = iteration;
            match self.decrypt_and_read(r) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                    r.seek(SeekFrom::Start(offset))?;
                }
            }
        }

        Err(first_err.unwrap_or_else(|| anyhow!("Failed to read material")))
    }

    fn validate_magic<R: Read>(&self, r: &mut R) -> Result<()> {
        if Self::MAGIC != util::read_u64(r)? {
            return Err(anyhow!("Failed to match file magic"));
        }
        Ok(())
    }

    fn validate_definition<R: Read>(&self, r: &mut R) -> Result<()> {
        if util::read_string(r)? != Self::COMPILED_MATERIAL_DEFINITION {
            return Err(anyhow!("Failed to recognize file as material"));
        }
        Ok(())
    }

    fn validate_version(&self) -> Result<()> {
        if !(Self::INITIAL_VERSION..=Self::LATEST_VERSION).contains(&self.version) {
            return Err(anyhow!(
                "Unsupported material version: {}, only versions between {} and {} are supported",
                self.version,
                Self::INITIAL_VERSION,
                Self::LATEST_VERSION
            ));
        }
        Ok(())
    }

    fn decrypt_aes_gcm(key: &[u8], nonce_bytes: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
        let nonce = Nonce::from_slice(&nonce_bytes[..12]);
        if key.len() == 32 {
            let cipher = Aes256Gcm::new_from_slice(key)
                .map_err(|e| anyhow!("AES-256 init error: {:?}", e))?;
            cipher
                .decrypt(nonce, ciphertext)
                .map_err(|e| anyhow!("AES-256 decrypt error: {:?}", e))
        } else if key.len() == 16 {
            let cipher = Aes128Gcm::new_from_slice(key)
                .map_err(|e| anyhow!("AES-128 init error: {:?}", e))?;
            cipher
                .decrypt(nonce, ciphertext)
                .map_err(|e| anyhow!("AES-128 decrypt error: {:?}", e))
        } else {
            Err(anyhow!("Unsupported AES key length: {}", key.len()))
        }
    }

    fn encrypt_aes_gcm(key: &[u8], nonce_bytes: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        let nonce = Nonce::from_slice(&nonce_bytes[..12]);
        if key.len() == 32 {
            let cipher = Aes256Gcm::new_from_slice(key)
                .map_err(|e| anyhow!("AES-256 init error: {:?}", e))?;
            cipher
                .encrypt(nonce, plaintext)
                .map_err(|e| anyhow!("AES-256 encrypt error: {:?}", e))
        } else if key.len() == 16 {
            let cipher = Aes128Gcm::new_from_slice(key)
                .map_err(|e| anyhow!("AES-128 init error: {:?}", e))?;
            cipher
                .encrypt(nonce, plaintext)
                .map_err(|e| anyhow!("AES-128 encrypt error: {:?}", e))
        } else {
            Err(anyhow!("Unsupported AES key length: {}", key.len()))
        }
    }

    fn decrypt_and_read<R: Read>(&mut self, r: &mut R) -> Result<()> {
        self.encryption = EncryptionType::read(r)?;

        match self.encryption {
            EncryptionType::SimplePassphrase => {
                self.encryption_key = util::read_array(r)?;
                self.encryption_nonce = util::read_array(r)?;
                let encrypted = util::read_array(r)?;
                let decrypted = Self::decrypt_aes_gcm(
                    &self.encryption_key,
                    &self.encryption_nonce,
                    &encrypted,
                )?;
                let mut cursor = Cursor::new(decrypted);
                self.read_remaining(&mut cursor)
            }
            EncryptionType::KeyPair => Err(anyhow!("KeyPair encryption is unsupported")),
            EncryptionType::None => self.read_remaining(r),
        }
    }

    fn read_remaining<R: Read>(&mut self, r: &mut R) -> Result<()> {
        let format = self.get_format_version();

        self.name = util::read_string(r)?;
        self.parent = if util::read_bool(r)? {
            util::read_string(r)?
        } else {
            String::new()
        };

        let buffer_count = util::read_u8(r)? as usize;
        self.buffers = Vec::with_capacity(buffer_count);
        for _ in 0..buffer_count {
            let mut b = Buffer::new();
            b.read(r, format)?;
            self.buffers.push(b);
        }

        let uniform_count = util::read_u16(r)? as usize;
        self.uniforms = Vec::with_capacity(uniform_count);
        for _ in 0..uniform_count {
            let mut u = Uniform::new();
            u.read(r, format)?;
            self.uniforms.push(u);
        }

        self.uniform_overrides.clear();
        if format.greater_or_equal(22, 3) {
            let count = util::read_u16(r)? as usize;
            for _ in 0..count {
                let u_name = util::read_string(r)?;
                let o_id = util::read_string(r)?;
                self.uniform_overrides.insert(u_name, o_id);
            }
        }

        let pass_count = util::read_u16(r)? as usize;
        self.passes = Vec::with_capacity(pass_count);
        for _ in 0..pass_count {
            let mut p = Pass::new();
            p.read(r, format)?;
            self.passes.push(p);
        }

        if format.greater_or_equal(28, 0) {
            self.read_and_resolve_bgfx_shaders(r)?;
        }

        self.validate_magic(r)?;
        Ok(())
    }

    fn read_and_resolve_bgfx_shaders<R: Read>(&mut self, r: &mut R) -> Result<()> {
        let count = util::read_u32(r)? as usize;
        let mut bgfx_shaders = Vec::with_capacity(count);
        for _ in 0..count {
            bgfx_shaders.push(util::read_array(r)?);
        }

        for pass in &mut self.passes {
            for variant in &mut pass.variants {
                for shader in &mut variant.shaders {
                    if let Some(idx) = shader.bgfx_shader_index {
                        let bytes = &bgfx_shaders[idx as usize];
                        let mut cursor = Cursor::new(bytes);
                        shader
                            .bgfx_shader
                            .read(&mut cursor, shader.platform, shader.stage)?;
                    }
                }
            }
        }

        Ok(())
    }

    pub fn write<W: Write>(&mut self, w: &mut W) -> Result<()> {
        util::write_u64(w, Self::MAGIC)?;
        util::write_string(w, Self::COMPILED_MATERIAL_DEFINITION)?;
        util::write_u64(w, self.version)?;

        self.encryption.write(w)?;
        match self.encryption {
            EncryptionType::SimplePassphrase => {
                util::write_array(w, &self.encryption_key)?;
                util::write_array(w, &self.encryption_nonce)?;

                let mut buf = Vec::new();
                self.write_remaining(&mut buf)?;
                let encrypted =
                    Self::encrypt_aes_gcm(&self.encryption_key, &self.encryption_nonce, &buf)?;
                util::write_array(w, &encrypted)?;
                Ok(())
            }
            EncryptionType::KeyPair => Err(anyhow!("KeyPair encryption is unsupported")),
            EncryptionType::None => self.write_remaining(w),
        }
    }

    fn write_remaining<W: Write>(&mut self, w: &mut W) -> Result<()> {
        let format = self.get_format_version();

        util::write_string(w, &self.name)?;
        util::write_bool(w, !self.parent.is_empty())?;
        if !self.parent.is_empty() {
            util::write_string(w, &self.parent)?;
        }

        util::write_u8(w, self.buffers.len() as u8)?;
        for b in &self.buffers {
            b.write(w, format)?;
        }

        util::write_u16(w, self.uniforms.len() as u16)?;
        for u in &self.uniforms {
            u.write(w, format)?;
        }

        if format.greater_or_equal(22, 3) {
            util::write_u16(w, self.uniform_overrides.len() as u16)?;
            for (k, v) in &self.uniform_overrides {
                util::write_string(w, k)?;
                util::write_string(w, v)?;
            }
        }

        let deduped = if format.greater_or_equal(28, 0) {
            Some(self.deduplicate_bgfx_shaders()?)
        } else {
            None
        };

        util::write_u16(w, self.passes.len() as u16)?;
        for p in &self.passes {
            p.write(w, format)?;
        }

        if let Some(bgfx_shaders) = deduped {
            util::write_u32(w, bgfx_shaders.len() as u32)?;
            for shader in bgfx_shaders {
                util::write_array(w, &shader)?;
            }
        }

        util::write_u64(w, Self::MAGIC)?;
        Ok(())
    }

    fn deduplicate_bgfx_shaders(&mut self) -> Result<Vec<Vec<u8>>> {
        let mut bgfx_shaders: Vec<Vec<u8>> = Vec::new();
        for pass in &mut self.passes {
            for variant in &mut pass.variants {
                for shader in &mut variant.shaders {
                    let mut buf = Vec::new();
                    shader
                        .bgfx_shader
                        .write(&mut buf, shader.platform, shader.stage)?;

                    let index = if let Some(pos) = bgfx_shaders.iter().position(|x| x == &buf) {
                        pos
                    } else {
                        let idx = bgfx_shaders.len();
                        bgfx_shaders.push(buf);
                        idx
                    };
                    shader.bgfx_shader_index = Some(index as u32);
                }
            }
        }
        Ok(bgfx_shaders)
    }

    pub fn serialize_properties(&self) -> Value {
        json!({
            "version": self.version,
            "format_version_iteration": self.get_format_iteration_normalized(),
            "name": self.name,
            "parent": self.parent,
            "buffers": self.buffers.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
            "uniforms": self.uniforms.iter().map(|u| u.name.clone()).collect::<Vec<_>>(),
            "uniform_overrides": self.uniform_overrides,
            "passes": self.passes.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        })
    }

    pub fn store(&self, name: &str, path: &Path, skip_shaders: bool) -> Result<()> {
        let material_dir = path.join(name);
        fs::create_dir_all(&material_dir)?;
        let format = self.get_format_version();

        let json_path = material_dir.join("material.json");
        fs::write(
            json_path,
            serde_json::to_string_pretty(&self.serialize_properties())?,
        )?;

        if !self.buffers.is_empty() {
            let sub = material_dir.join("buffers");
            fs::create_dir(&sub)?;
            for b in &self.buffers {
                b.store(format, &sub)?;
            }
        }

        if !self.uniforms.is_empty() {
            let sub = material_dir.join("uniforms");
            fs::create_dir(&sub)?;
            for u in &self.uniforms {
                u.store(format, &sub)?;
            }
        }

        if !self.passes.is_empty() {
            let sub = material_dir.join("passes");
            fs::create_dir(&sub)?;
            for p in &self.passes {
                p.store(format, &sub, skip_shaders)?;
            }
        }

        Ok(())
    }

    pub fn serialize_minimal(&self) -> Value {
        let raw_flag_defs = self.get_flag_definitions();
        let mut flag_defs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (k, v) in raw_flag_defs {
            let mut list: Vec<String> = v.into_iter().collect();
            list.sort();
            flag_defs.insert(k, list);
        }

        let mut input_defs: Vec<ShaderInput> = Vec::new();
        for pass in &self.passes {
            for variant in &pass.variants {
                for shader in &variant.shaders {
                    for inp in &shader.inputs {
                        if !input_defs.contains(inp) {
                            input_defs.push(inp.clone());
                        }
                    }
                }
            }
        }

        input_defs.sort_by_key(|x| {
            format!(
                "{}_{}_{}",
                x.name, x.semantic.index, x.semantic.sub_index
            )
        });

        let format = self.get_format_version();

        json!([
            Self::JSON_FORMAT_VERSION,
            self.version,
            self.get_format_iteration_normalized(),
            self.name,
            self.parent,
            flag_defs,
            input_defs.iter().map(|i| i.serialize_minimal()).collect::<Vec<_>>(),
            self.buffers.iter().map(|b| b.serialize_minimal()).collect::<Vec<_>>(),
            self.uniforms.iter().map(|u| u.serialize_minimal()).collect::<Vec<_>>(),
            self.uniform_overrides,
            self.passes
                .iter()
                .map(|p| p.serialize_minimal(&flag_defs, &input_defs, format))
                .collect::<Vec<_>>(),
        ])
    }

    pub fn load_minimal(&mut self, obj: &Value) -> Result<()> {
        let arr = obj
            .as_array()
            .ok_or_else(|| anyhow!("Expected array for minimal material JSON"))?;
        let fmt_ver = arr[0].as_u64().unwrap_or(0);
        if fmt_ver != Self::JSON_FORMAT_VERSION {
            return Err(anyhow!(
                "Unsupported material.json format version: {}! Re-generate material.json files using current Lazurite version",
                fmt_ver
            ));
        }

        self.version = arr[1].as_u64().unwrap_or(Self::LATEST_VERSION);
        self.format_version_iteration = arr[2].as_i64().unwrap_or(-1) as i32;
        self.name = arr[3].as_str().unwrap_or_default().to_string();
        self.parent = arr[4].as_str().unwrap_or_default().to_string();

        let mut flag_defs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        if let Some(fd_obj) = arr[5].as_object() {
            for (k, v) in fd_obj {
                let vals = v
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                flag_defs.insert(k.clone(), vals);
            }
        }

        let mut input_defs = Vec::new();
        if let Some(inp_arr) = arr[6].as_array() {
            for inp_val in inp_arr {
                let mut inp = ShaderInput::new();
                inp.load_minimal(inp_val)?;
                input_defs.push(inp);
            }
        }

        let format = self.get_format_version();

        self.buffers.clear();
        if let Some(b_arr) = arr[7].as_array() {
            for b_val in b_arr {
                let mut b = Buffer::new();
                b.load_minimal(b_val)?;
                self.buffers.push(b);
            }
        }

        self.uniforms.clear();
        if let Some(u_arr) = arr[8].as_array() {
            for u_val in u_arr {
                let mut u = Uniform::new();
                u.load_minimal(u_val)?;
                self.uniforms.push(u);
            }
        }

        self.uniform_overrides.clear();
        if let Some(uo_obj) = arr[9].as_object() {
            for (k, v) in uo_obj {
                if let Some(s) = v.as_str() {
                    self.uniform_overrides.insert(k.clone(), s.to_string());
                }
            }
        }

        self.passes.clear();
        if let Some(p_arr) = arr[10].as_array() {
            for p_val in p_arr {
                let mut p = Pass::new();
                p.load_minimal(p_val, &flag_defs, &input_defs, format)?;
                self.passes.push(p);
            }
        }

        Ok(())
    }

    pub fn store_minimal(&self, name: &str, path: &Path) -> Result<()> {
        let json_path = path.join(format!("{}{}", name, Self::JSON_EXTENSION));
        let compact = serde_json::to_string(&self.serialize_minimal())?;
        fs::write(json_path, compact)?;
        Ok(())
    }

    pub fn load_minimal_json(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(anyhow!(
                "Failed to load material json at {:?}, it's not a file",
                path
            ));
        }
        let content = fs::read_to_string(path)?;
        let val: Value = json5::from_str(&content)?;
        let mut mat = Self::new();
        mat.load_minimal(&val)?;
        Ok(mat)
    }

    pub fn load_bin_file(path: &Path, format_iteration: Option<i32>) -> Result<Self> {
        if !path.is_file() {
            return Err(anyhow!(
                "Failed to load material at {:?}, it's not a file",
                path
            ));
        }
        let file = File::open(path)?;
        let mut reader = BufReader::new(file);
        let mut mat = Self::new();
        mat.read(&mut reader, format_iteration)?;
        Ok(mat)
    }

    pub fn load_unpacked_material(&mut self, material_path: &Path) -> Result<()> {
        let material_json_path = material_path.join("material.json");
        let material_json: Value = if material_json_path.is_file() {
            let content = fs::read_to_string(&material_json_path)?;
            json5::from_str(&content)?
        } else {
            json!({})
        };

        if let Some(v) = material_json.get("version").and_then(|v| v.as_u64()) {
            self.version = v;
        }
        self.validate_version()?;

        if let Some(fi) = material_json
            .get("format_version_iteration")
            .and_then(|v| v.as_i64())
        {
            self.format_version_iteration = fi as i32;
        }
        if let Some(n) = material_json.get("name").and_then(|v| v.as_str()) {
            self.name = n.to_string();
        }
        if let Some(p) = material_json.get("parent").and_then(|v| v.as_str()) {
            self.parent = p.to_string();
        }

        // Buffers
        let buf_defs = Self::read_item_definitions(&material_path.join("buffers"))?;
        let mut new_buffers = Vec::new();
        let buf_names: Vec<String> = if let Some(arr) = material_json.get("buffers").and_then(|v| v.as_array()) {
            arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
        } else {
            self.buffers.iter().map(|b| b.name.clone()).collect()
        };
        for name in &buf_names {
            let mut item = self
                .buffers
                .iter()
                .find(|b| &b.name == name)
                .cloned()
                .unwrap_or_default();
            item.name = name.clone();
            if let Some(def) = buf_defs.get(name) {
                item.load(def)?;
            }
            new_buffers.push(item);
        }
        if material_json.get("buffers").is_none() {
            for (name, def) in &buf_defs {
                if !buf_names.contains(name) {
                    let mut item = Buffer::new();
                    item.name = name.clone();
                    item.load(def)?;
                    new_buffers.push(item);
                }
            }
        }
        self.buffers = new_buffers;

        // Uniforms
        let uni_defs = Self::read_item_definitions(&material_path.join("uniforms"))?;
        let mut new_uniforms = Vec::new();
        let uni_names: Vec<String> = if let Some(arr) = material_json.get("uniforms").and_then(|v| v.as_array()) {
            arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
        } else {
            self.uniforms.iter().map(|u| u.name.clone()).collect()
        };
        for name in &uni_names {
            let mut item = self
                .uniforms
                .iter()
                .find(|u| &u.name == name)
                .cloned()
                .unwrap_or_default();
            item.name = name.clone();
            if let Some(def) = uni_defs.get(name) {
                item.load(def)?;
            }
            new_uniforms.push(item);
        }
        if material_json.get("uniforms").is_none() {
            for (name, def) in &uni_defs {
                if !uni_names.contains(name) {
                    let mut item = Uniform::new();
                    item.name = name.clone();
                    item.load(def)?;
                    new_uniforms.push(item);
                }
            }
        }
        self.uniforms = new_uniforms;

        if let Some(uo_obj) = material_json
            .get("uniform_overrides")
            .and_then(|v| v.as_object())
        {
            self.uniform_overrides.clear();
            for (k, v) in uo_obj {
                if let Some(s) = v.as_str() {
                    self.uniform_overrides.insert(k.clone(), s.to_string());
                }
            }
        }

        // Passes
        let passes_folder = material_path.join("passes");
        let pass_defs = Self::read_item_definitions(&passes_folder)?;
        let mut new_passes = Vec::new();
        let pass_names: Vec<String> = if let Some(arr) = material_json.get("passes").and_then(|v| v.as_array()) {
            arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect()
        } else {
            self.passes.iter().map(|p| p.name.clone()).collect()
        };
        for name in &pass_names {
            let mut item = self
                .passes
                .iter()
                .find(|p| &p.name == name)
                .cloned()
                .unwrap_or_default();
            item.name = name.clone();
            if let Some(def) = pass_defs.get(name) {
                item.load(def, &passes_folder)?;
            }
            new_passes.push(item);
        }
        if material_json.get("passes").is_none() {
            for (name, def) in &pass_defs {
                if !pass_names.contains(name) {
                    let mut item = Pass::new();
                    item.name = name.clone();
                    item.load(def, &passes_folder)?;
                    new_passes.push(item);
                }
            }
        }
        self.passes = new_passes;

        Ok(())
    }

    fn read_item_definitions(folder_path: &Path) -> Result<BTreeMap<String, Value>> {
        let mut defs = BTreeMap::new();
        if !folder_path.is_dir() {
            return Ok(defs);
        }
        for entry in fs::read_dir(folder_path)? {
            let entry = entry?;
            let file_path = entry.path();
            if !file_path.is_file() {
                continue;
            }
            let file_name = file_path.file_name().unwrap_or_default().to_string_lossy();
            if !file_name.ends_with(".json") {
                continue;
            }
            let content = fs::read_to_string(&file_path)?;
            let val: Value = json5::from_str(&content)?;
            let key = if let Some(n) = val.get("name").and_then(|v| v.as_str()) {
                n.to_string()
            } else {
                file_name.strip_suffix(".json").unwrap_or(&file_name).to_string()
            };
            defs.insert(key, val);
        }
        Ok(defs)
    }

    pub fn label(&mut self) {
        for pass in &mut self.passes {
            pass.label(&self.name);
        }
    }

    pub fn restore_varying_def(&self, search_timeout: f64) -> String {
        let mut permutations: Vec<InputVariant> = Vec::new();
        for p in &self.passes {
            let mut per_pass_inputs: BTreeMap<ShaderPlatform, BTreeMap<ShaderStage, Vec<ShaderInput>>> =
                BTreeMap::new();
            for v in &p.variants {
                for s in &v.shaders {
                    let stage_map = per_pass_inputs.entry(s.platform).or_default();
                    let input_list = stage_map.entry(s.stage).or_default();
                    for i in &s.inputs {
                        if !input_list.contains(i) {
                            input_list.push(i.clone());
                        }
                    }
                }
            }

            for (platform, mut stage_dict) in per_pass_inputs {
                let mut vertex_attributes = Vec::new();
                let mut fragment_varyings = Vec::new();
                let mut instance_data = Vec::new();

                for (stage, inputs) in &mut stage_dict {
                    inputs.sort_by(|a, b| a.name.cmp(&b.name));
                    for i in inputs.iter() {
                        let (is_instance, mut line) = generate_varying_line(i, *stage);
                        if inputs.iter().filter(|x| x.name == i.name).count() != 1 {
                            line.push_str(" // ?");
                        }
                        if is_instance {
                            instance_data.push(line);
                        } else if *stage == ShaderStage::Vertex {
                            vertex_attributes.push(line);
                        } else {
                            fragment_varyings.push(line);
                        }
                    }
                }

                let mut blocks = Vec::new();
                if !vertex_attributes.is_empty() {
                    blocks.push(vertex_attributes.join("\n"));
                }
                if !instance_data.is_empty() {
                    blocks.push(instance_data.join("\n"));
                }
                if !fragment_varyings.is_empty() {
                    blocks.push(fragment_varyings.join("\n"));
                }
                if blocks.is_empty() {
                    continue;
                }

                let text = blocks.join("\n\n");
                let mut flags = BTreeMap::new();
                flags.insert("pass".to_string(), p.name.clone());
                flags.insert("f_platform".to_string(), platform.name().to_string());
                permutations.push(InputVariant { flags, code: text });
            }
        }

        if permutations.is_empty() {
            return String::new();
        }

        restore_varying(&permutations, search_timeout)
    }

    pub fn restore_shaders(
        &self,
        platforms: &HashSet<ShaderPlatform>,
        stages: &HashSet<ShaderStage>,
        split_passes: bool,
        merge_stages: bool,
        process_shaders: bool,
        search_timeout: f64,
    ) -> Vec<(ShaderPlatform, ShaderStage, String, String)> {
        if self.passes.is_empty() {
            return Vec::new();
        }

        let mut flag_definition: BTreeMap<String, HashSet<String>> = BTreeMap::new();
        let mut passes: Vec<String> = Vec::new();
        let mut restored_shaders = Vec::new();

        for p in &self.passes {
            passes.push(p.name.clone());
            for (key, values) in &p.flag_domain {
                if let Some(first) = values.first() {
                    flag_definition
                        .entry(key.clone())
                        .or_default()
                        .insert(first.clone());
                }
            }
            for v in &p.variants {
                for (key, value) in &v.flags {
                    flag_definition
                        .entry(key.clone())
                        .or_default()
                        .insert(value.clone());
                }
            }
        }
        passes.sort();

        for &platform in platforms {
            let mut shader_definitions: BTreeMap<String, BTreeMap<ShaderStage, Vec<InputVariant>>> =
                BTreeMap::new();

            for shader_pass in &self.passes {
                for variant in &shader_pass.variants {
                    for shader in &variant.shaders {
                        if shader.platform != platform || !stages.contains(&shader.stage) {
                            continue;
                        }

                        let stage_map = shader_definitions
                            .entry(shader_pass.name.clone())
                            .or_default();
                        let code_list = stage_map.entry(shader.stage).or_default();

                        let mut flags = BTreeMap::new();
                        if !split_passes {
                            flags.insert("pass".to_string(), shader_pass.name.clone());
                        }
                        if merge_stages {
                            let st = if shader.stage == ShaderStage::Unknown {
                                ShaderStage::Fragment
                            } else {
                                shader.stage
                            };
                            flags.insert(
                                "BGFX_SHADER_TYPE_".to_string(),
                                st.name().to_uppercase(),
                            );
                        }
                        for (k, v) in &variant.flags {
                            flags.insert(format!("f_{}", k), v.clone());
                        }

                        let code = String::from_utf8_lossy(&shader.bgfx_shader.shader_bytes)
                            .to_string();
                        code_list.push(InputVariant { flags, code });
                    }
                }
            }

            if shader_definitions.is_empty() {
                continue;
            }

            if merge_stages {
                for stage_dict in shader_definitions.values_mut() {
                    let mut merged_list = Vec::new();
                    for code_list in stage_dict.values() {
                        merged_list.extend(code_list.clone());
                    }
                    stage_dict.clear();
                    stage_dict.insert(ShaderStage::Fragment, merged_list);
                }
            }

            if !split_passes {
                let mut merged_dict: BTreeMap<ShaderStage, Vec<InputVariant>> = BTreeMap::new();
                for stage_dict in shader_definitions.values() {
                    for (stage, code_list) in stage_dict {
                        merged_dict
                            .entry(*stage)
                            .or_default()
                            .extend(code_list.clone());
                    }
                }
                let first_pass_name = self.passes[0].name.clone();
                shader_definitions.clear();
                shader_definitions.insert(first_pass_name, merged_dict);
            }

            for (shader_pass, stage_dict) in shader_definitions {
                for (stage, code_list) in stage_dict {
                    let (macros, mut code) =
                        restore_code(&code_list, true, process_shaders, search_timeout);

                    for stage_name in ["FRAGMENT", "VERTEX", "COMPUTE"] {
                        let macro_name = format!("BGFX_SHADER_TYPE_{}", stage_name);
                        code = code
                            .replace(&format!("#ifdef {}", macro_name), &format!("#if {}", macro_name))
                            .replace(&format!("#ifndef {}", macro_name), &format!("#if !{}", macro_name))
                            .replace(&format!("defined({})", macro_name), &macro_name);
                    }

                    let mut comment_data: BTreeMap<String, Vec<String>> = BTreeMap::new();
                    comment_data.insert("Available Macros".to_string(), Vec::new());

                    if !passes.is_empty() {
                        let mut pass_list = Vec::new();
                        for pass_name in &passes {
                            let mut m = util::generate_pass_name_macro(pass_name);
                            if !macros.contains(&m) {
                                m.push_str(" (not used)");
                            }
                            pass_list.push(m);
                        }
                        comment_data.insert("Passes".to_string(), pass_list);
                    }

                    for (flag_name, values) in &flag_definition {
                        let mut sorted_vals: Vec<&String> = values.iter().collect();
                        sorted_vals.sort();
                        let mut flag_list = Vec::new();
                        for flag_value in sorted_vals {
                            let mut f =
                                util::generate_flag_name_macro(flag_name, flag_value, false);
                            if !macros.contains(&f) {
                                f.push_str(" (not used)");
                            }
                            flag_list.push(f);
                        }
                        comment_data.insert(flag_name.clone(), flag_list);
                    }

                    comment_data.insert("Available Resources".to_string(), Vec::new());

                    if !self.buffers.is_empty() {
                        let mut buffers = self.buffers.clone();
                        buffers.sort_by(|a, b| a.name.cmp(&b.name));
                        comment_data.insert(
                            "Buffers".to_string(),
                            buffers.iter().map(|b| b.format_to_glsl()).collect(),
                        );
                    }

                    if !self.uniforms.is_empty() {
                        let mut uniforms = self.uniforms.clone();
                        uniforms.sort_by(|a, b| a.name.cmp(&b.name));
                        comment_data.insert(
                            "Uniforms".to_string(),
                            uniforms.iter().map(|u| u.format_to_glsl()).collect(),
                        );
                    }

                    let comment = util::generate_shader_header_comment(&comment_data);
                    code = util::insert_header_comment(&code, &comment);

                    restored_shaders.push((platform, stage, shader_pass.clone(), code));
                }
            }
        }

        restored_shaders
    }

    pub fn sort_variants(&mut self) {
        for pass in &mut self.passes {
            pass.sort_variants();
        }
    }

    pub fn get_platforms(&self) -> HashSet<ShaderPlatform> {
        let mut platforms = HashSet::new();
        for pass in &self.passes {
            platforms.extend(pass.get_platforms());
        }
        platforms
    }

    pub fn get_stages(&self) -> HashSet<ShaderStage> {
        let mut stages = HashSet::new();
        for pass in &self.passes {
            stages.extend(pass.get_stages());
        }
        stages
    }

    pub fn merge_variants(&mut self, other: &Material) {
        for other_pass in &other.passes {
            if let Some(this_pass) = self.passes.iter_mut().find(|p| p.name == other_pass.name) {
                this_pass.merge_variants(other_pass);
            } else {
                self.passes.push(other_pass.clone());
            }
        }
    }

    pub fn get_flag_definitions(&self) -> BTreeMap<String, HashSet<String>> {
        let mut definitions: BTreeMap<String, HashSet<String>> = BTreeMap::new();
        for pass in &self.passes {
            for (key, vals) in pass.get_flag_definitions() {
                definitions.entry(key).or_default().extend(vals);
            }
        }
        definitions
    }

    pub fn add_platforms(&mut self, platforms: &HashSet<ShaderPlatform>) {
        for pass in &mut self.passes {
            pass.add_platforms(platforms);
        }
    }

    pub fn remove_platforms(&mut self, platforms: &HashSet<ShaderPlatform>) {
        for pass in &mut self.passes {
            pass.remove_platforms(platforms);
        }
    }
}
