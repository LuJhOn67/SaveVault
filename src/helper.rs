//! The helper: `SaveVault.exe --watch`, a small icon next to the clock that backs up each game
//! right after it closes. It starts with Windows (HKCU Run key) when the user turns it on.
//! On Linux it runs without an icon, starts with the desktop (~/.config/autostart) and shows
//! notifications through `notify-send`.

use anyhow::{Context, Result};
use std::path::PathBuf;

use crate::{config::Config, say, tr};
#[cfg(windows)]
use crate::i18n;
use crate::watch;

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_VALUE: &str = "SaveVault Helper";
#[cfg(windows)]
const CLASS: &str = "SaveVaultHelper";

pub fn log_path() -> PathBuf {
    Config::location().with_file_name("watch.log")
}

/// The window exe (the helper must not open a console).
pub fn exe() -> Result<PathBuf> {
    let me = std::env::current_exe()?;
    let dir = me.parent().context("no exe folder")?;
    let names: &[&str] = if cfg!(windows) { &["SaveVault.exe", "savevault-gui.exe"] } else { &["SaveVault", "savevault-gui"] };
    for name in names {
        let p = dir.join(name);
        if p.exists() {
            return Ok(p);
        }
    }
    Ok(me)
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Is the helper running now?
#[cfg(windows)]
pub fn is_running() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let class = wide(CLASS);
    unsafe { !FindWindowW(class.as_ptr(), std::ptr::null()).is_null() }
}

/// Asks the running helper to quit (it's our own program).
#[cfg(windows)]
pub fn stop() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};
    let class = wide(CLASS);
    unsafe {
        let h = FindWindowW(class.as_ptr(), std::ptr::null());
        if !h.is_null() {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
    }
}

pub fn start() -> Result<()> {
    if is_running() {
        return Ok(());
    }
    use std::process::Stdio;
    // No inherited stdin/stdout: a terminal (or a pipe) that started it must not wait for it.
    std::process::Command::new(exe()?)
        .arg("--watch")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("couldn't start the helper")?;
    Ok(())
}

#[cfg(not(windows))]
fn autostart_file() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("autostart").join("savevault-helper.desktop")
}

/// Linux: the login service. Window managers such as Hyprland don't run ~/.config/autostart,
/// so systemd starts the helper; the autostart file is only for systems without it.
#[cfg(not(windows))]
const SERVICE: &str = "savevault-helper.service";

#[cfg(not(windows))]
fn set_autostart(on: bool) -> Result<()> {
    let desktop = autostart_file();
    let dir = crate::systemd_dir()?;
    if !on {
        let _ = crate::systemctl(&["disable", SERVICE]);
        let _ = std::fs::remove_file(dir.join(SERVICE));
        let _ = std::fs::remove_file(&desktop);
        return Ok(());
    }
    let program = exe()?;
    let unit = format!(
        "[Unit]\nDescription=SaveVault: back up each game right after it closes\n\n[Service]\nExecStart={} --watch\n\n[Install]\nWantedBy=default.target\n",
        crate::systemd_quote(&program)
    );
    // Already set up (every window open comes through here): leave systemd alone.
    if std::fs::read_to_string(dir.join(SERVICE)).is_ok_and(|old| old == unit) && dir.join("default.target.wants").join(SERVICE).exists() {
        return Ok(());
    }
    let service = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(SERVICE), unit))
        .map_err(anyhow::Error::from)
        .and_then(|()| crate::systemctl(&["daemon-reload"]))
        .and_then(|()| crate::systemctl(&["enable", SERVICE]));
    match service {
        Ok(()) => {
            let _ = std::fs::remove_file(&desktop); // never start it twice
            return Ok(());
        }
        Err(e) => say!("No systemd service ({e:#}); using the autostart folder instead."),
    }
    std::fs::create_dir_all(desktop.parent().context("no config folder")?)?;
    // Exec quoting: the path in double quotes, with `"`, `` ` ``, `$` and `\` escaped.
    let exe = program.display().to_string().replace('\\', r"\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$");
    std::fs::write(
        &desktop,
        format!("[Desktop Entry]\nType=Application\nName=SaveVault Helper\nComment=Backs up each game right after it closes\nExec=\"{exe}\" --watch\nX-GNOME-Autostart-enabled=true\nNoDisplay=true\n"),
    )
    .with_context(|| format!("can't write {}", desktop.display()))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn autostart_on() -> bool {
    autostart_file().exists()
        || crate::systemd_dir().is_ok_and(|d| d.join("default.target.wants").join(SERVICE).exists())
}

