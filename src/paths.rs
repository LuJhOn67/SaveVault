//! Save paths are stored with tokens like `{APPDATA}` instead of `C:\Users\Name\AppData\Roaming`,
//! so a backup made on one PC (or one Windows user) restores to the right place on another.

use std::path::{Path, PathBuf};

fn roots() -> &'static [(&'static str, PathBuf)] {
    static ROOTS: std::sync::OnceLock<Vec<(&'static str, PathBuf)>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(build_roots)
}

fn build_roots() -> Vec<(&'static str, PathBuf)> {
    let home = dirs::home_dir();
    let mut v = Vec::new();
    if let Some(p) = crate::registry::steam_dir() {
        v.push(("STEAM", p));
    }
    for (tok, var) in [("PROGRAMDATA", "PROGRAMDATA"), ("PUBLIC", "PUBLIC")] {
        if let Some(p) = std::env::var_os(var) {
            v.push((tok, PathBuf::from(p)));
        }
    }
    if let Some(p) = dirs::data_local_dir() {
        v.push(("LOCALAPPDATA", p));
    }
    if let Some(p) = dirs::data_dir() {
        v.push(("APPDATA", p));
    }
    if let Some(h) = &home {
        v.push(("LOCALLOW", h.join("AppData").join("LocalLow")));
        v.push(("SAVEDGAMES", h.join("Saved Games")));
    }
    if let Some(p) = dirs::document_dir() {
        v.push(("DOCUMENTS", p));
    }
    if let Some(h) = home {
        v.push(("HOME", h));
    }
    // Longest first, so `{LOCALLOW}` wins over `{HOME}`.
    v.sort_by_key(|(_, p)| std::cmp::Reverse(p.as_os_str().len()));
    v
}

pub fn root(token: &str) -> Option<PathBuf> {
    roots().iter().find(|(t, _)| *t == token).map(|(_, p)| p.clone())
}

/// Both separators become this system's, so `{APPDATA}\X` from Windows works on Linux too.
fn norm(s: &str) -> String {
    let sep = std::path::MAIN_SEPARATOR;
    s.replace(['/', '\\'], &sep.to_string()).trim_end_matches(sep).to_string()
}

/// `C:\Users\Me\AppData\Roaming\Game` -> `{APPDATA}\Game`
pub fn tokenize(p: &Path) -> String {
    let s = norm(&p.to_string_lossy());
    for (tok, root) in roots().iter() {
        let r = norm(&root.to_string_lossy());
        if r.is_empty() || s.len() < r.len() || !s.is_char_boundary(r.len()) {
            continue;
        }
        let (head, tail) = s.split_at(r.len());
        if head.to_lowercase() == r.to_lowercase() && (tail.is_empty() || tail.starts_with(std::path::MAIN_SEPARATOR)) {
            return format!("{{{tok}}}{tail}");
        }
    }
    s
}

/// `{APPDATA}\Game` or `%APPDATA%\Game` -> real path on this PC.
pub fn expand(s: &str) -> PathBuf {
    let mut s = clean(s);
    if let Some(rest) = s.strip_prefix('{') {
        if let Some(end) = rest.find('}') {
            if let Some(root) = root(&rest[..end]) {
                s = format!("{}{}", root.display(), &rest[end + 1..]);
            }
        }
    }
    // %VAR% environment variables
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(a) = rest.find('%') {
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) if b > 0 => match std::env::var(&after[..b]) {
                Ok(val) => {
                    out.push_str(&rest[..a]);
                    out.push_str(&val);
                    rest = &after[b + 1..];
                }
                Err(_) => {
                    out.push_str(&rest[..a + 1]);
                    rest = after;
                }
            },
            _ => {
                out.push_str(&rest[..a + 1]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    if !cfg!(windows) {
        out = norm(&out);
    }
    if let Some(r) = out.strip_prefix("~") {
        if let Some(h) = dirs::home_dir() {
            return PathBuf::from(format!("{}{}", h.display(), r));
        }
    }
    PathBuf::from(out)
}

/// Trim spaces and the quotes Windows adds when you drag a folder into the console.
pub fn clean(s: &str) -> String {
    s.trim().trim_matches('"').trim().to_string()
}
