//! The game database: where thousands of games keep their saves on Windows.
//! Source: the Ludusavi manifest (https://github.com/mtkennerly/ludusavi-manifest), built from
//! PCGamingWiki. It's downloaded on first use and turned into a small JSON file.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashSet}, fs, path::PathBuf, process::Command};

use crate::config::Config;

pub const URL: &str = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DbGame {
    pub name: String,
    /// Path templates like `<winAppData>/Konami/*.sav`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Registry keys like `HKEY_CURRENT_USER/Software/Game`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registry: Vec<String>,
    /// Folder names the game installs into (for `<base>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install_dirs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam: Option<u64>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Db {
    pub updated: String,
    pub games: Vec<DbGame>,
    /// (alias, real name)
    #[serde(default)]
    pub aliases: Vec<(String, String)>,
}

// ---- the raw manifest format (only the parts we use)

#[derive(Deserialize)]
struct RawGame {
    #[serde(default)]
    files: BTreeMap<String, Option<RawEntry>>,
    #[serde(default)]
    registry: BTreeMap<String, Option<RawEntry>>,
    #[serde(default, rename = "installDir")]
    install_dir: BTreeMap<String, serde::de::IgnoredAny>,
    #[serde(default)]
    steam: Option<RawSteam>,
    #[serde(default)]
    alias: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawEntry {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<RawWhen>,
}

#[derive(Deserialize)]
struct RawWhen {
    #[serde(default)]
    os: Option<String>,
}

#[derive(Deserialize)]
struct RawSteam {
    #[serde(default)]
    id: Option<u64>,
}

fn wanted(e: &Option<RawEntry>) -> bool {
    let Some(e) = e else { return true };
    // On Linux, Windows games run through Proton, so their Windows paths count too.
    let os_ok = |o: &str| o == "windows" || (cfg!(target_os = "linux") && o == "linux");
    let here = e.when.is_empty() || e.when.iter().any(|w| w.os.as_deref().is_none_or(os_ok));
    let useful = e.tags.is_empty() || e.tags.iter().any(|t| t == "save" || t == "config");
    here && useful
}

/// Linux-only paths (`<xdg...>`, hidden folders in home) are dropped on Windows.
pub(crate) fn here(p: &str) -> bool {
    cfg!(target_os = "linux") || (!p.contains("<xdg") && !p.starts_with("<home>/."))
}

pub fn parse_manifest(text: &str) -> Result<Db> {
    let raw: BTreeMap<String, RawGame> = serde_yaml::from_str(text).context("the game database file is broken")?;
    let mut db = Db { updated: chrono::Local::now().to_rfc3339(), ..Default::default() };
    for (name, g) in raw {
        if let Some(target) = g.alias {
            db.aliases.push((name, target));
            continue;
        }
        let steam = g.steam.and_then(|s| s.id);
        let mut files: Vec<String> = g
            .files
            .iter()
            .filter(|(p, e)| wanted(e) && here(p))
            .map(|(p, _)| p.clone())
            .collect();
        let registry: Vec<String> = g.registry.iter().filter(|(_, e)| wanted(e)).map(|(k, _)| k.clone()).collect();
        if files.is_empty() && registry.is_empty() {
            // No known save folder: Steam keeps a local copy of the game's cloud saves here, if it has any.
            let Some(id) = steam else { continue };
            files.push(format!("<root>/userdata/<storeUserId>/{id}/remote"));
        }
        db.games.push(DbGame {
            name,
            files,
            registry,
            install_dirs: g.install_dir.into_keys().collect(),
            steam,
        });
    }
    Ok(db)
}

#[cfg(test)]
mod tests {
    #[test]
    fn steam_game_without_paths_gets_cloud_folder() {
        let db = super::parse_manifest("A:\n  steam:\n    id: 42\nB:\n  files:\n    <winAppData>/B/save: {}\n  steam:\n    id: 7\nC: {}\n").unwrap();
        let files: Vec<_> = db.games.iter().map(|g| (g.name.as_str(), g.files.clone())).collect();
        assert_eq!(files, [("A", vec!["<root>/userdata/<storeUserId>/42/remote".to_string()]), ("B", vec!["<winAppData>/B/save".to_string()])]);
    }

