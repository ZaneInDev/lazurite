use once_cell::sync::Lazy;
use regex::Regex;

pub fn pre_process_code(code: &str, remove_comments: bool, remove_versions: bool) -> String {
    static RE_COMMENTS: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?s)(//.*?$|/\*.*?\*/)").unwrap());
    static RE_VERSION: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^\s*#\s*version\s+.*$").unwrap());
    static RE_EXT: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"(?m)^\s*#\s*extension\s+.*$").unwrap());
    static RE_MULTI_NEWLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());
    static RE_TRAILING_WS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)[ \t]+$").unwrap());

    let mut s = code.replace("\r\n", "\n").replace('\r', "\n");
    if remove_comments {
        s = RE_COMMENTS.replace_all(&s, "").to_string();
    }
    if remove_versions {
        s = RE_VERSION.replace_all(&s, "").to_string();
        s = RE_EXT.replace_all(&s, "").to_string();
    }
    s = RE_TRAILING_WS.replace_all(&s, "").to_string();
    s = RE_MULTI_NEWLINE.replace_all(&s, "\n\n").to_string();
    s.trim().to_string()
}
