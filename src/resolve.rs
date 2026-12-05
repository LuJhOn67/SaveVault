//! Turns database path templates into real files on this PC.

use glob::{glob_with, MatchOptions, Pattern};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use crate::{
    db::DbGame,
    paths, registry,
    vault::{Source, Sources},
};

/// A folder games get installed into (a Steam library, D:\Games...).
pub struct Root {
    pub path: PathBuf,
    pub steam: bool,
}

impl Root {
    pub fn games_dir(&self) -> PathBuf {
        if self.steam { self.path.join("steamapps").join("common") } else { self.path.clone() }
    }
}

pub struct Env {
    vars: Vec<(&'static str, PathBuf)>,
    pub roots: Vec<Root>,
    user: String,
    /// Folders that must never be treated as a game's save folder (AppData, Documents, libraries...).
    protected: Vec<String>,
    cache: RefCell<HashMap<PathBuf, Rc<HashSet<String>>>>,
}

const OPTS: MatchOptions = MatchOptions {
    case_sensitive: false,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};

pub fn key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn env_dir(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).map(PathBuf::from)
}

impl Env {
    pub fn new(extra_roots: &[PathBuf]) -> Env {
        let home = dirs::home_dir().unwrap_or_default();
        let mut vars = Vec::new();
        // Linux: native games use the XDG folders; Windows games get their Proton prefix per game (see `proton_vars`).
        #[cfg(not(windows))]
        for (n, p) in [("xdgData", dirs::data_dir()), ("xdgConfig", dirs::config_dir())] {
            if let Some(p) = p {
                vars.push((n, p));
            }
        }
        #[cfg(windows)]
        if let Some(p) = dirs::data_dir() {
            vars.push(("winAppData", p));
        }
        #[cfg(windows)]
        {
            if let Some(p) = dirs::data_local_dir() {
                vars.push(("winLocalAppData", p));
            }
            vars.push(("winLocalAppDataLow", home.join("AppData").join("LocalLow")));
            if let Some(p) = dirs::document_dir() {
                vars.push(("winDocuments", p));
            }
            if let Some(p) = env_dir("PUBLIC") {
                vars.push(("winPublic", p));
            }
            if let Some(p) = env_dir("PROGRAMDATA") {
                vars.push(("winProgramData", p));
            }
            if let Some(p) = env_dir("WINDIR") {
                vars.push(("winDir", p));
            }
        }
        vars.push(("home", home.clone()));

        let roots = find_roots(extra_roots);
        let mut protected: Vec<String> = vars.iter().map(|(_, p)| key(p)).collect();
        for r in &roots {
            protected.push(key(&r.path));
            protected.push(key(&r.games_dir()));
        }
        for p in [
            home.join("AppData"),
            home.join("Saved Games"),
            home.join("Documents").join("My Games"),
            home.join("AppData").join("Local").join("Packages"),
        ] {
            protected.push(key(&p));
        }
        for v in ["ProgramFiles", "ProgramFiles(x86)", "SystemDrive"] {
            if let Some(p) = env_dir(v) {
                protected.push(key(&p));
            }
        }
        Env {
            vars,
            roots,
            user: std::env::var("USERNAME").unwrap_or_default(),
            protected,
            cache: RefCell::new(HashMap::new()),
        }
    }

    /// True if `p` is one of the protected folders, or a parent of one.
    fn is_protected(&self, p: &Path) -> bool {
        let k = key(p);
        if k.len() <= 3 {
            return true; // drive root
        }
        let pre = format!("{k}\\");
        self.protected.iter().any(|q| *q == k || q.starts_with(&pre))
    }

    /// Drops the remembered folder lists, so folders made since (a game's first save) are seen.
    pub fn forget(&self) {
        self.cache.borrow_mut().clear();
    }

