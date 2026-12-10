//! Which games are running right now, and the watcher that backs a game up after it closes.
//! A game counts as running when a program inside its install folder is running
//! (or its chosen program, for games added by folder).

use anyhow::Result;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use crate::{config::Config, paths, resolve, say, Ctx};

/// Full paths of every running program we're allowed to look at.
#[cfg(windows)]
pub fn running_exes() -> Vec<PathBuf> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            if e.th32ProcessID > 4 {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
                if !h.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
                        out.push(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])));
                    }
                    CloseHandle(h);
                }
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Linux: every program from /proc, plus the paths on its command line. A Proton game runs as
/// wine, so its `.exe` only shows up there (`/home/.../common/Game/Game.exe` or `Z:\home\...`).
#[cfg(not(windows))]
pub fn running_exes() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if !e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if let Ok(p) = std::fs::read_link(e.path().join("exe")) {
            out.push(p);
        }
        if let Ok(cmd) = std::fs::read(e.path().join("cmdline")) {
            out.extend(cmdline_paths(&cmd));
        }
    }
    out
}

/// The absolute paths in a /proc cmdline (NUL-separated); wine's `Z:\x\y` becomes `/x/y`.
#[cfg(not(windows))]
fn cmdline_paths(cmd: &[u8]) -> Vec<PathBuf> {
    cmd.split(|b| *b == 0)
        .map(String::from_utf8_lossy)
        .filter_map(|a| {
            if a.starts_with('/') {
                Some(PathBuf::from(a.as_ref()))
            } else {
                let rest = a.strip_prefix("Z:\\").or_else(|| a.strip_prefix("z:\\"))?;
                Some(PathBuf::from(format!("/{}", rest.replace('\\', "/"))))
            }
        })
        .collect()
}

#[cfg(all(test, not(windows)))]
mod tests {
    #[test]
    fn proton_game_paths_come_from_the_command_line() {
        let cmd = b"Z:\\home\\me\\.steam\\steam\\steamapps\\common\\Hollow Knight\\hollow_knight.exe\0-popupwindow\0/usr/bin/wine\0";
        let got: Vec<String> = super::cmdline_paths(cmd).iter().map(|p| p.display().to_string()).collect();
        assert_eq!(got, ["/home/me/.steam/steam/steamapps/common/Hollow Knight/hollow_knight.exe", "/usr/bin/wine"]);
    }
}

/// Folder names too general to mean "this game is running".
const TOO_BROAD: &[&str] = &[
    "windows", "microsoft", "common files", "windowsapps", "internet explorer", "steam", "steamapps", "common",
    "epic games", "gog galaxy", "program files", "program files (x86)", "programdata", "games", "nvidia corporation",
];

fn usable(dir: &Path) -> bool {
    let k = resolve::key(dir);
    let name = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    k.len() > 3 && k.matches('\\').count() >= 2 && !TOO_BROAD.contains(&name.as_str())
}

/// For each game: the folder (or exact program) that means it's running.
pub fn game_marks(cfg: &Config, ctx: &mut Ctx) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    let both = ctx.both(cfg).ok();
    for g in &cfg.games {
        if !g.exe.is_empty() {
            v.push((g.name.clone(), paths::expand(&g.exe)));
            continue;
        }
        if !g.db {
            continue;
        }
        // A browser: any program with its name (chrome.exe...), wherever it's installed.
        let browser = crate::browsers::programs(&g.name);
        if !browser.is_empty() {
            v.extend(browser.iter().map(|p| (g.name.clone(), PathBuf::from(p))));
            continue;
        }
        if let Some((db, env)) = both {
            if let Some(dir) = db.get(&g.name).and_then(|d| env.find_install_dir(d)) {
                if usable(&dir) {
                    v.push((g.name.clone(), dir));
                }
            }
        }
    }
    v
}

/// Names of the games (from `marks`) that are running now.
pub fn running_games(marks: &[(String, PathBuf)]) -> HashSet<String> {
    let exes: Vec<String> = running_exes().iter().map(|p| resolve::key(p)).collect();
    marks
        .iter()
        .filter(|(_, mark)| {
            let m = resolve::key(mark);
            let pre = format!("{m}\\");
            // A bare program name (a browser's) matches that program anywhere.
            let name = (!m.contains('\\')).then(|| format!("\\{m}"));
            exes.iter().any(|e| *e == m || e.starts_with(&pre) || name.as_ref().is_some_and(|n| e.ends_with(n.as_str())))
        })
        .map(|(n, _)| n.clone())
        .collect()
}

/// Is this one game running? (used before a restore)
pub fn is_running(cfg: &Config, ctx: &mut Ctx, game: &str) -> bool {
    let marks: Vec<(String, PathBuf)> = game_marks(cfg, ctx).into_iter().filter(|(n, _)| n.eq_ignore_ascii_case(game)).collect();
    !marks.is_empty() && !running_games(&marks).is_empty()
}

/// What the watcher tells whoever runs it (the tray helper shows these as notifications).
pub enum Event {
    Started(String),
    BackedUp(String),
    Unchanged(String),
    Failed(String, String),
}

/// How long to wait after a game closes before backing up, so it can finish writing.
const SETTLE: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_secs(4);
/// Look for newly installed or moved games this often.
const RESCAN: Duration = Duration::from_secs(10 * 60);

/// Runs forever: backs up each game a few seconds after it closes.
/// `paused` is checked every tick; `on_event` is called from this thread.
pub fn watch_loop(paused: &dyn Fn() -> bool, on_event: &dyn Fn(Event)) -> Result<()> {
    let mut cfg = Config::load()?;
    let mut cfg_time = modified(&cfg.file);
    let mut ctx = Ctx::default();
    let mut marks = game_marks(&cfg, &mut ctx);
    let mut scanned = Instant::now();
    let mut was: HashSet<String> = running_games(&marks);
    let mut closed: HashMap<String, Instant> = HashMap::new();
    say!("Watching {} game(s) for when they close.", marks.len());
    loop {
        std::thread::sleep(TICK);
        let t = modified(&cfg.file);
        if t != cfg_time || scanned.elapsed() > RESCAN {
            if let Ok(c) = Config::load() {
                cfg = c;
            }
            cfg_time = t;
            ctx = Ctx::default();
            marks = game_marks(&cfg, &mut ctx);
            scanned = Instant::now();
        }
        if !cfg.watch {
            continue; // turned off (the helper may still be running for the hotkey)
        }
        let now = running_games(&marks);
        for g in now.difference(&was) {
            closed.remove(g);
            on_event(Event::Started(g.clone()));
        }
        for g in was.difference(&now) {
            closed.insert(g.clone(), Instant::now());
        }
        was = now;
        let due: Vec<String> = closed.iter().filter(|(_, t)| t.elapsed() >= SETTLE).map(|(g, _)| g.clone()).collect();
        for g in due {
            closed.remove(&g);
            if paused() {
                continue;
            }
            match crate::backup_if_changed(&cfg, &mut ctx, &g, Some("after-play")) {
                Ok(true) => on_event(Event::BackedUp(g)),
                Ok(false) => on_event(Event::Unchanged(g)),
                Err(e) => on_event(Event::Failed(g, format!("{e:#}"))),
            }
        }
    }
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod mark_tests {
    #[test]
    fn bare_program_name_matches_anywhere() {
        // This test's own program is running, wherever cargo put it.
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_owned();
        let marks = vec![("me".to_string(), std::path::PathBuf::from(&name)), ("other".to_string(), "no-such-program.exe".into())];
        let r = super::running_games(&marks);
        assert!(r.contains("me") && !r.contains("other"), "{r:?}");
    }
}
