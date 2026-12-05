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

/// A path from a Windows-made backup (`{APPDATA}\Game`) -> the same folder inside a Proton prefix
/// (`drive_c` = `.../compatdata/<id>/pfx/drive_c`). `None` for anything that isn't a Windows user folder.
pub fn in_prefix(source: &str, drive_c: &Path) -> Option<PathBuf> {
    let (tok, tail) = source.strip_prefix('{')?.split_once('}')?;
    let u = drive_c.join("users").join("steamuser");
    let base = match tok {
        "APPDATA" => u.join("AppData").join("Roaming"),
        "LOCALAPPDATA" => u.join("AppData").join("Local"),
        "LOCALLOW" => u.join("AppData").join("LocalLow"),
        // older Proton: "My Documents"
        "DOCUMENTS" if !u.join("Documents").exists() && u.join("My Documents").exists() => u.join("My Documents"),
        "DOCUMENTS" => u.join("Documents"),
        "SAVEDGAMES" => u.join("Saved Games"),
        "HOME" => u,
        "PUBLIC" => drive_c.join("users").join("Public"),
        "PROGRAMDATA" => drive_c.join("ProgramData"),
        _ => return None,
    };
    Some(tail.split(['\\', '/']).filter(|s| !s.is_empty()).fold(base, |p, s| p.join(s)))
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

#[cfg(test)]
mod tests {
    #[test]
    fn windows_folders_go_inside_the_proton_prefix() {
        let c = std::path::Path::new("pfx").join("drive_c");
        let u = c.join("users").join("steamuser");
        let p = |s| super::in_prefix(s, &c);
        assert_eq!(p(r"{APPDATA}\Konami\SH2"), Some(u.join("AppData").join("Roaming").join("Konami").join("SH2")));
        assert_eq!(p(r"{LOCALLOW}\Team Cherry\Hollow Knight"), Some(u.join("AppData").join("LocalLow").join("Team Cherry").join("Hollow Knight")));
        assert_eq!(p(r"{SAVEDGAMES}\CD Projekt Red"), Some(u.join("Saved Games").join("CD Projekt Red")));
        assert_eq!(p(r"{PROGRAMDATA}\X"), Some(c.join("ProgramData").join("X")));
        assert_eq!(p(r"{STEAM}\userdata\1\2\remote"), None); // Steam's own folder works as it is
        assert_eq!(p(r"D:\Games\X"), None);
    }
}