#[cfg(windows)]
fn set_autostart(on: bool) -> Result<()> {
    let run = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(RUN_KEY)
        .context("can't open the Windows startup list")?
        .0;
    if on {
        run.set_value(RUN_VALUE, &format!("\"{}\" --watch", exe()?.display()))?;
    } else {
        let _ = run.delete_value(RUN_VALUE);
    }
    Ok(())
}

#[cfg(windows)]
pub fn autostart_on() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
        .is_ok()
}

/// Linux: the running helper writes its process id here.
#[cfg(not(windows))]
fn pid_file() -> PathBuf {
    Config::location().with_file_name("helper.pid")
}

/// The helper's process id, if it's running.
#[cfg(not(windows))]
fn helper_pid() -> Option<u32> {
    let pid: u32 = std::fs::read_to_string(pid_file()).ok()?.trim().parse().ok()?;
    // A stale file's number may now belong to another program (`tsc --watch`...): it must be us.
    let prog = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let prog = prog.to_string_lossy();
    let prog = prog.strip_suffix(" (deleted)").unwrap_or(&prog); // its file was replaced by an update
    if std::path::Path::new(prog) != exe().ok()?.canonicalize().ok()? {
        return None;
    }
    let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    cmd.split(|b| *b == 0).any(|a| a == b"--watch").then_some(pid)
}

#[cfg(not(windows))]
pub fn is_running() -> bool {
    helper_pid().is_some()
}

/// Asks the running helper to quit (it's our own program).
#[cfg(not(windows))]
pub fn stop() {
    if let Some(pid) = helper_pid() {
        let _ = std::process::Command::new("kill").arg(pid.to_string()).status();
    }
    let _ = std::fs::remove_file(pid_file());
}

/// Linux: nothing to do, the watcher reads the settings again when the file changes.
#[cfg(not(windows))]
pub fn reload() {}

/// Tells the running helper to read the settings again (hotkey on/off, quit if not needed).
#[cfg(windows)]
pub fn reload() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};
    let class = wide(CLASS);
    unsafe {
        let h = FindWindowW(class.as_ptr(), std::ptr::null());
        if !h.is_null() {
            PostMessageW(h, WM_APP + 3, 0, 0);
        }
    }
}

/// A desktop notification on Linux, through `notify-send`. (Windows uses the tray icon's.)
pub fn desktop_notify(title: &str, body: &str) {
    if !cfg!(windows) {
        let _ = std::process::Command::new("notify-send").args(["--app-name=SaveVault", title, body]).status();
    }
}

/// When the window opens: brings the helper back if it's wanted (an update's Setup closes it),
/// and on Linux moves an older autostart-only setup to the login service.
pub fn resume(cfg: &Config) {
    if !(cfg.watch || cfg.hotkey) {
        return;
    }
    #[cfg(not(windows))]
    if let Err(e) = set_autostart(true) {
        say!("{e:#}");
    }
    let _ = start();
}

/// The helper runs when it has a job: watching games or listening for the hotkey.
fn sync_helper(cfg: &Config) -> Result<()> {
    let needed = cfg.watch || cfg.hotkey;
    set_autostart(needed)?;
    if needed {
        if is_running() {
            reload();
        } else {
            start()?;
        }
    } else {
        stop();
    }
    Ok(())
}

