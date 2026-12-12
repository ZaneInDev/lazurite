use anyhow::{anyhow, Result};
use glob::{glob, Pattern};
use once_cell::sync::Lazy;
use rayon::prelude::*;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

use crate::compiler::dxc::DxcCompiler;
use crate::compiler::glslang::Glslang;
use crate::compiler::macro_define::MacroDefine;
use crate::compiler::shaderc::{generate_bgfx_defines, ShadercCompiler};
use crate::material::platform::ShaderPlatform;
use crate::material::shader_pass::bgfx_shader::BgfxShader;
use crate::material::shader_pass::variant::Variant;
use crate::material::shader_pass::Pass;
use crate::material::stage::ShaderStage;
use crate::material::Material;
use crate::project::compiler_type::CompilerType;
use crate::project::material_config::MaterialConfig;
use crate::project::project_config::ProjectConfig;
use crate::util;

/// Simple C preprocessor implementation for `varying.def.sc` handling `#include`, `#define`,
/// `#ifdef`, `#ifndef`, `#if`, `#elif`, `#else`, `#endif`, and macro substitution.
fn preprocess_varying_file(
    varying_path: &Path,
    include_dirs: &[String],
    initial_defines: &[MacroDefine],
) -> Result<String> {
    let mut defines: HashMap<String, String> = HashMap::new();
    for d in initial_defines {
        defines.insert(
            d.name.clone(),
            d.value.clone().unwrap_or_else(|| "1".to_string()),
        );
    }

    fn resolve_include(inc: &str, current_dir: &Path, include_dirs: &[String]) -> Option<PathBuf> {
        let local = current_dir.join(inc);
        if local.is_file() {
            return Some(local);
        }
        for dir in include_dirs {
            let candidate = Path::new(dir).join(inc);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn eval_expr(expr: &str, defines: &HashMap<String, String>) -> bool {
        static RE_DEFINED: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"defined\s*\(\s*([A-Za-z_]\w*)\s*\)").unwrap());
        static RE_DEFINED_BARE: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"defined\s+([A-Za-z_]\w*)").unwrap());
        static RE_IDENT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b([A-Za-z_]\w*)\b").unwrap());

        let mut s = RE_DEFINED
            .replace_all(expr, |caps: &regex::Captures| {
                if defines.contains_key(&caps[1]) {
                    "1".to_string()
                } else {
                    "0".to_string()
                }
            })
            .to_string();
        s = RE_DEFINED_BARE
            .replace_all(&s, |caps: &regex::Captures| {
                if defines.contains_key(&caps[1]) {
                    "1".to_string()
                } else {
                    "0".to_string()
                }
            })
            .to_string();

        s = RE_IDENT
            .replace_all(&s, |caps: &regex::Captures| {
                let ident = &caps[1];
                defines
                    .get(ident)
                    .cloned()
                    .unwrap_or_else(|| "0".to_string())
            })
            .to_string();

        // Evaluate simple ||, &&, ==, !=, !, and integer literals
        for or_part in s.split("||") {
            let mut and_ok = true;
            for and_part in or_part.split("&&") {
                let tok = and_part.trim();
                let cond = if let Some(rest) = tok.strip_prefix('!') {
                    rest.trim().parse::<i64>().unwrap_or(0) == 0
                } else if let Some((lhs, rhs)) = tok.split_once("==") {
                    lhs.trim().parse::<i64>().unwrap_or(0)
                        == rhs.trim().parse::<i64>().unwrap_or(0)
                } else if let Some((lhs, rhs)) = tok.split_once("!=") {
                    lhs.trim().parse::<i64>().unwrap_or(0)
                        != rhs.trim().parse::<i64>().unwrap_or(0)
                } else {
                    tok.parse::<i64>().unwrap_or(0) != 0
                };
                if !cond {
                    and_ok = false;
                    break;
                }
            }
            if and_ok {
                return true;
            }
        }
        false
    }

    fn process_file(
        file_path: &Path,
        include_dirs: &[String],
        defines: &mut HashMap<String, String>,
        out: &mut String,
    ) -> Result<()> {
        let content = fs::read_to_string(file_path)?;
        let current_dir = file_path.parent().unwrap_or_else(|| Path::new("."));
        // Stack of (parent_active, current_branch_active, any_branch_taken)
        let mut cond_stack: Vec<(bool, bool, bool)> = Vec::new();

        for line in content.lines() {
            let trimmed = line.trim();
            let is_active = cond_stack.last().map(|s| s.1).unwrap_or(true);

            if let Some(rest) = trimmed.strip_prefix("#ifdef ") {
                let macro_name = rest.trim();
                let cond = defines.contains_key(macro_name);
                let branch = is_active && cond;
                cond_stack.push((is_active, branch, branch));
                continue;
            } else if let Some(rest) = trimmed.strip_prefix("#ifndef ") {
                let macro_name = rest.trim();
                let cond = !defines.contains_key(macro_name);
                let branch = is_active && cond;
                cond_stack.push((is_active, branch, branch));
                continue;
            } else if let Some(rest) = trimmed.strip_prefix("#if ") {
                let cond = eval_expr(rest.trim(), defines);
                let branch = is_active && cond;
                cond_stack.push((is_active, branch, branch));
                continue;
            } else if let Some(rest) = trimmed.strip_prefix("#elif ") {
                if let Some((parent_act, cur_act, taken)) = cond_stack.last_mut() {
                    if *parent_act && !*taken && eval_expr(rest.trim(), defines) {
                        *cur_act = true;
                        *taken = true;
                    } else {
                        *cur_act = false;
                    }
                }
                continue;
            } else if trimmed == "#else" {
                if let Some((parent_act, cur_act, taken)) = cond_stack.last_mut() {
                    if *parent_act && !*taken {
                        *cur_act = true;
                        *taken = true;
                    } else {
                        *cur_act = false;
                    }
                }
                continue;
            } else if trimmed == "#endif" {
                cond_stack.pop();
                continue;
            }

            if !is_active {
                continue;
            }

            if let Some(rest) = trimmed.strip_prefix("#define ") {
                let mut parts = rest.trim().splitn(2, char::is_whitespace);
                if let Some(k) = parts.next() {
                    let v = parts.next().unwrap_or("1").trim().to_string();
                    defines.insert(k.to_string(), v);
                }
                continue;
            } else if let Some(rest) = trimmed.strip_prefix("#undef ") {
                defines.remove(rest.trim());
                continue;
            } else if let Some(rest) = trimmed.strip_prefix("#include ") {
                let inc_name = rest.trim().trim_matches('"').trim_matches('<').trim_matches('>');
                if let Some(inc_path) = resolve_include(inc_name, current_dir, include_dirs) {
                    process_file(&inc_path, include_dirs, defines, out)?;
                }
                continue;
            }

            out.push_str(line);
            out.push('\n');
        }
        Ok(())
    }

    let mut result = String::new();
    process_file(varying_path, include_dirs, &mut defines, &mut result)?;
    Ok(result)
}

