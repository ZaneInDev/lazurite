use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::compiler::macro_define::MacroDefine;
use crate::material::encryption::EncryptionType;
use crate::material::platform::ShaderPlatform;
use crate::material::stage::ShaderStage;
use crate::material::Material;
use crate::project::project;

#[derive(Parser)]
#[command(
    name = "lazurite",
    about = "Unofficial shader development tool for Minecraft: Bedrock Edition with RenderDragon graphics engine",
    after_help = "For more information, see documentation at https://veka0.github.io/lazurite/"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Unpack compiled .material.bin files into JSON and shader binaries
    Unpack {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
        /// Sorts variants and flags alphabetically during unpacking
        #[arg(long)]
        sort_flags: bool,
        /// Don't unpack compiled shaders
        #[arg(long)]
        skip_shaders: bool,
    },
    /// Pack unpacked material folders into .material.bin
    Pack {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
    },
    /// Inject shader metadata comments into text shaders
    Label {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
    },
    /// Restore source shaders and varying.def.sc from compiled materials
    Restore {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Maximum numbers of threads to use during restore
        #[arg(long, default_value_t = 0)]
        max_workers: usize,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
        /// Disable additional processing used for converting from restored GLSL to BGFX SC
        #[arg(long)]
        no_processing: bool,
        /// Maximum time allowed for slow search restoring algorithm, in seconds
        #[arg(long, default_value_t = 10.0)]
        timeout: f64,
        /// Restore separate files for individual passes
        #[arg(long)]
        split_passes: bool,
        /// Restore shader stages in a single file
        #[arg(long)]
        merge_stages: bool,
    },
    /// Build a Lazurite shader project
    Build {
        /// List of project inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Maximum numbers of threads to use during build
        #[arg(long, default_value_t = 0)]
        max_workers: usize,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
        /// Profiles to use when building projects
        #[arg(short, long, num_args = 0..)]
        profile: Option<Vec<String>>,
        /// Glob patterns for choosing materials during project compilation
        #[arg(short, long, num_args = 0..)]
        materials: Vec<String>,
        /// Glob patterns for excluding materials during project compilation
        #[arg(short, long, num_args = 0..)]
        exclude: Vec<String>,
        /// Additional defines, passed to shader compiler
        #[arg(short, long, num_args = 0..)]
        defines: Vec<String>,
        /// SHADERC compiler command
        #[arg(long)]
        shaderc: Option<String>,
        /// DXC compiler command
        #[arg(long)]
        dxc: Option<String>,
        /// Additional SHADERC compiler arguments
        #[arg(long, num_args = 0..)]
        shaderc_args: Vec<String>,
        /// Additional DXC compiler arguments
        #[arg(long, num_args = 0..)]
        dxc_args: Vec<String>,
        /// Do not validate compiled GLSL and ESSL code
        #[arg(long)]
        skip_validation: bool,
        /// glslang validator command
        #[arg(long)]
        glslang: Option<String>,
    },
    /// Print detailed information about .material.bin files
    Info {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
    },
    /// Clear compiled shader bytecode from .material.bin files
    Clear {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
    },
    /// Serialize material metadata into minimal .material.json format
    Serialize {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
    },
    /// Convert .material.bin between format versions
    Convert {
        /// List of inputs
        inputs: Vec<PathBuf>,
        /// Output path
        #[arg(short, long, default_value = "")]
        output: PathBuf,
        /// Input format version iteration
        #[arg(long = "format-iteration", short = 'f')]
        format_iteration: Option<i32>,
        /// Output material format version MAJOR.MINOR
        #[arg(short, long, default_value = "28")]
        version: String,
    },
}

fn list_packed_materials(inputs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if inputs.is_empty() {
        return Err(anyhow!("Material path argument was expected"));
    }

    let mut material_files = Vec::new();
    for material_path in inputs {
        if !material_path.exists() {
            return Err(anyhow!("Invalid path to material or folder: {:?}", material_path));
        }

        if material_path.is_file() {
            material_files.push(material_path.clone());
        } else {
            for entry in fs::read_dir(material_path)? {
                let entry = entry?;
                let file_path = entry.path();
                if file_path.is_file()
                    && file_path
                        .to_string_lossy()
                        .ends_with(Material::EXTENSION)
                {
                    material_files.push(file_path);
                }
            }
        }
    }

    Ok(material_files)
}