/// Turns the Ctrl+Shift+F5 quick backup on or off.
pub fn set_hotkey(cfg: &mut Config, on: bool) -> Result<()> {
    if on && !cfg!(windows) {
        anyhow::bail!(tr!(
            "The quick key only works on Windows: Linux desktops (Wayland) don't let a program catch keys pressed in other windows.",
            "الزر السريع بس للويندوز: اللينكس (Wayland) ما يخلّي برنامج يلكط الأزرار اللي تندك بنوافذ ثانية."
        ));
    }
    cfg.hotkey = on;
    cfg.save()?;
    sync_helper(cfg)?;
    if on {
        say!("{}", tr!(
            "Ctrl+Shift+F5 now backs up the game you're playing, even in the game. You'll hear a short sound when it's saved.",
            "هسه Ctrl+Shift+F5 يسوي باكاب للعبة اللي تلعبها، حتى وانت داخل اللعبة. راح تسمع صوت خفيف لمن ينحفظ."
        ));
    } else {
        say!("{}", tr!("The quick backup key is off.", "انطفى زر الباكاب السريع."));
    }
    Ok(())
}

/// Turns "back up when a game closes" on or off.
pub fn set_watch(cfg: &mut Config, on: bool) -> Result<()> {
    cfg.watch = on;
    cfg.save()?;
    sync_helper(cfg)?;
    if on {
        if cfg!(windows) {
            say!("{}", tr!(
                "Games are backed up right after you close them now. The SaveVault icon next to the clock does this, and it starts with Windows.",
                "هسه كل لعبة ينسوّالها باكاب أول ما تسدها. أيقونة SaveVault جنب الساعة هي اللي تسوي هالشي، وتشتغل وية الويندوز."
            ));
        } else {
            say!("{}", tr!(
                "Games are backed up right after you close them now. A small SaveVault helper does this in the background, and it starts when you log in.",
                "هسه كل لعبة ينسوّالها باكاب أول ما تسدها. مساعد SaveVault صغير يسوي هالشي بالخلفية، ويشتغل لمن تدخل للحساب."
            ));
        }
    } else {
        say!("{}", tr!("Backing up when a game closes is off.", "انطفى الباكاب لمن تسد اللعبة."));
    }
    Ok(())
}

// ------------------------------------------------------------------ the tray icon