fn load_merge_material(path: &Path, format_version_iteration: Option<i32>) -> Result<Material> {
    if path
        .to_string_lossy()
        .ends_with(Material::EXTENSION)
    {
        Material::load_bin_file(path, format_version_iteration)
    } else {
        Material::load_minimal_json(path)
    }
}

fn merge_source_by_name(
    name: &str,
    platforms: &[ShaderPlatform],
    merge_source: &[PathBuf],
    cache: &mut HashMap<PathBuf, (String, HashSet<ShaderPlatform>)>,
    format_version_iteration: Option<i32>,
) -> Result<Option<Material>> {
    let mut mat: Option<Material> = None;
    for &platform in platforms {
        for path in merge_source {
            let mut found_platform = false;
            if let Some((cache_name, cache_platforms)) = cache.get(path).cloned() {
                if cache_name == name && cache_platforms.contains(&platform) {
                    found_platform = true;
                    let temp_mat = load_merge_material(path, format_version_iteration)?;
                    if let Some(ref mut m) = mat {
                        m.merge_variants(&temp_mat);
                    } else {
                        mat = Some(temp_mat);
                    }
                }
            } else {
                let temp_mat = load_merge_material(path, format_version_iteration)?;
                let mat_platforms = temp_mat.get_platforms();
                let temp_name = temp_mat.name.clone();
                if temp_name == name && mat_platforms.contains(&platform) {
                    found_platform = true;
                    if let Some(ref mut m) = mat {
                        m.merge_variants(&temp_mat);
                    } else {
                        mat = Some(temp_mat);
                    }
                }
                cache.insert(path.clone(), (temp_name, mat_platforms));
            }
            if found_platform {
                break;
            }
        }
    }
    Ok(mat)
}

