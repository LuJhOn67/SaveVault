//! Looks in the usual places games keep saves and lists folders that look like saves.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use walkdir::WalkDir;

use crate::paths;

pub struct Candidate {
    pub label: String,
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub files: u64,
    pub bytes: u64,
}

const SKIP: &[&str] = &[
    "microsoft", "packages", "temp", "google", "mozilla", "nvidia", "nvidia corporation", "amd", "intel",
    "adobe", "discord", "spotify", "code", "npm", "pip", "steam", "epicgameslauncher", "electron",
    "crashdumps", "crashreportclient", "d3dscache", "programs", "comms", "connecteddevicesplatform", "unity", "my games",
    "saved games", "my music", "my pictures", "my videos", "visual studio", "powershell", "windowspowershell",
];

fn children(p: &Path) -> Vec<PathBuf> {
    fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect()
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn skipped(p: &Path) -> bool {
    let n = name(p).to_lowercase();
    n.starts_with('.') || SKIP.contains(&n.as_str())
}

/// A direct subfolder whose name says "save".
fn save_subdir(p: &Path) -> Option<PathBuf> {
    children(p).into_iter().find(|c| {
        let n = name(c).to_lowercase();
        n.contains("save") || n == "profiles" || n == "userdata"
    })
}

pub fn scan() -> Vec<Candidate> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();

    if let Some(docs) = paths::root("DOCUMENTS") {
        for c in children(&docs.join("My Games")) {
            found.push((format!("My Games: {}", name(&c)), c));
        }
        for c in children(&docs).into_iter().filter(|c| !skipped(c)) {
            if let Some(s) = save_subdir(&c) {
                found.push((format!("Documents: {}", name(&c)), s));
            }
        }
    }
    if let Some(sg) = paths::root("SAVEDGAMES") {
        for c in children(&sg) {
            found.push((format!("Saved Games: {}", name(&c)), c));
        }
    }
    if let Some(ll) = paths::root("LOCALLOW") {
        for publisher in children(&ll).into_iter().filter(|c| !skipped(c)) {
            for game in children(&publisher) {
                found.push((format!("{} / {}", name(&publisher), name(&game)), game));
            }
        }
    }
    if let Some(local) = paths::root("LOCALAPPDATA") {
        for c in children(&local).into_iter().filter(|c| !skipped(c)) {
            let unreal = c.join("Saved").join("SaveGames");
            if unreal.is_dir() {
                found.push((format!("{} (Unreal)", name(&c)), unreal));
            } else if let Some(s) = save_subdir(&c) {
                found.push((format!("Local: {}", name(&c)), s));
            }
        }
    }
    if let Some(roaming) = paths::root("APPDATA") {
        for c in children(&roaming).into_iter().filter(|c| !skipped(c)) {
            if let Some(s) = save_subdir(&c) {
                found.push((format!("Roaming: {}", name(&c)), s));
            }
        }
    }

    let mut seen = HashSet::new();
    let mut out: Vec<Candidate> = found
        .into_iter()
        .filter(|(_, p)| seen.insert(p.to_string_lossy().to_lowercase()))
        .filter_map(|(label, path)| {
            let (files, bytes, modified) = stats(&path);
            (files > 0).then_some(Candidate { label, path, modified, files, bytes })
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

pub fn stats(p: &Path) -> (u64, u64, Option<SystemTime>) {
    let (mut files, mut bytes, mut newest) = (0, 0, None::<SystemTime>);
    for e in WalkDir::new(p).max_depth(8).into_iter().flatten().take(20_000) {
        if !e.file_type().is_file() {
            continue;
        }
        if let Ok(m) = e.metadata() {
            files += 1;
            bytes += m.len();
            if let Ok(t) = m.modified() {
                newest = Some(newest.map_or(t, |n| n.max(t)));
            }
        }
    }
    (files, bytes, newest)
}

pub fn fmt_time(t: Option<SystemTime>) -> String {
    t.map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "-".into())
}