#[cfg(windows)]
mod tray {
    use super::*;
    use std::{
        collections::VecDeque,
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Mutex,
        },
    };
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Shell::{
                Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIM_ADD, NIM_DELETE,
                NIM_MODIFY, NOTIFYICONDATAW,
            },
            WindowsAndMessaging::*,
        },
    };

    const WM_TRAY: u32 = WM_APP + 1;
    const WM_NOTE: u32 = WM_APP + 2;
    const WM_RELOAD: u32 = WM_APP + 3;
    const HOTKEY_ID: i32 = 1;
    static HOTKEY_ON: AtomicBool = AtomicBool::new(false);
    const CMD_OPEN: usize = 1;
    const CMD_BACKUP_ALL: usize = 2;
    const CMD_PAUSE: usize = 3;
    const CMD_QUIT: usize = 4;

    static HWND_: AtomicUsize = AtomicUsize::new(0);
    static PAUSED: AtomicBool = AtomicBool::new(false);
    static TASKBAR_CREATED: AtomicUsize = AtomicUsize::new(0);
    static NOTES: Mutex<VecDeque<(String, String, bool)>> = Mutex::new(VecDeque::new());
    static TIP: Mutex<String> = Mutex::new(String::new());

    fn copy_into(dst: &mut [u16], s: &str) {
        let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
        dst[..w.len()].copy_from_slice(&w);
        dst[w.len()] = 0;
    }

    fn reload_lang() {
        let ar = Config::load().map(|c| c.lang == "ar").unwrap_or(false);
        i18n::set_arabic(ar);
    }

    /// Shows a notification (from any thread).
    pub fn notify(title: String, body: String, error: bool) {
        NOTES.lock().unwrap().push_back((title, body, error));
        let h = HWND_.load(Ordering::Relaxed) as HWND;
        if !h.is_null() {
            unsafe { PostMessageW(h, WM_NOTE, 0, 0) };
        }
    }

    fn set_tip(s: String) {
        *TIP.lock().unwrap() = s;
        notify(String::new(), String::new(), false); // empty = just refresh the tooltip
    }

    unsafe fn icon() -> HICON {
        let inst = GetModuleHandleW(std::ptr::null());
        // winresource puts the app icon at resource id 1.
        let h = LoadImageW(inst, 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR);
        if h.is_null() { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) } else { h as HICON }
    }

    unsafe fn base(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = hwnd;
        d.uID = 1;
        d
    }

    unsafe fn add_icon(hwnd: HWND) {
        let mut d = base(hwnd);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = icon();
        copy_into(&mut d.szTip, &tip_text());
        Shell_NotifyIconW(NIM_ADD, &d);
    }

    fn tip_text() -> String {
        let t = TIP.lock().unwrap().clone();
        let head = if PAUSED.load(Ordering::Relaxed) {
            tr!("SaveVault (paused)", "SaveVault (موقّف)")
        } else {
            tr!("SaveVault: watching your games", "SaveVault: يراقب ألعابك")
        };
        if t.is_empty() { head } else { format!("{head}\n{t}") }
    }

    unsafe fn show_menu(hwnd: HWND) {
        reload_lang();
        let m = CreatePopupMenu();
        let items = [
            (CMD_OPEN, tr!("Open SaveVault", "افتح SaveVault")),
            (CMD_BACKUP_ALL, tr!("Back up changed games now", "باكاب للألعاب اللي تغيرت هسه")),
            (
                CMD_PAUSE,
                if PAUSED.load(Ordering::Relaxed) {
                    tr!("Resume backing up after games", "رجّع الباكاب بعد الألعاب")
                } else {
                    tr!("Pause backing up after games", "وقّف الباكاب بعد الألعاب مؤقتاً")
                },
            ),
        ];
        for (id, text) in items {
            let w = wide(&text);
            AppendMenuW(m, MF_STRING, id, w.as_ptr());
        }
        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
        let q = wide(&tr!("Close the helper", "سد المساعد"));
        AppendMenuW(m, MF_STRING, CMD_QUIT, q.as_ptr());
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, 0, hwnd, std::ptr::null()) as usize;
        DestroyMenu(m);
        match cmd {
            CMD_OPEN => open_window(),
            CMD_BACKUP_ALL => {
                std::thread::spawn(backup_all_now);
            }
            CMD_PAUSE => {
                let now = !PAUSED.load(Ordering::Relaxed);
                PAUSED.store(now, Ordering::Relaxed);
                set_tip(String::new());
            }
            CMD_QUIT => {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            _ => {}
        }
    }

    fn open_window() {
        if let Ok(exe) = exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }

    fn backup_all_now() {
        let r = (|| -> Result<(usize, usize, usize)> {
            let cfg = Config::load()?;
            let mut ctx = crate::Ctx::default();
            let (mut saved, mut same, mut bad) = (0, 0, 0);
            for g in &cfg.games {
                match crate::backup_if_changed(&cfg, &mut ctx, &g.name, None) {
                    Ok(true) => saved += 1,
                    Ok(false) => same += 1,
                    Err(e) => {
                        let msg = format!("{e:#}");
                        if !(msg.starts_with("no saves of") || msg.starts_with("save location not found")) {
                            say!("{}: FAILED: {msg}", g.name);
                            bad += 1;
                        }
                    }
                }
            }
            Ok((saved, same, bad))
        })();
        match r {
            Ok((saved, same, bad)) => notify(
                tr!("Backup finished", "خلص الباكاب"),
                tr!(
                    "{saved} backed up, {same} unchanged, {bad} failed",
                    "{saved} انسوالها باكاب، {same} ما تغيرت، {bad} فشلت"
                ),
                bad > 0,
            ),
            Err(e) => notify(tr!("Backup failed", "فشل الباكاب"), format!("{e:#}"), true),
        }
    }

    /// Registers or drops Ctrl+Shift+F5 to match the settings; closes the helper if it has no job left.
    unsafe fn apply_settings(hwnd: HWND) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F5};
        let cfg = Config::load().unwrap_or_default();
        if !cfg.watch && !cfg.hotkey {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            return;
        }
        let on = HOTKEY_ON.load(Ordering::Relaxed);
        if cfg.hotkey && !on {
            if RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_F5 as u32) != 0 {
                HOTKEY_ON.store(true, Ordering::Relaxed);
            } else {
                say!("Ctrl+Shift+F5 is taken by another program");
                notify(
                    tr!("Quick backup key unavailable", "زر الباكاب السريع ما يشتغل"),
                    tr!("Another program already uses Ctrl+Shift+F5.", "برنامج ثاني ماخذ Ctrl+Shift+F5."),
                    true,
                );
            }
        } else if !cfg.hotkey && on {
            UnregisterHotKey(hwnd, HOTKEY_ID);
            HOTKEY_ON.store(false, Ordering::Relaxed);
        }
    }

    fn sound(ok: bool) {
        use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
        unsafe { MessageBeep(if ok { MB_ICONASTERISK } else { MB_ICONHAND }) };
    }

    /// Ctrl+Shift+F5: back up the games running now (or, if none is seen running, every game
    /// whose saves changed).
    fn quick_backup() {
        let r = (|| -> Result<(Vec<String>, Vec<String>, bool)> {
            let cfg = Config::load()?;
            let mut ctx = crate::Ctx::default();
            let marks = watch::game_marks(&cfg, &mut ctx);
            let mut games: Vec<String> = watch::running_games(&marks).into_iter().collect();
            let any_running = !games.is_empty();
            if !any_running {
                games = cfg.games.iter().map(|g| g.name.clone()).collect();
            }
            let (mut saved, mut same) = (vec![], vec![]);
            for g in games {
                match crate::backup_if_changed(&cfg, &mut ctx, &g, Some("quick")) {
                    Ok(true) => saved.push(g),
                    Ok(false) => same.push(g),
                    Err(e) => {
                        let msg = format!("{e:#}");
                        if any_running || !(msg.starts_with("no saves of") || msg.starts_with("save location not found")) {
                            return Err(e.context(g));
                        }
                    }
                }
            }
            Ok((saved, same, any_running))
        })();
        reload_lang();
        match r {
            Ok((saved, _, _)) if !saved.is_empty() => {
                say!("Quick backup: {}", saved.join(", "));
                sound(true);
                notify(tr!("Saved: {}", "انحفظ: {}", saved.join(", ")), tr!("Quick backup done.", "خلص الباكاب السريع."), false);
            }
            Ok((_, same, running)) => {
                sound(true);
                let body = if running {
                    tr!("Nothing changed since the last backup of {}.", "ما تغيّر شي من آخر باكاب لـ {}.", same.join(", "))
                } else {
                    tr!("No game is running and no saves changed.", "ماكو لعبة شغّالة وما تغيرت سيفات.")
                };
                notify(tr!("Already backed up", "منحفظة من قبل"), body, false);
            }
            Err(e) => {
                say!("Quick backup FAILED: {e:#}");
                sound(false);
                notify(tr!("Quick backup failed", "فشل الباكاب السريع"), format!("{e:#}"), true);
            }
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_TRAY => {
                match lp as u32 {
                    WM_LBUTTONDBLCLK | WM_LBUTTONUP => open_window(),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_NOTE => {
                reload_lang();
                let notes: Vec<_> = NOTES.lock().unwrap().drain(..).collect();
                for (title, body, error) in notes {
                    let mut d = base(hwnd);
                    d.uFlags = NIF_TIP;
                    copy_into(&mut d.szTip, &tip_text());
                    if !title.is_empty() {
                        d.uFlags |= NIF_INFO;
                        copy_into(&mut d.szInfoTitle, &title);
                        copy_into(&mut d.szInfo, &body);
                        d.dwInfoFlags = if error { NIIF_ERROR } else { NIIF_INFO };
                    }
                    Shell_NotifyIconW(NIM_MODIFY, &d);
                }
                0
            }
            WM_HOTKEY if wp as i32 == HOTKEY_ID => {
                std::thread::spawn(quick_backup);
                0
            }
            WM_RELOAD => {
                apply_settings(hwnd);
                0
            }
            WM_CLOSE => {
                let d = base(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &d);
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ if msg != 0 && msg as usize == TASKBAR_CREATED.load(Ordering::Relaxed) => {
                add_icon(hwnd); // Explorer restarted
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    pub fn run() {
        crate::log_to_file(log_path(), false);
        reload_lang();
        unsafe {
            let name = wide("Local\\SaveVaultHelper");
            let _mutex = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return; // already running
            }
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide(CLASS);
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(wndproc);
            wc.hInstance = inst;
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let tb = wide("TaskbarCreated");
            TASKBAR_CREATED.store(RegisterWindowMessageW(tb.as_ptr()) as usize, Ordering::Relaxed);
            let title = wide("SaveVault Helper");
            let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
            if hwnd.is_null() {
                return;
            }
            HWND_.store(hwnd as usize, Ordering::Relaxed);
            add_icon(hwnd);
            apply_settings(hwnd);

            std::thread::spawn(|| {
                let paused = || PAUSED.load(Ordering::Relaxed);
                let on_event = |e: watch::Event| match e {
                    watch::Event::Started(g) => {
                        say!("{g} started");
                        set_tip(tr!("Playing: {g}", "تلعب هسه: {g}"));
                    }
                    watch::Event::BackedUp(g) => {
                        say!("{g} closed: backed up");
                        set_tip(String::new());
                        notify(
                            tr!("{g} saved", "انحفظت سيفات {g}"),
                            tr!("Backed up right after you closed the game.", "انسوالها باكاب أول ما سديت اللعبة."),
                            false,
                        );
                    }
                    watch::Event::Unchanged(g) => {
                        say!("{g} closed: saves didn't change");
                        set_tip(String::new());
                    }
                    watch::Event::Failed(g, err) => {
                        say!("{g} closed: backup FAILED: {err}");
                        set_tip(String::new());
                        notify(tr!("Couldn't back up {g}", "ما كدرت أسوي باكاب لـ {g}"), err, true);
                    }
                };
                if let Err(e) = watch::watch_loop(&paused, &on_event) {
                    say!("Watcher stopped: {e:#}");
                    notify(tr!("SaveVault helper stopped", "مساعد SaveVault وقف"), format!("{e:#}"), true);
                }
            });

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Entry point for `--watch`.
#[cfg(windows)]
pub fn run() {
    tray::run();
}

/// Entry point for `--watch` on Linux: no icon, just the watcher and desktop notifications.
#[cfg(not(windows))]
pub fn run() {
    if is_running() {
        return;
    }
    crate::log_to_file(log_path(), false);
    if let Err(e) = std::fs::write(pid_file(), std::process::id().to_string()) {
        say!("Can't write {}: {e}", pid_file().display());
    }
    let notify = |title: String, body: String| desktop_notify(&title, &body);
    let on_event = |e: watch::Event| match e {
        watch::Event::Started(g) => say!("{g} started"),
        watch::Event::BackedUp(g) => {
            say!("{g} closed: backed up");
            notify(tr!("{g} saved", "انحفظت سيفات {g}"), tr!("Backed up right after you closed the game.", "انسوالها باكاب أول ما سديت اللعبة."));
        }
        watch::Event::Unchanged(g) => say!("{g} closed: saves didn't change"),
        watch::Event::Failed(g, err) => {
            say!("{g} closed: backup FAILED: {err}");
            notify(tr!("Couldn't back up {g}", "ما كدرت أسوي باكاب لـ {g}"), err);
        }
    };
    if let Err(e) = watch::watch_loop(&|| false, &on_event) {
        say!("Watcher stopped: {e:#}");
        notify(tr!("SaveVault helper stopped", "مساعد SaveVault وقف"), format!("{e:#}"));
    }
}
