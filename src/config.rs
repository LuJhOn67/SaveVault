use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

use crate::paths;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Game {
    pub name: String,
    /// Folder or single file holding the saves, tokenized (see paths.rs). Empty for database games.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Save locations come from the game database, found fresh at every backup.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub db: bool,
    /// The game's program (or its folder), tokenized, for knowing when it runs.
    /// Database games don't need it: their install folder is found on its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exe: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Config {
    /// Where backups go. Empty = Documents\SaveVault Backups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_dir: Option<String>,
    /// Keep only the newest N backups per game after each backup. 0 = keep all.
    #[serde(default)]
    pub keep: usize,
    /// Automatic backup every N hours through Windows Task Scheduler. 0 = off.
    #[serde(default)]
    pub auto_hours: u32,
    /// Full zip per backup instead of snapshots that only store changed files.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain_zips: bool,
    /// Back up a game right after it closes (the helper next to the clock does this).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watch: bool,
    /// Window language: "en" or "ar". Empty = English.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lang: String,
    /// Extra folders where games are installed (Steam/Epic/GOG are found automatically).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roots: Vec<String>,
    #[serde(default)]
    pub games: Vec<Game>,
    #[serde(skip)]
    pub file: PathBuf,
}

impl Config {
    /// A `savevault.toml` next to the exe means portable mode (e.g. on a USB stick).
    pub fn location() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let p = dir.join("savevault.toml");
                if p.exists() {
                    return p;
                }
            }
        }
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("SaveVault")
            .join("config.toml")
    }

    pub fn load() -> Result<Config> {
        let file = Self::location();
        let mut cfg: Config = if file.exists() {
            let text = fs::read_to_string(&file)
                .with_context(|| format!("can't read {}", file.display()))?;
            toml::from_str(&text).with_context(|| format!("{} is broken", file.display()))?
        } else {
            Config::default()
        };
        cfg.file = file;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self)?;
        let tmp = self.file.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &self.file)
            .with_context(|| format!("can't write {}", self.file.display()))?;
        Ok(())
    }

    pub fn backup_root(&self) -> PathBuf {
        match &self.backup_dir {
            Some(d) if !d.trim().is_empty() => paths::expand(d),
            _ => dirs::document_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("SaveVault Backups"),
        }
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        let n = name.trim().to_lowercase();
        self.games.iter().position(|g| g.name.to_lowercase() == n)
    }

    pub fn find(&self, name: &str) -> Option<&Game> {
        self.index_of(name).map(|i| &self.games[i])
    }
}
