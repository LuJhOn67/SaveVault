//! Online-only games (CS2, Dota 2, Apex...) keep their progress on servers, so there's nothing
//! to back up. They're hidden from "Find my installed games" and get a red tag elsewhere.
//! A Steam game is online-only when its store page has "Multi-player" but not "Single-player".
//! Answers are cached in online.json next to the config.

use std::{
    collections::HashMap,
    process::Command,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::config::Config;

/// Big online games, also for ones without a Steam id in the database.
const KNOWN: &[&str] = &[
    "fortnite", "valorant", "league of legends", "counter-strike 2", "counter-strike: global offensive", "dota 2",
    "apex legends", "overwatch", "overwatch 2", "rocket league", "pubg: battlegrounds", "playerunknown's battlegrounds",
    "call of duty: warzone", "world of warcraft", "destiny 2", "tom clancy's rainbow six siege", "rainbow six siege",
    "team fortress 2", "warframe", "path of exile", "path of exile 2", "lost ark", "new world", "the finals",
    "marvel rivals", "deadlock", "naraka: bladepoint", "war thunder", "world of tanks", "smite", "paladins",
    "dead by daylight", "rust", "escape from tarkov", "hunt: showdown", "hunt: showdown 1896", "xdefiant",
    "the elder scrolls online", "final fantasy xiv online", "guild wars 2", "black desert", "albion online",
    "genshin impact", "honkai: star rail", "wuthering waves", "zenless zone zero", "minecraft dungeons online",
];

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    /// Steam app id -> online-only?
    #[serde(default)]
    apps: HashMap<u64, bool>,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn path() -> std::path::PathBuf {
    Config::location().with_file_name("online.json")
}

fn with_cache<R>(f: impl FnOnce(&mut Cache) -> R) -> R {
    let mut g = CACHE.lock().unwrap();
    if g.is_none() {
        let c = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        *g = Some(c);
    }
    f(g.as_mut().unwrap())
}

fn save() {
    let text = with_cache(|c| serde_json::to_string(c).unwrap_or_default());
    let p = path();
    let tmp = p.with_extension("json.part");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

/// Known online-only (by name or by the cached Steam answer). `None` = don't know yet.
pub fn online_only(name: &str, steam: Option<u64>) -> Option<bool> {
    if KNOWN.contains(&name.trim().to_lowercase().as_str()) {
        return Some(true);
    }
    let id = steam?;
    with_cache(|c| c.apps.get(&id).copied())
}

/// The newest SaveVault release on GitHub, if it's newer than this program: (tag, page URL).
pub fn newer_release() -> Option<(String, String)> {
    let mut cmd = Command::new(crate::CURL);
    cmd.args(["-fsSL", "--max-time", "10", "https://api.github.com/repos/LuJhOn67/SaveVault/releases/latest"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let out = cmd.output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let tag = v["tag_name"].as_str()?.to_string();
    let url = v["html_url"].as_str()?.to_string();
    is_newer(&tag, env!("CARGO_PKG_VERSION")).then_some((tag, url))
}

/// "v1.2" vs "1.1.0": compares the numbers, missing ones count as 0.
fn is_newer(tag: &str, current: &str) -> bool {
    let nums = |s: &str| -> Vec<u32> { s.trim_start_matches(['v', 'V']).split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (a, b) = (nums(tag), nums(current));
    let n = a.len().max(b.len());
    let at = |v: &Vec<u32>, i: usize| v.get(i).copied().unwrap_or(0);
    (0..n).map(|i| (at(&a, i), at(&b, i))).find(|(x, y)| x != y).is_some_and(|(x, y)| x > y)
}

#[cfg(test)]
mod tests {
    #[test]
    fn release_tags_compare_by_number() {
        assert!(super::is_newer("v1.2", "1.1.0"));
        assert!(super::is_newer("v1.10", "1.9.0"));
        assert!(!super::is_newer("v1.1", "1.1.0"));
        assert!(!super::is_newer("v1", "1.1.0"));
    }
}

fn ask_steam(id: u64) -> Option<bool> {
    let mut cmd = Command::new(crate::CURL);
    cmd.args(["-fsSL", "--max-time", "15"])
        .arg(format!("https://store.steampowered.com/api/appdetails?appids={id}&filters=categories"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let entry = v.get(id.to_string())?;
    if entry.get("success")?.as_bool() != Some(true) {
        return Some(false); // not on the store anymore: treat as a normal game
    }
    let cats: Vec<u64> = entry
        .get("data")
        .and_then(|d| d.get("categories"))
        .and_then(|c| c.as_array())
        .map(|a| a.iter().filter_map(|c| c.get("id").and_then(|i| i.as_u64())).collect())
        .unwrap_or_default();
    // 1 = Multi-player, 2 = Single-player
    Some(!cats.is_empty() && cats.contains(&1) && !cats.contains(&2))
}

/// Asks Steam about the games we don't know yet (a few at a time), and remembers the answers.
pub fn check(ids: &[u64]) {
    let mut todo: Vec<u64> = with_cache(|c| ids.iter().copied().filter(|id| !c.apps.contains_key(id)).collect());
    todo.sort_unstable();
    todo.dedup();
    if todo.is_empty() {
        return;
    }
    for chunk in todo.chunks(6) {
        let answers: Vec<(u64, Option<bool>)> = std::thread::scope(|s| {
            let hs: Vec<_> = chunk.iter().map(|&id| s.spawn(move || (id, ask_steam(id)))).collect();
            hs.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        with_cache(|c| {
            for (id, a) in answers {
                if let Some(a) = a {
                    c.apps.insert(id, a);
                }
            }
        });
    }
    save();
}
