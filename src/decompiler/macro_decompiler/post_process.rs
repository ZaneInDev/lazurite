use once_cell::sync::Lazy;
use regex::Regex;

pub fn post_process_code(code: &str, restore_bgfx_macros: bool) -> String {
    static RE_MULTI_NEWLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());
    static RE_EMPTY_IF: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^#(if|ifdef|ifndef)[^\n]*\n#endif\n?").unwrap());
    static RE_ELSE_ENDIF: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^#else\n#endif").unwrap());
    static RE_IF_ELSE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^#ifdef ([^\n]+)\n#else\n").unwrap());
    static RE_IFNDEF_ELSE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^#ifndef ([^\n]+)\n#else\n").unwrap());
    static RE_GL_FRAG_COLOR: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\bgl_FragColor\b").unwrap());
    static RE_GL_FRAG_DATA: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\bgl_FragData\[(\d+)\]").unwrap());
    static RE_TEXTURE_2D: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"\btexture\s*\(").unwrap());

    let mut s = code.to_string();
    s = RE_ELSE_ENDIF.replace_all(&s, "#endif").to_string();
    s = RE_IF_ELSE.replace_all(&s, "#ifndef $1\n").to_string();
    s = RE_IFNDEF_ELSE.replace_all(&s, "#ifdef $1\n").to_string();
    s = RE_EMPTY_IF.replace_all(&s, "").to_string();

    if restore_bgfx_macros {
        s = RE_GL_FRAG_COLOR.replace_all(&s, "gl_FragColor").to_string();
        s = RE_GL_FRAG_DATA
            .replace_all(&s, "gl_FragData[$1]")
            .to_string();
        s = RE_TEXTURE_2D.replace_all(&s, "texture2D(").to_string();
    }

    s = RE_MULTI_NEWLINE.replace_all(&s, "\n\n").to_string();
    s.trim().to_string()
}
