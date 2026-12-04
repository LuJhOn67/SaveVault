//! Windows registry: some games keep saves there, and it tells us where Steam and GOG install games.
//! Other systems have no registry: nothing to back up there, and Steam is found in its usual folder.

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use anyhow::{bail, Context, Result};
    use std::{
        path::PathBuf,
        process::{Command, Stdio},
        sync::atomic::{AtomicU32, Ordering},
    };
    use winreg::{enums::*, RegKey};

    fn split(key: &str) -> Option<(RegKey, String)> {
        let k = key.replace('/', "\\");
        let k = k.trim_matches('\\');
        let (hive, rest) = k.split_once('\\')?;
        let h = match hive.to_uppercase().as_str() {
            "HKEY_CURRENT_USER" | "HKCU" => HKEY_CURRENT_USER,
            "HKEY_LOCAL_MACHINE" | "HKLM" => HKEY_LOCAL_MACHINE,
            _ => return None,
        };
        Some((RegKey::predef(h), rest.to_string()))
    }

    pub fn exists(key: &str) -> bool {
        split(key).is_some_and(|(h, rest)| h.open_subkey_with_flags(rest, KEY_READ).is_ok())
    }

    fn temp_file() -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "savevault-{}-{}.reg",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn reg(args: &[&str]) -> Result<bool> {
        Ok(Command::new("reg")
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .context("couldn't run reg.exe")?
            .success())
    }

    /// The key as a .reg file.
    pub fn export(key: &str) -> Result<Vec<u8>> {
        let tmp = temp_file();
        let ok = reg(&["export", &key.replace('/', "\\"), &tmp.to_string_lossy(), "/y"])?;
        let data = std::fs::read(&tmp);
        let _ = std::fs::remove_file(&tmp);
        if !ok {
            bail!("couldn't export registry key {key}");
        }
        Ok(data?)
    }

    pub fn import(data: &[u8]) -> Result<()> {
        let tmp = temp_file();
        std::fs::write(&tmp, data)?;
        let ok = reg(&["import", &tmp.to_string_lossy()]);
        let _ = std::fs::remove_file(&tmp);
        if !ok? {
            bail!("reg import failed (keys under HKEY_LOCAL_MACHINE need SaveVault run as admin)");
        }
        Ok(())
    }

    pub fn steam_dir() -> Option<PathBuf> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(p) = hkcu.open_subkey("Software\\Valve\\Steam").and_then(|k| k.get_value::<String, _>("SteamPath")) {
            let p = PathBuf::from(p.replace('/', "\\"));
            if p.is_dir() {
                return Some(p);
            }
        }
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok(p) = hklm
            .open_subkey("SOFTWARE\\WOW6432Node\\Valve\\Steam")
            .and_then(|k| k.get_value::<String, _>("InstallPath"))
        {
            let p = PathBuf::from(p);
            if p.is_dir() {
                return Some(p);
            }
        }
        let p = PathBuf::from(r"C:\Program Files (x86)\Steam");
        p.is_dir().then_some(p)
    }

    pub fn gog_install_dirs() -> Vec<PathBuf> {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let Ok(games) = hklm.open_subkey("SOFTWARE\\WOW6432Node\\GOG.com\\Games") else { return vec![] };
        games
            .enum_keys()
            .flatten()
            .filter_map(|id| games.open_subkey(id).ok()?.get_value::<String, _>("path").ok())
            .map(PathBuf::from)
            .collect()
    }
}

#[cfg(not(windows))]
pub use other::*;

#[cfg(not(windows))]
mod other {
    use anyhow::{bail, Result};
    use std::path::PathBuf;

    pub fn exists(_key: &str) -> bool {
        false
    }

    pub fn export(key: &str) -> Result<Vec<u8>> {
        bail!("registry key {key}: only on Windows")
    }

    pub fn import(_data: &[u8]) -> Result<()> {
        bail!("registry saves can only be restored on Windows")
    }

    pub fn steam_dir() -> Option<PathBuf> {
        let home = dirs::home_dir()?;
        [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/data/Steam"]
            .iter()
            .map(|p| home.join(p))
            .find(|p| p.is_dir())
    }

    pub fn gog_install_dirs() -> Vec<PathBuf> {
        vec![]
    }
}
