//! Cloud copies. The second copy can go to a cloud app's synced folder (Google Drive, OneDrive,
//! Dropbox... found by `folders`), or to any cloud rclone knows through a remote like
//! "gdrive:SaveVault": the copies are made in a local folder first, then rclone uploads them.

use crate::config::Config;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Cloud apps' synced folders on this PC: (app, folder).
pub fn folders() -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = vec![];
    let home = dirs::home_dir().unwrap_or_default();
    let mut add = |app: &str, p: PathBuf| {
        if p.is_dir() && !out.iter().any(|(_, q)| *q == p) {
            out.push((app.to_string(), p));
        }
    };
    // Dropbox writes where its folders are to info.json.
    let infos = [dirs::config_dir(), dirs::data_local_dir()].into_iter().flatten().map(|d| d.join("Dropbox/info.json"));
    for info in infos.chain([home.join(".dropbox/info.json")]) {
        if let Some(v) = std::fs::read(&info).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
            for (kind, app) in [("personal", "Dropbox"), ("business", "Dropbox (work)")] {
                if let Some(p) = v[kind]["path"].as_str() {
                    add(app, PathBuf::from(p));
                }
            }
        }
    }
    #[cfg(windows)]
    {
        for (var, app) in [("OneDriveConsumer", "OneDrive"), ("OneDrive", "OneDrive"), ("OneDriveCommercial", "OneDrive (work)")] {
            if let Some(p) = std::env::var_os(var) {
                add(app, PathBuf::from(p));
            }
        }
        // Google Drive for desktop shows up as a drive (G: by default) holding "My Drive".
        for c in b'D'..=b'Z' {
            add("Google Drive", PathBuf::from(format!("{}:\\My Drive", c as char)));
        }
        add("Google Drive", home.join("My Drive"));
        add("iCloud Drive", home.join("iCloudDrive"));
    }
    for (dir, app) in [("Dropbox", "Dropbox"), ("OneDrive", "OneDrive"), ("Nextcloud", "Nextcloud"), ("Box", "Box"), ("pCloudDrive", "pCloud")] {
        add(app, home.join(dir));
    }
    out
}

/// "gdrive:SaveVault" is an rclone remote; "D:\x", "/home/x" and "{HOME}/x" are folders.
pub fn is_remote(s: &str) -> bool {
    s.split_once(':').is_some_and(|(name, _)| name.len() > 1 && !name.contains(['/', '\\', '{']))
}

/// The remote folder copies go to: a bare "gdrive:" gets a SaveVault folder, so a sync never
/// touches the rest of the drive.
pub fn target(remote: &str) -> String {
    let r = remote.trim().trim_end_matches(['/', '\\']);
    if r.ends_with(':') {
        format!("{r}SaveVault")
    } else {
        r.to_string()
    }
}

/// Where copies wait to be uploaded when the second copy goes to an rclone remote.
pub fn staging(cfg: &Config) -> PathBuf {
    cfg.file.with_file_name("cloud copies")
}

fn hidden(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c
}

/// rclone's program: next to SaveVault, where winget puts it (a window opened before the install
/// still has the old PATH), or on the PATH.
pub fn rclone() -> Option<PathBuf> {
    let name = if cfg!(windows) { "rclone.exe" } else { "rclone" };
    let mut tries: Vec<PathBuf> = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).into_iter().collect();
    if let Some(d) = dirs::data_local_dir() {
        tries.push(d.join("Microsoft/WinGet/Links").join(name));
    }
    tries.push(PathBuf::from(name));
    tries.into_iter().find(|p| hidden(p).arg("version").output().is_ok_and(|o| o.status.success()))
}

/// rclone remotes set up on this PC, e.g. "gdrive:".
pub fn remotes() -> Vec<String> {
    let Some(exe) = rclone() else { return vec![] };
    let out = hidden(&exe).arg("listremotes").output().map(|o| o.stdout).unwrap_or_default();
    String::from_utf8_lossy(&out).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// Makes the remote "savevault-gdrive:" for Google Drive. rclone opens the browser to sign in and
/// waits for it (up to 5 minutes). It only sees the files it uploads itself (drive.file).
pub fn connect_google_drive() -> Result<String> {
    let exe = rclone().context("rclone isn't installed")?;
    let mut child = hidden(&exe).args(["config", "create", "savevault-gdrive", "drive", "scope=drive.file"]).spawn()?;
    for _ in 0..600 {
        if let Some(s) = child.try_wait()? {
            if !s.success() {
                bail!("Google Drive sign-in didn't finish");
            }
            return Ok("savevault-gdrive:".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let _ = child.kill();
    bail!("Google Drive sign-in took too long (5 minutes)")
}

fn run(exe: &Path, args: &[&str]) -> Result<String> {
    let out = hidden(exe).args(args).output()?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        bail!("rclone {}: {}", args[0], why.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("unknown error"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Uploads these games' copies when the second copy is an rclone remote (does nothing otherwise).
/// Copy, never sync: on a new PC the local folder starts empty and a sync would wipe the cloud's
/// copies. Old copies there go only past the newest `keep`.
pub fn push(cfg: &Config, games: &[&str]) -> Result<()> {
    let Some(remote) = cfg.mirror_dir.as_deref().filter(|d| is_remote(d)) else { return Ok(()) };
    let exe = rclone().context("rclone isn't installed, so the copies stay in the local folder")?;
    let stage = staging(cfg);
    for g in games {
        let dir = crate::vault::game_dir(&stage, g);
        let Some(name) = dir.file_name().filter(|_| dir.is_dir()) else { continue };
        let to = format!("{}/{}", target(remote), name.to_string_lossy());
        run(&exe, &["copy", &dir.to_string_lossy(), &to])?;
        if cfg.keep > 0 {
            let list = run(&exe, &["lsf", "--files-only", &to])?;
            for old in too_old(&list, cfg.keep) {
                run(&exe, &["deletefile", &format!("{to}/{old}")])?;
            }
        }
    }
    Ok(())
}

/// The copies past the newest `keep`. Names carry the time, so name order is age order.
fn too_old(list: &str, keep: usize) -> Vec<&str> {
    let mut zips: Vec<&str> = list.lines().map(str::trim).filter(|l| l.ends_with(".zip")).collect();
    zips.sort_unstable();
    zips.truncate(zips.len().saturating_sub(keep));
    zips
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_remotes_from_folders() {
        for r in ["gdrive:", "gdrive:SaveVault", "my mega:Backups/Games"] {
            assert!(is_remote(r), "{r}");
        }
        for f in ["D:\\SaveVault", "C:/x", "/home/me/x", "{HOME}/Dropbox", "relative\\a:b", ""] {
            assert!(!is_remote(f), "{f}");
        }
        assert_eq!(target("gdrive:"), "gdrive:SaveVault");
        assert_eq!(target("gdrive:Games/"), "gdrive:Games");
    }

    #[test]
    fn only_copies_past_keep_go() {
        let list = "G_2026-12-10_19-49-49_2.zip\nG_2026-12-09_08-00-00.zip\nnotes.txt\nG_2026-12-10_19-49-49.zip\n";
        assert_eq!(too_old(list, 2), vec!["G_2026-12-09_08-00-00.zip"]);
        assert!(too_old(list, 5).is_empty());
    }
}