fn merge_source_by_path(
    name: &str,
    platforms: &[ShaderPlatform],
    merge_source: &[PathBuf],
    cache: &mut HashMap<PathBuf, (String, HashSet<ShaderPlatform>)>,
    format_version_iteration: Option<i32>,
) -> Result<Option<Material>> {
    let mut mat: Option<Material> = None;
    let bin_name = format!("{}{}", name, Material::EXTENSION);
    let json_name = format!("{}{}", name, Material::JSON_EXTENSION);

    for &platform in platforms {
        for path in merge_source {
            let base = path.file_name().unwrap_or_default().to_string_lossy();
            if base != bin_name && base != json_name {
                continue;
            }
            let mut found_platform = false;
            if let Some((_, cache_platforms)) = cache.get(path).cloned() {
                if cache_platforms.contains(&platform) {
                    found_platform = true;
                    let temp_mat = load_merge_material(path, format_version_iteration)?;
                    if let Some(ref mut m) = mat {
                        m.merge_variants(&temp_mat);
                    } else {
                        mat = Some(temp_mat);
                    }
                }
            } else {
                let temp_mat = load_merge_material(path, format_version_iteration)?;
                let mat_platforms = temp_mat.get_platforms();
                let temp_name = temp_mat.name.clone();
                if mat_platforms.contains(&platform) {
                    found_platform = true;
                    if let Some(ref mut m) = mat {
                        m.merge_variants(&temp_mat);
                    } else {
                        mat = Some(temp_mat);
                    }
                }
                cache.insert(path.clone(), (temp_name, mat_platforms));
            }
            if found_platform {
                break;
            }
        }
    }
    Ok(mat)
}

fn merge_source_materials(
    mat_dir: &Path,
    platforms: &[ShaderPlatform],
    merge_source: &[PathBuf],
    material_cache: &mut HashMap<PathBuf, (String, HashSet<ShaderPlatform>)>,
    format_version_iteration: Option<i32>,
) -> Result<Option<Material>> {
    let mut name = mat_dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let mut use_name = false;
    let path = mat_dir.join("material.json");
    if path.is_file() {
        let content = fs::read_to_string(&path)?;
        let json_data: Value = json5::from_str(&content)?;
        if let Some(n) = json_data.get("name").and_then(|v| v.as_str()) {
            name = n.to_string();
            use_name = true;
        }
    }

    if use_name {
        merge_source_by_name(
            &name,
            platforms,
            merge_source,
            material_cache,
            format_version_iteration,
        )
    } else {
        merge_source_by_path(
            &name,
            platforms,
            merge_source,
            material_cache,
            format_version_iteration,
        )
    }
}

