use once_cell::sync::Lazy;
use regex::Regex;

use crate::decompiler::macro_decompiler::{restore_code, InputVariant};
use crate::material::platform::ShaderPlatform;
use crate::material::precision::Precision;
use crate::material::shader_pass::shader_input::{Interpolation, ShaderInput};
use crate::material::stage::ShaderStage;
use crate::util;

pub fn generate_varying_line(shader_input: &ShaderInput, stage: ShaderStage) -> (bool, String) {
    let mut line = String::new();
    let mut is_instance_data = false;

    if shader_input.precision != Precision::None {
        line.push_str(shader_input.precision.name());
        line.push(' ');
    }
    if shader_input.interpolation != Interpolation::None {
        line.push_str(shader_input.interpolation.name());
        line.push(' ');
    }
    line.push_str(shader_input.input_type.name());
    line.push(' ');

    let name = if let Some(rest) = shader_input.name.strip_prefix("instanceData") {
        is_instance_data = true;
        format!("i_data{}", rest)
    } else if stage == ShaderStage::Vertex {
        format!("a_{}", shader_input.semantic.get_variable_name())
    } else {
        shader_input.name.clone()
    };

    line.push_str(&name);
    line.push_str(" : ");
    line.push_str(&shader_input.semantic.get_name());
    line.push(';');

    (is_instance_data, line)
}

pub fn restore_varying(permutations: &[InputVariant], search_timeout: f64) -> String {
    let (_, mut code) = restore_code(permutations, false, false, search_timeout);

    for p in ShaderPlatform::all() {
        let p_name = p.name();
        let macro_name = util::format_definition_name(p_name);
        if p_name == "Metal" {
            code = code.replace(&macro_name, "BGFX_SHADER_LANGUAGE_METAL");
        } else if p_name == "Vulkan" {
            code = code.replace(&macro_name, "BGFX_SHADER_LANGUAGE_SPIRV");
        } else if p_name == "PSSL" {
            code = code.replace(&macro_name, "BGFX_SHADER_LANGUAGE_PSSL");
        } else if let Some(ver) = p_name.strip_prefix("ESSL_") {
            let re_ifdef = Regex::new(&format!(r"#ifdef\s+{}", macro_name)).unwrap();
            let re_ifndef = Regex::new(&format!(r"#ifndef\s+{}", macro_name)).unwrap();
            let re_defined = Regex::new(&format!(r"defined\({}\)", macro_name)).unwrap();

            code = re_ifdef
                .replace_all(
                    &code,
                    format!("#if BGFX_SHADER_LANGUAGE_GLSL == {}", ver),
                )
                .to_string();
            code = re_ifndef
                .replace_all(
                    &code,
                    format!("#if BGFX_SHADER_LANGUAGE_GLSL != {}", ver),
                )
                .to_string();
            code = re_defined
                .replace_all(
                    &code,
                    format!("BGFX_SHADER_LANGUAGE_GLSL == {}", ver),
                )
                .to_string();
        } else if let Some(ver) = p_name.strip_prefix("GLSL_") {
            let re_ifdef = Regex::new(&format!(r"#ifdef\s+{}", macro_name)).unwrap();
            let re_ifndef = Regex::new(&format!(r"#ifndef\s+{}", macro_name)).unwrap();
            let re_defined = Regex::new(&format!(r"defined\({}\)", macro_name)).unwrap();

            code = re_ifdef
                .replace_all(
                    &code,
                    format!("#if BGFX_SHADER_LANGUAGE_GLSL == {}", ver),
                )
                .to_string();
            code = re_ifndef
                .replace_all(
                    &code,
                    format!("#if BGFX_SHADER_LANGUAGE_GLSL != {}", ver),
                )
                .to_string();
            code = re_defined
                .replace_all(
                    &code,
                    format!("BGFX_SHADER_LANGUAGE_GLSL == {}", ver),
                )
                .to_string();
        } else if p_name.starts_with("Direct3D_SM") {
            let ver = if p == ShaderPlatform::Direct3D_SM40 {
                400
            } else {
                500
            };
            let re_ifdef = Regex::new(&format!(r"#ifdef\s+{}", macro_name)).unwrap();
            let re_ifndef = Regex::new(&format!(r"#ifndef\s+{}", macro_name)).unwrap();
            let re_defined = Regex::new(&format!(r"defined\({}\)", macro_name)).unwrap();

            code = re_ifdef
                .replace_all(
                    &code,
                    format!("#if BGFX_SHADER_LANGUAGE_HLSL == {}", ver),
                )
                .to_string();
            code = re_ifndef
                .replace_all(
                    &code,
                    format!("#if BGFX_SHADER_LANGUAGE_HLSL != {}", ver),
                )
                .to_string();
            code = re_defined
                .replace_all(
                    &code,
                    format!("BGFX_SHADER_LANGUAGE_HLSL == {}", ver),
                )
                .to_string();
        }
    }

    static RE_UNWANTED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"(?m)(highp|mediump|lowp|smooth|noperspective|centroid) ").unwrap()
    });
    code = RE_UNWANTED.replace_all(&code, "").to_string();
    code
}
