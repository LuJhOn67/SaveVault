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
    /// Back up even though it counts as online-only (it has a single-player part too).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub backup_online: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Config {
    /// Where backups go. Empty = Documents\SaveVault Backups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_dir: Option<String>,
    /// Keep only the newest N backups per game after each backup. 0 = keep all.
    #[serde(default)]
    pub keep: usize,
    /// Delete backups older than N days after each backup (the newest one always stays). 0 = off.
    #[serde(default)]
    pub keep_days: u32,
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
    /// A second folder (USB drive, OneDrive, Google Drive...) that gets a full .zip copy of
    /// every new backup, so the saves survive if the backups drive dies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_dir: Option<String>,
    /// Password that locks the second copies, protected with this Windows account (DPAPI), hex.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mirror_key: String,
    /// Ctrl+Shift+F5 backs up the game you're playing (the helper next to the clock listens).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hotkey: bool,
    /// The window shows games as a grid of tall pictures instead of a list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grid: bool,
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
        crate::vault::set_password(cfg.password(), !cfg.mirror_key.is_empty());
        Ok(cfg)
    }

    pub fn mirror_root(&self) -> Option<PathBuf> {
        let d = self.mirror_dir.as_deref().filter(|d| !d.trim().is_empty())?;
        // An rclone remote: copies are made locally, then uploaded.
        Some(if crate::cloud::is_remote(d) { crate::cloud::staging(self) } else { paths::expand(d) })
    }

    /// The second-copy password, if one is set.
    pub fn password(&self) -> Option<String> {
        if self.mirror_key.is_empty() {
            return None;
        }
        let bytes: Vec<u8> = (0..self.mirror_key.len() / 2)
            .filter_map(|i| u8::from_str_radix(self.mirror_key.get(i * 2..i * 2 + 2)?, 16).ok())
            .collect();
        dpapi(&bytes, false).and_then(|b| String::from_utf8(b).ok())
    }

    pub fn set_password(&mut self, pw: &str) -> Result<()> {
        if pw.is_empty() {
            #[cfg(not(windows))]
            keyring_clear();
            self.mirror_key.clear();
        } else {
            let how = if cfg!(windows) { "" } else { " (needs secret-tool and a desktop keyring, e.g. GNOME Keyring or KWallet)" };
            let locked = dpapi(pw.as_bytes(), true).with_context(|| format!("couldn't protect the password{how}"))?;
            self.mirror_key = locked.iter().map(|b| format!("{b:02x}")).collect();
        }
        crate::vault::set_password(self.password(), !self.mirror_key.is_empty());
        Ok(())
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
            // No Documents folder (a bare Linux setup): the home folder, never the working folder.
            _ => dirs::document_dir()
                .or_else(dirs::home_dir)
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

/// Windows DPAPI: only this Windows account can unlock what it locked.
#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
    };
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        if protect {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
    };
    if ok == 0 || out.pbData.is_null() {
        return None;
    }
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe { LocalFree(out.pbData as _) };
    Some(v)
}

/// Linux: the password goes into the desktop keyring (Secret Service, through `secret-tool`);
/// the config only keeps a marker. Unlocking reads it back from the keyring.
#[cfg(not(windows))]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use std::{io::Write, process::{Command, Stdio}};
    if protect {
        let mut c = Command::new("secret-tool")
            .args(["store", "--label=SaveVault second copies"])
            .args(KEYRING_ATTRS)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        c.stdin.take()?.write_all(data).ok()?; // dropped here, so secret-tool sees the end
        let ok = c.wait().ok()?.success();
        *KEYRING.lock().unwrap() = None;
        return ok.then(|| b"keyring".to_vec());
    }
    // Asked once per run: settings load often, and a locked keyring would ask to unlock each time.
    KEYRING
        .lock()
        .unwrap()
        .get_or_insert_with(|| {
            let out = Command::new("secret-tool").arg("lookup").args(KEYRING_ATTRS).stderr(Stdio::null()).output().ok()?;
            (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
        })
        .clone()
}

#[cfg(not(windows))]
const KEYRING_ATTRS: [&str; 4] = ["application", "savevault", "key", "second-copy"];
/// What the keyring answered this run (`Some(None)` = nothing there).
#[cfg(not(windows))]
static KEYRING: std::sync::Mutex<Option<Option<Vec<u8>>>> = std::sync::Mutex::new(None);

/// Linux: takes the password out of the keyring.
#[cfg(not(windows))]
fn keyring_clear() {
    let _ = std::process::Command::new("secret-tool").arg("clear").args(KEYRING_ATTRS).status();
    *KEYRING.lock().unwrap() = None;
}