fn generate_defines(
    config: &ProjectConfig,
    material: &Material,
    mat_config: &MaterialConfig,
    shader_pass: &Pass,
    variant: &Variant,
) -> Vec<MacroDefine> {
    let mut defines = config.macros.clone();
    if mat_config.compiler_type == CompilerType::Shaderc {
        defines.push(MacroDefine::new_int("BGFX_CONFIG_MAX_BONES", 4));
    }

    for s in &material.buffers {
        defines.push(MacroDefine::new_int(
            format!("s_{}_REG", s.name),
            s.register_slot as i64,
        ));
    }

    if let Some(pass_macros) = mat_config.macro_overwrite_pass.get(&shader_pass.name) {
        defines.extend(pass_macros.clone());
    } else {
        defines.push(MacroDefine::new(
            util::generate_pass_name_macro(&shader_pass.name),
            None,
        ));
    }

    for (key, value) in &variant.flags {
        if let Some(val_map) = mat_config.macro_overwrite_flags.get(key) {
            if let Some(flag_macros) = val_map.get(value) {
                defines.extend(flag_macros.clone());
                continue;
            }
        }
        defines.push(MacroDefine::new(
            util::generate_flag_name_macro(key, value, false),
            None,
        ));
    }

    defines
}

fn compile_bgfx_shader_async(
    shaderc_compiler: &ShadercCompiler,
    code_path: &Path,
    stage: ShaderStage,
    platform: ShaderPlatform,
    varying_path: Option<&Path>,
    include: &[String],
    defines: &[MacroDefine],
    options: &[String],
    glslang: Option<&Glslang>,
) -> Result<BgfxShader> {
    let compiled_shader = if stage == ShaderStage::Compute {
        shaderc_compiler.compile(code_path, platform, stage, None, include, defines, options)?
    } else {
        let v_path = varying_path.ok_or_else(|| anyhow!("Missing varying path"))?;
        let mut varying_defines = defines.to_vec();
        varying_defines.extend(generate_bgfx_defines(platform, stage));
        let preprocessed = preprocess_varying_file(v_path, include, &varying_defines)?;

        let temp_file = NamedTempFile::new()?;
        fs::write(temp_file.path(), preprocessed)?;

        shaderc_compiler.compile(
            code_path,
            platform,
            stage,
            Some(temp_file.path()),
            include,
            defines,
            options,
        )?
    };

    if let Some(validator) = glslang {
        let p_name = platform.name();
        if p_name.starts_with("GLSL") || p_name.starts_with("ESSL") {
            let code = String::from_utf8_lossy(&compiled_shader.shader_bytes);
            let code = util::insert_version_directive(&code, platform);
            if let Err(e) = validator.validate(code.as_bytes(), platform, stage) {
                let defs_str: Vec<String> = defines.iter().map(|d| d.format_cpp()).collect();
                return Err(anyhow!(
                    "{}\nStage: {}\nPlatform: {}\nDefines: {:?}",
                    e,
                    stage.name(),
                    platform.name(),
                    defs_str
                ));
            }
        }
    }

    Ok(compiled_shader)
}

fn get_material_folders(proj_config: &ProjectConfig, project_path: &Path) -> Result<Vec<PathBuf>> {
    let mut material_folders: BTreeSet<PathBuf> = BTreeSet::new();
    let exclude_patterns: Vec<Pattern> = proj_config
        .exclude_patterns
        .iter()
        .filter_map(|p| Pattern::new(p).ok())
        .collect();

    for pattern in &proj_config.include_patterns {
        let full_pattern = project_path.join(pattern).to_string_lossy().to_string();
        for entry in glob(&full_pattern)? {
            let path = entry?;
            if path.is_dir() {
                let rel_name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                let is_excluded = exclude_patterns.iter().any(|pat| pat.matches(&rel_name));
                if !is_excluded {
                    material_folders.insert(path);
                }
            }
        }
    }
    Ok(material_folders.into_iter().collect())
}