fn list_unpacked_materials(inputs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut material_folders = Vec::new();
    for path in inputs {
        if !path.exists() {
            return Err(anyhow!("Invalid path to material or folder: {:?}", path));
        }

        if path.is_file() && path.file_name().and_then(|n| n.to_str()) == Some("material.json") {
            if let Some(parent) = path.parent() {
                material_folders.push(parent.to_path_buf());
            }
        } else if path.is_dir() && path.join("material.json").is_file() {
            material_folders.push(path.clone());
        } else if path.is_dir() {
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                let child_path = entry.path();
                if child_path.is_dir() && child_path.join("material.json").is_file() {
                    material_folders.push(child_path);
                }
            }
        }
    }
    Ok(material_folders)
}

fn restore_single_material(
    file: &Path,
    output: &Path,
    format_iteration: Option<i32>,
    timeout: f64,
    split_passes: bool,
    merge_stages: bool,
    no_processing: bool,
) -> Result<()> {
    let file_name_os = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    println!("{}", file_name_os);
    let file_name = file_name_os
        .strip_suffix(Material::EXTENSION)
        .unwrap_or(&file_name_os)
        .to_string();

    let mut material = Material::load_bin_file(file, format_iteration)?;
    material.passes.sort_by(|a, b| a.name.cmp(&b.name));
    material.sort_variants();

    let varying = material.restore_varying_def(timeout);
    if !varying.is_empty() {
        let out_path = output.join(format!("{}.varying.def.sc", file_name));
        fs::write(out_path, varying)?;
    } else {
        println!(
            "Failed to generate varying.def.sc file, no input/output definitions were found in the target material."
        );
    }

    if material.encryption != EncryptionType::None {
        println!(
            "Warning! {} material is encrypted. This tool cannot be used to restore decrypted shaders.",
            file_name
        );
        return Ok(());
    }

    let mut platforms = HashSet::new();
    platforms.insert(ShaderPlatform::ESSL_310);

    let stages: HashSet<ShaderStage> = ShaderStage::all().into_iter().collect();

    let shader_codes = material.restore_shaders(
        &platforms,
        &stages,
        split_passes,
        merge_stages,
        !no_processing,
        timeout,
    );

    for (platform, stage, shader_pass, code) in shader_codes {
        let mut tokens = vec![file_name.clone()];
        if split_passes {
            tokens.push(shader_pass);
        }
        tokens.push(platform.name().to_string());
        if !merge_stages {
            tokens.push(stage.name().to_string());
        }
        tokens.push(if no_processing {
            platform.file_extension().to_string()
        } else {
            "sc".to_string()
        });
        let out_path = output.join(tokens.join("."));
        fs::write(out_path, code)?;
    }

    Ok(())
}

enum InfoNode {
    Scalar(String),
    List(Vec<InfoNode>),
    Map(Vec<(String, InfoNode)>),
}

