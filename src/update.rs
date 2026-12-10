//! Updating from inside the window (Windows). An installed copy (Setup's uninstaller sits next
//! to the program) runs the new Setup quietly and starts again; a portable copy swaps its
//! programs for the ones in the release zip. Linux keeps the link to the release page.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAMS: [&str; 2] = ["SaveVault.exe", "savevault-cli.exe"];

fn download(url: &str, to: &Path) -> Result<()> {
    let mut cmd = Command::new(crate::CURL);
    cmd.args(["-fsSL", "--max-time", "300", "-o"]).arg(to).arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    if !cmd.status()?.success() {
        bail!("couldn't download {url}");
    }
    Ok(())
}

fn asset(tag: &str, name: &str) -> String {
    format!("https://github.com/LuJhOn67/SaveVault/releases/download/{tag}/{name}")
}

/// Downloads release `tag` and puts it in place of this copy, then starts the new one.
/// When this returns Ok, the caller must quit so the files can be replaced or the new copy runs.
pub fn update_to(tag: &str) -> Result<()> {
    // The tag goes into a cmd line below.
    if !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        bail!("odd release name {tag}");
    }
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("no program folder")?.to_path_buf();
    let tmp = std::env::temp_dir();
    if dir.join("unins000.exe").exists() {
        let setup = tmp.join(format!("SaveVault-{tag}-setup.exe"));
        download(&asset(tag, &format!("SaveVault-{tag}-setup.exe")), &setup)?;
        // Setup closes SaveVault and the helper itself; once it's done, start the window again.
        let line = format!(
            "start \"\" /wait \"{}\" /SILENT /SP- /CLOSEAPPLICATIONS & start \"\" \"{}\"",
            setup.display(),
            dir.join("SaveVault.exe").display()
        );
        hidden_cmd(&line)?;
        return Ok(());
    }
    let zip_path = tmp.join(format!("SaveVault-{tag}.zip"));
    download(&asset(tag, &format!("SaveVault-{tag}.zip")), &zip_path)?;
    swap_programs(&zip_path, &dir)?;
    Command::new(dir.join("SaveVault.exe")).spawn()?;
    Ok(())
}

#[cfg(windows)]
fn hidden_cmd(line: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    Command::new("cmd").arg("/c").raw_arg(line).creation_flags(0x0800_0000).spawn()?;
    Ok(())
}

#[cfg(not(windows))]
fn hidden_cmd(_: &str) -> Result<()> {
    bail!("only on Windows")
}

/// Puts the zip's programs into `dir`. Windows can't overwrite a running program but can rename
/// it, so the old ones become `<name>-old-<time>.exe` (removed by `remove_old` next start).
fn swap_programs(zip_path: &Path, dir: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path)?).context("the downloaded zip is broken")?;
    // Unpack everything first, so a broken download changes nothing.
    let mut new: Vec<(PathBuf, PathBuf)> = vec![];
    let unpacked = PROGRAMS.iter().try_for_each(|name| -> Result<()> {
        let mut f = zip.by_name(name).with_context(|| format!("{name} isn't in the release zip"))?;
        let part = dir.join(format!("{name}.new"));
        new.push((part.clone(), dir.join(name)));
        std::io::copy(&mut f, &mut std::fs::File::create(&part)?)?;
        Ok(())
    });
    if let Err(e) = unpacked {
        for (part, _) in &new {
            let _ = std::fs::remove_file(part);
        }
        return Err(e);
    }
    let stamp = chrono::Local::now().format("%H%M%S");
    for (part, to) in new {
        if to.exists() {
            let stem = to.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            std::fs::rename(&to, dir.join(format!("{stem}-old-{stamp}.exe")))?;
        }
        std::fs::rename(&part, &to)?;
    }
    Ok(())
}

/// Deletes programs left by an earlier update (best effort: one may still be running).
pub fn remove_old() {
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if (n.starts_with("savevault-old-") || n.starts_with("savevault-cli-old-")) && n.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn swaps_programs_and_keeps_old_ones_aside() {
        let d = std::env::temp_dir().join(format!("sv-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("SaveVault.exe"), "old gui").unwrap();
        let zp = d.join("r.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        for (n, t) in [("SaveVault.exe", "new gui"), ("savevault-cli.exe", "new cli")] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        swap_programs(&zp, &d).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("SaveVault.exe")).unwrap(), "new gui");
        assert_eq!(std::fs::read_to_string(d.join("savevault-cli.exe")).unwrap(), "new cli");
        let old: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("SaveVault-old-")).collect();
        assert_eq!(old.len(), 1);

        // A zip without the programs changes nothing.
        let bad = d.join("bad.zip");
        zip::ZipWriter::new(std::fs::File::create(&bad).unwrap()).finish().unwrap();
        assert!(swap_programs(&bad, &d).is_err());
        assert_eq!(std::fs::read_to_string(d.join("SaveVault.exe")).unwrap(), "new gui");
        let _ = std::fs::remove_dir_all(&d);
    }
}