    #[test]
    fn search_finds_other_names_once() {
        let game = |n: &str| super::DbGame { name: n.into(), files: vec![], registry: vec![], install_dirs: vec![], steam: None };
        let db = super::Db {
            games: vec![game("Resident Evil"), game("Resident Evil 2"), game("Biohazard Rebirth")],
            aliases: vec![("Biohazard".into(), "Resident Evil".into()), ("Bio Hazard".into(), "Resident Evil".into())],
            ..Default::default()
        };
        let names = |q| db.search(q, 10).iter().map(|g| g.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("bio"), ["Biohazard Rebirth", "Resident Evil"], "starts-with first, then the other name, each once");
        assert_eq!(names("resident"), ["Resident Evil", "Resident Evil 2"]);
    }
}

pub fn location() -> PathBuf {
    Config::location().with_file_name("games-db.json")
}

pub fn load() -> Result<Option<Db>> {
    let p = location();
    if !p.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&p)?;
    let mut db: Db = serde_json::from_str(&text).with_context(|| format!("{} is broken, run: savevault db update", p.display()))?;
    crate::emulators::add_to(&mut db);
    crate::browsers::add_to(&mut db);
    Ok(Some(db))
}

/// Downloads the newest manifest and saves the converted database.
pub fn update() -> Result<Db> {
    let dir = location().parent().map(|p| p.to_path_buf()).unwrap_or_else(|| ".".into());
    fs::create_dir_all(&dir)?;
    let tmp = dir.join("manifest.yaml.part");
    let ok = Command::new(crate::CURL)
        .args(["-fsSL", "--retry", "2", "-o"])
        .arg(&tmp)
        .arg(URL)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = fs::remove_file(&tmp);
        bail!("couldn't download the game database (no internet?)");
    }
    let text = fs::read_to_string(&tmp);
    let _ = fs::remove_file(&tmp);
    let mut db = parse_manifest(&text?)?;
    crate::emulators::add_to(&mut db);
    crate::browsers::add_to(&mut db);
    let out = location();
    let part = out.with_extension("json.part");
    fs::write(&part, serde_json::to_string(&db)?)?;
    fs::rename(&part, &out)?;
    Ok(db)
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Db {
    /// Exact name (any case, punctuation ignored), following aliases.
    pub fn get(&self, name: &str) -> Option<&DbGame> {
        let lower = name.trim().to_lowercase();
        if let Some(g) = self.games.iter().find(|g| g.name.to_lowercase() == lower) {
            return Some(g);
        }
        let n = norm(name);
        let find = |n: &str| self.games.iter().find(|g| norm(&g.name) == n);
        find(&n).or_else(|| {
            let (_, real) = self.aliases.iter().find(|(a, _)| norm(a) == n)?;
            find(&norm(real))
        })
    }

    /// Best matches first: exact, then starts with, then contains every word.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&DbGame> {
        let q = norm(query);
        let words: Vec<String> = query.split_whitespace().map(norm).filter(|w| !w.is_empty()).collect();
        if q.is_empty() {
            return vec![];
        }
        // Games whose other name matches count as "contains". One pass: looking each up was
        // thousands of aliases x 50,000 games for a one-letter search (1.7 s).
        let by_alias: HashSet<String> = self.aliases.iter().filter(|(a, _)| norm(a).contains(&q)).map(|(_, real)| norm(real)).collect();
        let mut hits: Vec<(u8, usize, &DbGame)> = self
            .games
            .iter()
            .filter_map(|g| {
                let n = norm(&g.name);
                let score = if n == q {
                    0
                } else if n.starts_with(&q) {
                    1
                } else if n.contains(&q) || by_alias.contains(&n) {
                    2
                } else if words.iter().all(|w| n.contains(w.as_str())) {
                    3
                } else {
                    return None;
                };
                Some((score, g.name.len(), g))
            })
            .collect();
        hits.sort_by(|a, b| (a.0, a.1, &a.2.name).cmp(&(b.0, b.1, &b.2.name)));
        hits.into_iter().take(limit).map(|(_, _, g)| g).collect()
    }
}