fn format_info(obj: &InfoNode, depth: usize) -> String {
    const INDENT: &str = "  ";
    let separator = format!("{}- ", INDENT);
    match obj {
        InfoNode::Scalar(s) => s.clone(),
        InfoNode::List(list) => {
            if list.is_empty() {
                return String::new();
            }
            let prefix = if depth > 0 { "\n" } else { "" };
            let joined = list
                .iter()
                .map(|val| {
                    let s = if depth > 0 { separator.as_str() } else { "" };
                    format!("{}{}", s, format_info(val, depth + 1))
                })
                .collect::<Vec<_>>()
                .join("\n");
            let mut txt = format!("{}{}", prefix, joined);
            if depth > 1 {
                txt = format!("{}{}", INDENT, txt.replace('\n', &format!("\n{}", INDENT)));
            }
            txt
        }
        InfoNode::Map(entries) => {
            if entries.is_empty() {
                return String::new();
            }
            let prefix = if depth > 0 { "\n" } else { "" };
            let joined = entries
                .iter()
                .map(|(k, v)| {
                    let s = if depth > 0 { separator.as_str() } else { "" };
                    let count_suffix = match v {
                        InfoNode::List(l) => format!(" ({})", l.len()),
                        _ => String::new(),
                    };
                    format!("{}{}{}: {}", s, k, count_suffix, format_info(v, depth + 1))
                })
                .collect::<Vec<_>>()
                .join("\n");
            let mut txt = format!("{}{}", prefix, joined);
            if depth > 1 {
                txt = format!("{}{}", INDENT, txt.replace('\n', &format!("\n{}", INDENT)));
            }
            txt
        }
    }
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    let start_time = Instant::now();

    match cli.command {
        Commands::Unpack {
            inputs,
            output,
            format_iteration,
            sort_flags,
            skip_shaders,
        } => {
            for file in list_packed_materials(&inputs)? {
                let file_name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                println!("{}", file_name);

                let mut material = Material::load_bin_file(&file, format_iteration)?;
                if sort_flags {
                    material.sort_variants();
                }

                let mut actual_skip = skip_shaders;
                if material.encryption != EncryptionType::None {
                    println!(
                        "Warning! {} material is encrypted. This tool cannot be used to obtain decrypted shaders.",
                        material.name
                    );
                    actual_skip = true;
                }

                let dir_name = file_name
                    .strip_suffix(Material::EXTENSION)
                    .unwrap_or(&file_name);
                material.store(dir_name, &output, actual_skip)?;
            }
        }
        Commands::Pack { inputs, output } => {
            for folder in list_unpacked_materials(&inputs)? {
                let abs = fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
                let base = abs.file_name().unwrap_or_default().to_string_lossy();
                let file_name = format!("{}{}", base, Material::EXTENSION);
                println!("{}", file_name);

                let mut material = Material::new();
                material.load_unpacked_material(&folder)?;

                let out_file = File::create(output.join(&file_name))?;
                let mut writer = BufWriter::new(out_file);
                material.write(&mut writer)?;
            }
        }
        Commands::Label {
            inputs,
            output,
            format_iteration,
        } => {
            for file in list_packed_materials(&inputs)? {
                let file_name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                println!("{}", file_name);

                let mut material = Material::load_bin_file(&file, format_iteration)?;
                material.label();

                let out_file = File::create(output.join(&file_name))?;
                let mut writer = BufWriter::new(out_file);
                material.write(&mut writer)?;
            }
        }
        Commands::Clear {
            inputs,
            output,
            format_iteration,
        } => {
            for file in list_packed_materials(&inputs)? {
                let file_name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                println!("{}", file_name);

                let mut material = Material::load_bin_file(&file, format_iteration)?;
                for pass in &mut material.passes {
                    for variant in &mut pass.variants {
                        for shader in &mut variant.shaders {
                            shader.bgfx_shader.shader_bytes.clear();
                        }
                    }
                }
                material.encryption = EncryptionType::None;

                let out_file = File::create(output.join(&file_name))?;
                let mut writer = BufWriter::new(out_file);
                material.write(&mut writer)?;
            }
        }
        Commands::Restore {
            inputs,
            output,
            max_workers,
            format_iteration,
            no_processing,
            timeout,
            split_passes,
            merge_stages,
        } => {
            let mut paths: Vec<(PathBuf, u64)> = list_packed_materials(&inputs)?
                .into_iter()
                .map(|p| {
                    let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    (p, size)
                })
                .collect();
            paths.sort_by(|a, b| b.1.cmp(&a.1));

            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(max_workers)
                .build()?;

            pool.install(|| {
                paths.par_iter().try_for_each(|(path, _)| {
                    restore_single_material(
                        path,
                        &output,
                        format_iteration,
                        timeout,
                        split_passes,
                        merge_stages,
                        no_processing,
                    )
                })
            })?;
        }
        Commands::Build {
            inputs,
            output,
            max_workers,
            format_iteration,
            profile,
            materials,
            exclude,
            defines,
            shaderc,
            dxc,
            shaderc_args,
            dxc_args,
            skip_validation,
            glslang,
        } => {
            let parsed_defines: Vec<MacroDefine> =
                defines.iter().map(|d| MacroDefine::from_string(d)).collect();

            for path in inputs {
                println!("Compiling project {:?}", path);
                project::compile(
                    &path,
                    profile.as_deref(),
                    &output,
                    &materials,
                    &exclude,
                    &parsed_defines,
                    shaderc.as_deref(),
                    dxc.as_deref(),
                    &shaderc_args,
                    &dxc_args,
                    max_workers,
                    !skip_validation,
                    glslang.as_deref(),
                    format_iteration,
                )?;
            }
        }
        Commands::Info {
            inputs,
            format_iteration,
        } => {
            for file in list_packed_materials(&inputs)? {
                let file_name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                let mut material = Material::load_bin_file(&file, format_iteration)?;

                let mut shader_count = 0usize;
                let mut unique_bgfx_shaders: HashSet<Vec<u8>> = HashSet::new();

                for pass in &material.passes {
                    for variant in &pass.variants {
                        shader_count += variant.shaders.len();
                        for shader in &variant.shaders {
                            let mut buf = Vec::new();
                            shader
                                .bgfx_shader
                                .write(&mut buf, shader.platform, shader.stage)?;
                            unique_bgfx_shaders.insert(buf);
                        }
                    }
                }

                let unique_shader_count = unique_bgfx_shaders.len();

                material.buffers.sort_by_key(|b| b.register_slot);
                material.sort_variants();
                material.passes.sort_by(|a, b| a.name.cmp(&b.name));
                material.uniforms.sort_by(|a, b| a.name.cmp(&b.name));

                let mut platforms: Vec<String> = material
                    .get_platforms()
                    .into_iter()
                    .map(|p| p.name().to_string())
                    .collect();
                platforms.sort();

                let mut stages: Vec<String> = material
                    .get_stages()
                    .into_iter()
                    .map(|s| s.name().to_string())
                    .collect();
                stages.sort();

                let mut passes_entries = Vec::new();
                let mut output_bindings_entries = Vec::new();

                for pass in &material.passes {
                    let macro_name = crate::util::generate_pass_name_macro(&pass.name);
                    let fragment_outputs = match crate::util::reconstruct_fragment_outputs(
                        pass.output_binding_signature,
                    ) {
                        None => "Unknown".to_string(),
                        Some(mut rec) => {
                            rec.sort();
                            format!("[{}]", rec.join(", "))
                        }
                    };
                    let binding_str = format!(
                        "{} (Signature = {})",
                        fragment_outputs, pass.output_binding_signature
                    );
                    passes_entries.push((pass.name.clone(), InfoNode::Scalar(macro_name)));
                    output_bindings_entries
                        .push((pass.name.clone(), InfoNode::Scalar(binding_str)));
                }

                let flag_defs = material.get_flag_definitions();
                let mut sorted_flag_keys: Vec<_> = flag_defs.keys().cloned().collect();
                sorted_flag_keys.sort();
                let mut flag_entries = Vec::new();
                for k in sorted_flag_keys {
                    let mut vals: Vec<_> = flag_defs[&k].iter().cloned().collect();
                    vals.sort();
                    let val_entries = vals
                        .into_iter()
                        .map(|v| {
                            let m = crate::util::generate_flag_name_macro(&k, &v, false);
                            (v, InfoNode::Scalar(m))
                        })
                        .collect();
                    flag_entries.push((k, InfoNode::Map(val_entries)));
                }

                let mut buffer_entries = Vec::new();
                for b in &material.buffers {
                    let header = format!(
                        "{} {} {}{}",
                        b.precision.name(),
                        b.buffer_type.name(),
                        b.name,
                        if b.texture_format.is_empty() {
                            String::new()
                        } else {
                            format!(" {}", b.texture_format)
                        }
                    );
                    let sampler_node = match &b.sampler_state {
                        Some(ss) => InfoNode::Map(vec![
                            (
                                "Texture Filter".to_string(),
                                InfoNode::Scalar(ss.filter.name().to_string()),
                            ),
                            (
                                "Texture Wrap".to_string(),
                                InfoNode::Scalar(ss.wrapping.name().to_string()),
                            ),
                        ]),
                        None => InfoNode::Scalar(String::new()),
                    };
                    let custom_type_node = match &b.custom_type_info {
                        Some(cti) => InfoNode::Map(vec![
                            ("Struct".to_string(), InfoNode::Scalar(cti.struct_name.clone())),
                            ("Size".to_string(), InfoNode::Scalar(cti.size.to_string())),
                        ]),
                        None => InfoNode::Scalar(String::new()),
                    };

                    buffer_entries.push((
                        header,
                        InfoNode::Map(vec![
                            (
                                "Register Slot".to_string(),
                                InfoNode::Scalar(b.register_slot.to_string()),
                            ),
                            (
                                "Binding Slot".to_string(),
                                InfoNode::Scalar(b.binding_slot.to_string()),
                            ),
                            (
                                "Slot Count".to_string(),
                                InfoNode::Scalar(b.slot_count.to_string()),
                            ),
                            (
                                "Unordered Access".to_string(),
                                InfoNode::Scalar(b.unordered_access.to_string()),
                            ),
                            (
                                "Texture Path".to_string(),
                                InfoNode::Scalar(b.texture_path.clone()),
                            ),
                            ("Sampler State".to_string(), sampler_node),
                            ("Custom Type Info".to_string(), custom_type_node),
                        ]),
                    ));
                }

                let uniform_nodes: Vec<InfoNode> = material
                    .uniforms
                    .iter()
                    .map(|u| {
                        let arr_suffix = if u.count > 1 {
                            format!("[{}]", u.count)
                        } else {
                            String::new()
                        };
                        let def_suffix = if !u.default.is_empty() {
                            let vals: Vec<String> = u.default.iter().map(|d| d.to_string()).collect();
                            format!(" = [{}]", vals.join(", "))
                        } else {
                            String::new()
                        };
                        InfoNode::Scalar(format!(
                            "{} {}{}{}",
                            u.uniform_type.name(),
                            u.name,
                            arr_suffix,
                            def_suffix
                        ))
                    })
                    .collect();

                let mut override_strings: Vec<String> = material
                    .uniform_overrides
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect();
                override_strings.sort();
                let override_nodes: Vec<InfoNode> =
                    override_strings.into_iter().map(InfoNode::Scalar).collect();

                let root = InfoNode::Map(vec![
                    ("Name".to_string(), InfoNode::Scalar(material.name.clone())),
                    (
                        "Format Version".to_string(),
                        InfoNode::Scalar(format!(
                            "{} (iteration: {}{})",
                            material.version,
                            material.format_version_iteration,
                            if format_iteration.is_none() {
                                ", auto-detected"
                            } else {
                                ""
                            }
                        )),
                    ),
                    (
                        "Encryption".to_string(),
                        InfoNode::Scalar(material.encryption.name().to_string()),
                    ),
                    ("Parent".to_string(), InfoNode::Scalar(material.parent.clone())),
                    (
                        "Total Shaders".to_string(),
                        InfoNode::Scalar(format!(
                            "{} (unique: {})",
                            shader_count, unique_shader_count
                        )),
                    ),
                    (
                        "Platforms".to_string(),
                        InfoNode::List(platforms.into_iter().map(InfoNode::Scalar).collect()),
                    ),
                    (
                        "Stages".to_string(),
                        InfoNode::List(stages.into_iter().map(InfoNode::Scalar).collect()),
                    ),
                    ("Passes".to_string(), InfoNode::Map(passes_entries)),
                    (
                        "Fragment Output Bindings".to_string(),
                        InfoNode::Map(output_bindings_entries),
                    ),
                    ("Flags".to_string(), InfoNode::Map(flag_entries)),
                    ("Buffers".to_string(), InfoNode::Map(buffer_entries)),
                    ("Uniforms".to_string(), InfoNode::List(uniform_nodes)),
                    ("Uniform Overrides".to_string(), InfoNode::List(override_nodes)),
                ]);

                println!("#### {} ####", file_name);
                println!("{}", format_info(&root, 0));
            }
        }
        Commands::Serialize {
            inputs,
            output,
            format_iteration,
        } => {
            for file in list_packed_materials(&inputs)? {
                let file_name_os = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                let file_name = file_name_os
                    .strip_suffix(Material::EXTENSION)
                    .unwrap_or(&file_name_os);
                println!("{}", file_name);

                let mut material = Material::load_bin_file(&file, format_iteration)?;
                material.buffers.sort_by(|a, b| a.name.cmp(&b.name));
                material.uniforms.sort_by(|a, b| a.name.cmp(&b.name));
                material.passes.sort_by(|a, b| a.name.cmp(&b.name));
                material.sort_variants();

                material.store_minimal(file_name, &output)?;
            }
        }
        Commands::Convert {
            inputs,
            output,
            format_iteration,
            version,
        } => {
            for file in list_packed_materials(&inputs)? {
                let file_name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                println!("{}", file_name);

                let mut material = Material::load_bin_file(&file, format_iteration)?;
                let parts: Vec<&str> = version.split('.').collect();
                material.version = parts[0].parse()?;
                material.format_version_iteration = if parts.len() > 1 {
                    parts[1].parse()?
                } else {
                    -1
                };

                let out_file = File::create(output.join(&file_name))?;
                let mut writer = BufWriter::new(out_file);
                material.write(&mut writer)?;
            }
        }
    }

    let elapsed = start_time.elapsed().as_secs_f64();
    println!("Completed in {:.2} seconds", elapsed);
    Ok(())
}