    fn children(&self, dir: &Path) -> Rc<HashSet<String>> {
        if let Some(c) = self.cache.borrow().get(dir) {
            return c.clone();
        }
        let set: HashSet<String> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_lowercase())
            .collect();
        let set = Rc::new(set);
        self.cache.borrow_mut().insert(dir.to_path_buf(), set.clone());
        set
    }

    /// Cheap check before globbing: the first few folders after `base` must exist.
    /// Only the first one off Windows: the glob ignores case, but a case-sensitive disk can't open
    /// `dir.join(name)` with the database's spelling.
    fn first_ok(&self, base: &Path, rest: &str) -> bool {
        let depth = if cfg!(windows) { 3 } else { 1 };
        let segs: Vec<&str> = rest.trim_start_matches(['/', '\\']).split(['/', '\\']).take(depth).collect();
        self.folders_ok(base, &segs)
    }

    fn folders_ok(&self, dir: &Path, segs: &[&str]) -> bool {
        let Some((s, more)) = segs.split_first() else { return true };
        // A lone `*` (e.g. Steam's userdata\<user>) tries each child.
        if *s == "*" && !more.is_empty() {
            return self.children(dir).iter().any(|k| self.folders_ok(&dir.join(k), more));
        }
        if s.is_empty() || s.contains(['*', '?', '[']) {
            return true;
        }
        self.children(dir).contains(&s.to_lowercase()) && self.folders_ok(&dir.join(s), more)
    }

    pub fn install_dirs(g: &DbGame) -> Vec<String> {
        if g.install_dirs.is_empty() { vec![g.name.clone()] } else { g.install_dirs.clone() }
    }

    /// Where the game is installed right now, if we can find it.
    pub fn find_install_dir(&self, g: &DbGame) -> Option<PathBuf> {
        let dirs = Self::install_dirs(g);
        self.roots.iter().find_map(|r| {
            let gd = r.games_dir();
            let kids = self.children(&gd);
            dirs.iter().find(|d| kids.contains(&d.to_lowercase())).map(|d| gd.join(d))
        })
    }

    /// Linux: a Steam game's Proton `drive_c` folder, in every library that has one.
    pub fn proton_drives(&self, id: u64) -> Vec<PathBuf> {
        self.roots
            .iter()
            .filter(|r| r.steam)
            .map(|r| r.path.join("steamapps").join("compatdata").join(id.to_string()).join("pfx").join("drive_c"))
            .filter(|c| c.is_dir())
            .collect()
    }

    /// Linux: the Windows folders inside a Steam game's Proton prefix, in every library that has one.
    fn proton_vars(&self, steam: Option<u64>) -> Vec<(&'static str, PathBuf)> {
        let mut v = Vec::new();
        let Some(id) = steam else { return v };
        if cfg!(windows) {
            return v;
        }
        for c in self.proton_drives(id) {
            let u = c.join("users").join("steamuser");
            v.extend([
                ("winAppData", u.join("AppData").join("Roaming")),
                ("winLocalAppData", u.join("AppData").join("Local")),
                ("winLocalAppDataLow", u.join("AppData").join("LocalLow")),
                ("winDocuments", u.join("Documents")),
                ("winDocuments", u.join("My Documents")), // older Proton
                ("winPublic", c.join("users").join("Public")),
                ("winProgramData", c.join("ProgramData")),
                ("winDir", c.join("windows")),
                ("home", u.clone()),
            ]);
        }
        v
    }

    /// Glob patterns for one template, each with the install folder it came from (for `<base>`).
    fn patterns(&self, template: &str, dirs: &[String], proton: &[(&'static str, PathBuf)]) -> Vec<(String, Option<PathBuf>)> {
        let t = template
            .replace("<storeUserId>", "*")
            .replace("<osUserName>", &Pattern::escape(&self.user));
        let Some(s) = t.strip_prefix('<') else { return vec![] };
        let Some(end) = s.find('>') else { return vec![] };
        let (ph, rest) = (&s[..end], &s[end + 1..]);
        let esc = |p: &Path| Pattern::escape(&p.to_string_lossy());
        let mut out = Vec::new();
        // Expand <game> (if present) into each install folder name.
        let variants: Vec<(String, Option<&String>)> = if rest.contains("<game>") {
            dirs.iter().map(|d| (rest.replace("<game>", &Pattern::escape(d)), Some(d))).collect()
        } else {
            vec![(rest.to_string(), None)]
        };
        match ph {
            "base" => {
                if rest.trim_matches(['/', '*']).is_empty() {
                    return vec![]; // the whole install folder is not a save
                }
                for r in &self.roots {
                    let gd = r.games_dir();
                    let kids = self.children(&gd);
                    for d in dirs.iter().filter(|d| kids.contains(&d.to_lowercase())) {
                        let base = gd.join(d);
                        let rest = rest.replace("<game>", &Pattern::escape(d));
                        if self.first_ok(&base, &rest) {
                            out.push((format!("{}{}", esc(&base), rest), Some(base)));
                        }
                    }
                }
            }
            "root" => {
                for r in &self.roots {
                    for (rest, d) in &variants {
                        if d.is_some_and(|d| !self.children(&r.games_dir()).contains(&d.to_lowercase())) {
                            continue;
                        }
                        if self.first_ok(&r.path, rest) {
                            out.push((format!("{}{}", esc(&r.path), rest), None));
                        }
                    }
                }
            }
            _ => {
                for (_, base) in self.vars.iter().chain(proton).filter(|(n, _)| *n == ph) {
                    for (rest, _) in &variants {
                        if self.first_ok(base, rest) {
                            out.push((format!("{}{}", esc(base), rest), None));
                        }
                    }
                }
            }
        }
        out.retain(|(p, _)| !p.contains('<'));
        out
    }

    /// Everything of this game's saves that exists on this PC.
    pub fn resolve(&self, g: &DbGame) -> Sources {
        let dirs = Self::install_dirs(g);
        let proton = self.proton_vars(g.steam);
        let mut found: Vec<Source> = Vec::new();
        for t in &g.files {
            for (pat, base) in self.patterns(t, &dirs, &proton) {
                let Ok(it) = glob_with(&pat, OPTS) else { continue };
                for p in it.flatten() {
                    let p = if cfg!(windows) { PathBuf::from(p.to_string_lossy().replace('/', "\\")) } else { p };
                    if self.is_protected(&p) || proton.iter().any(|(_, b)| key(b) == key(&p)) {
                        continue;
                    }
                    if let Some(b) = &base {
                        let (kp, kb) = (key(&p), key(b));
                        if kp == kb || kb.starts_with(&format!("{kp}\\")) {
                            continue;
                        }
                    }
                    found.push(Source { path: p, base: base.clone() });
                }
            }
        }
        // Drop duplicates and anything already inside another found folder.
        found.sort_by_key(|s| key(&s.path).len());
        let mut items: Vec<Source> = Vec::new();
        for s in found {
            let k = key(&s.path);
            let covered = items.iter().any(|o| {
                let ok = key(&o.path);
                ok == k || (o.path.is_dir() && k.starts_with(&format!("{ok}\\")))
            });
            if !covered {
                items.push(s);
            }
        }
        let registry = g
            .registry
            .iter()
            .map(|k| k.replace('/', "\\"))
            .filter(|k| !k.contains('<') && registry::exists(k))
            .collect();
        Sources { items, registry, clean: false }
    }
}

fn find_roots(extra: &[PathBuf]) -> Vec<Root> {
    let mut v: Vec<Root> = Vec::new();
    let mut add = |p: PathBuf| {
        if p.is_dir() && !v.iter().any(|r| key(&r.path) == key(&p)) {
            let steam = p.join("steamapps").is_dir();
            v.push(Root { path: p, steam });
        }
    };

    if let Some(steam) = registry::steam_dir() {
        add(steam.clone());
        if let Ok(t) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
            for line in t.lines() {
                if let Some(rest) = line.trim().strip_prefix("\"path\"") {
                    add(PathBuf::from(rest.trim().trim_matches('"').replace("\\\\", "\\")));
                }
            }
        }
    }

    // Epic: each installed game has a .item file with its install folder.
    let pd = env_dir("PROGRAMDATA").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    for e in fs::read_dir(pd.join(r"Epic\EpicGamesLauncher\Data\Manifests")).into_iter().flatten().flatten() {
        if let Ok(t) = fs::read_to_string(e.path()) {
            if let Ok(j) = serde_json::from_str::<serde_json::Value>(&t) {
                if let Some(loc) = j.get("InstallLocation").and_then(|x| x.as_str()) {
                    if let Some(parent) = Path::new(loc).parent() {
                        add(parent.to_path_buf());
                    }
                }
            }
        }
    }

    for dir in registry::gog_install_dirs() {
        if let Some(parent) = dir.parent() {
            add(parent.to_path_buf());
        }
    }

    for c in b'C'..=b'Z' {
        let drive = format!("{}:\\", c as char);
        if !Path::new(&drive).exists() {
            continue;
        }
        for sub in ["Games", "GOG Games", "Epic Games", "SteamLibrary", "Steam", r"Program Files\Epic Games", r"Program Files (x86)\Steam"] {
            add(PathBuf::from(format!("{drive}{sub}")));
        }
    }
    add(PathBuf::from(r"C:\Program Files (x86)\GOG Galaxy\Games"));
    for v in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = env_dir(v) {
            add(p);
        }
    }
    for e in extra {
        add(paths::expand(&e.to_string_lossy()));
    }
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn folder_check_follows_lone_star() {
        let t = std::env::temp_dir().join(format!("sv-folders-{}", std::process::id()));
        std::fs::create_dir_all(t.join("userdata").join("U1").join("42").join("remote")).unwrap();
        let env = super::Env::new(&[]);
        assert!(env.first_ok(&t, "/userdata/*/42/remote"));
        assert_eq!(env.first_ok(&t, "/userdata/*/43/remote"), !cfg!(windows)); // off Windows only the first folder is checked
        assert!(!env.first_ok(&t, "/nothing/*/42"));
        // A folder made after the first look shows up once the lists are forgotten.
        std::fs::create_dir_all(t.join("userdata").join("U1").join("43")).unwrap();
        env.forget();
        assert!(env.first_ok(&t, "/userdata/*/43"));
        let _ = std::fs::remove_dir_all(&t);
    }
}