#[allow(clippy::too_many_arguments)]
pub fn compile(
    project_path: &Path,
    profiles: Option<&[String]>,
    output_folder: &Path,
    material_patterns: &[String],
    exclude_material_patterns: &[String],
    defines: &[MacroDefine],
    shaderc_path: Option<&str>,
    dxc_path: Option<&str>,
    shaderc_args: &[String],
    dxc_args: &[String],
    max_workers: usize,
    validate: bool,
    glslang_path: Option<&str>,
    format_version_iteration: Option<i32>,
) -> Result<()> {
    if !project_path.is_dir() {
        return Err(anyhow!(
            "Failed to compile project: {:?} is not a folder.",
            project_path
        ));
    }

    let profiles = profiles.unwrap_or(&[]);
    let mut proj_config = ProjectConfig::new();
    proj_config.read_json_file(&project_path.join("project.json"), profiles)?;
    let project_platforms: HashSet<ShaderPlatform> =
        proj_config.platforms.iter().copied().collect();

    if !material_patterns.is_empty() {
        proj_config.include_patterns = material_patterns.to_vec();
        proj_config.exclude_patterns.clear();
    }
    if !exclude_material_patterns.is_empty() {
        proj_config
            .exclude_patterns
            .extend(exclude_material_patterns.iter().cloned());
    }
    if let Some(fi) = format_version_iteration {
        proj_config.format_version_iteration = Some(fi);
    }

    let mut shaderc_compiler: Option<ShadercCompiler> = None;
    let mut dxc_compiler: Option<DxcCompiler> = None;
    let glslang: Option<Glslang> = if validate {
        Glslang::new(glslang_path).ok()
    } else {
        None
    };

    let mut material_cache: HashMap<PathBuf, (String, HashSet<ShaderPlatform>)> = HashMap::new();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(max_workers)
        .build()?;

    for mat_dir in get_material_folders(&proj_config, project_path)? {
        let mat_name = mat_dir.file_name().unwrap_or_default().to_string_lossy();
        println!("{}", mat_name);

        let mut mat_config = MaterialConfig::new();
        mat_config.read_from_json_file(&mat_dir.join("config.json"))?;

        let compilable_platforms: HashSet<ShaderPlatform> = project_platforms
            .intersection(&mat_config.supported_platforms)
            .copied()
            .collect();

        let mut material = merge_source_materials(
            &mat_dir,
            &proj_config.platforms,
            &proj_config.merge_source,
            &mut material_cache,
            proj_config.format_version_iteration,
        )?
        .unwrap_or_default();

        if material.get_platforms().is_empty() {
            let all_plats: Vec<ShaderPlatform> = ShaderPlatform::all().to_vec();
            let temp_mat = merge_source_materials(
                &mat_dir,
                &all_plats,
                &proj_config.merge_source,
                &mut material_cache,
                proj_config.format_version_iteration,
            )?;
            if let Some(tm) = temp_mat {
                material = tm;
            } else if !proj_config.merge_source.is_empty() {
                println!("Warning! Failed to find merge source for {}", mat_name);
            }
        }

        material.add_platforms(&compilable_platforms);
        let all_set: HashSet<ShaderPlatform> = ShaderPlatform::all().into_iter().collect();
        let to_remove: HashSet<ShaderPlatform> =
            all_set.difference(&project_platforms).copied().collect();
        material.remove_platforms(&to_remove);

        material.load_unpacked_material(&mat_dir)?;

        struct CompileTask {
            pass_idx: usize,
            var_idx: usize,
            shader_idx: usize,
            code_path: PathBuf,
            stage: ShaderStage,
            platform: ShaderPlatform,
            varying_path: Option<PathBuf>,
            entry_point: String,
            defines: Vec<MacroDefine>,
        }

        let mut tasks = Vec::new();
        for (pass_idx, shader_pass) in material.passes.iter().enumerate() {
            for (var_idx, variant) in shader_pass.variants.iter().enumerate() {
                for (shader_idx, shader) in variant.shaders.iter().enumerate() {
                    if !compilable_platforms.contains(&shader.platform) {
                        continue;
                    }

                    let file_overwrite = mat_config
                        .file_overwrite_pass
                        .get(&shader_pass.name)
                        .unwrap_or(&mat_config.file_overwrite_default);

                    let code_path = mat_dir.join(file_overwrite.get_stage(shader.stage));
                    if !code_path.is_file() {
                        continue;
                    }

                    let mut varying_path = None;
                    let mut entry_point = String::new();

                    if mat_config.compiler_type == CompilerType::Shaderc {
                        if shaderc_compiler.is_none() {
                            shaderc_compiler = Some(ShadercCompiler::new(shaderc_path)?);
                        }
                        if shader.stage != ShaderStage::Compute {
                            let vp = mat_dir.join(&file_overwrite.varying);
                            if !vp.is_file() {
                                println!(
                                    "Varying file {:?} was not found! Skipping current shader.",
                                    vp
                                );
                                continue;
                            }
                            varying_path = Some(vp);
                        }
                    } else {
                        if dxc_compiler.is_none() {
                            dxc_compiler = Some(DxcCompiler::new(dxc_path)?);
                        }
                        entry_point = if file_overwrite.entry_point.is_empty() {
                            shader_pass.name.clone()
                        } else {
                            file_overwrite.entry_point.clone()
                        };
                    }

                    let mut task_defines = generate_defines(
                        &proj_config,
                        &material,
                        &mat_config,
                        shader_pass,
                        variant,
                    );
                    task_defines.extend(defines.iter().cloned());

                    tasks.push(CompileTask {
                        pass_idx,
                        var_idx,
                        shader_idx,
                        code_path,
                        stage: shader.stage,
                        platform: shader.platform,
                        varying_path,
                        entry_point,
                        defines: task_defines,
                    });
                }
            }
        }

        if mat_config.compiler_type == CompilerType::Shaderc {
            if let Some(ref sc) = shaderc_compiler {
                let mut opts = mat_config.compiler_options.clone();
                opts.extend(shaderc_args.iter().cloned());

                let results: Vec<Result<BgfxShader>> = pool.install(|| {
                    tasks
                        .par_iter()
                        .map(|t| {
                            compile_bgfx_shader_async(
                                sc,
                                &t.code_path,
                                t.stage,
                                t.platform,
                                t.varying_path.as_deref(),
                                &proj_config.include_search_paths,
                                &t.defines,
                                &opts,
                                glslang.as_ref(),
                            )
                        })
                        .collect()
                });

                for (task, res) in tasks.into_iter().zip(results.into_iter()) {
                    let bgfx = res?;
                    material.passes[task.pass_idx].variants[task.var_idx].shaders[task.shader_idx]
                        .bgfx_shader = bgfx;
                }
            }
        } else if let Some(ref dc) = dxc_compiler {
            let mut opts = mat_config.compiler_options.clone();
            opts.extend(dxc_args.iter().cloned());

            let results: Vec<Result<Vec<u8>>> = pool.install(|| {
                tasks
                    .par_iter()
                    .map(|t| {
                        dc.compile(
                            &t.code_path,
                            t.platform,
                            t.stage,
                            Some(&t.entry_point),
                            &proj_config.include_search_paths,
                            &t.defines,
                            &opts,
                        )
                    })
                    .collect()
            });

            for (task, res) in tasks.into_iter().zip(results.into_iter()) {
                let bytes = res?;
                material.passes[task.pass_idx].variants[task.var_idx].shaders[task.shader_idx]
                    .bgfx_shader
                    .shader_bytes = bytes;
            }
        }

        // Filter empty shaders.
        for shader_pass in &mut material.passes {
            for variant in &mut shader_pass.variants {
                variant
                    .shaders
                    .retain(|s| !s.bgfx_shader.shader_bytes.is_empty());
            }
        }

        let out_dir = if output_folder.as_os_str().is_empty() {
            project_path.parent().unwrap_or_else(|| Path::new("."))
        } else {
            output_folder
        };
        let filepath = out_dir.join(format!("{}{}", mat_name, Material::EXTENSION));
        let out_file = File::create(filepath)?;
        let mut writer = BufWriter::new(out_file);
        material.write(&mut writer)?;
    }

    Ok(())
}
