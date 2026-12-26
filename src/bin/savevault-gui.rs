//! SaveVault window (Slint). Heavy work (finding games, backups, downloads) runs on a
//! background thread with its own Config/Ctx; the window reloads from disk when it's done.

#![windows_subsystem = "windows"]

slint::include_modules!();

use anyhow::{Context as _, Result};
use savevault::{config::Config, db, helper, i18n, paths, say, tr, vault, watch, Ctx};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::Command,
};

type Local = chrono::DateTime<chrono::Local>;

/// What the game list shows for one game (worked out once per refresh; search/sort reuse it).
#[derive(Clone)]
struct GameInfo {
    idx: usize,
    name: String,
    count: usize,
    last: Option<Local>,
    disk: u64,
    steam: Option<u64>,
}

#[derive(Default)]
struct State {
    cfg: Config,
    ctx: Ctx,
    backups: Vec<PathBuf>,
    hits: Vec<String>,
    pending_restore: Option<PathBuf>,
    /// "Only some files...": the keys of the files listed (same order as restore-files).
    pending_files: Vec<String>,
    /// Every game "Find my installed games" found; the dialog shows a filtered view of it.
    detected: Option<std::rc::Rc<VecModel<DetRow>>>,
    infos: Vec<GameInfo>,
    marks: Vec<(String, PathBuf)>,
    running: HashSet<String>,
    /// The backup being compared, and what the "Compare with" list offers (None = the saves now).
    compare_base: Option<PathBuf>,
    compare_choices: Vec<Option<PathBuf>>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

fn st<R>(f: impl FnOnce(&mut State) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

fn append_log(ui: &AppWindow, line: &str) {
    let line = line.trim();
    if line.is_empty() {
        return;
    }
    let mut log = format!("[{}] {line}\n{}", chrono::Local::now().format("%H:%M:%S"), ui.get_log());
    if log.len() > 30_000 {
        let mut cut = 30_000;
        while !log.is_char_boundary(cut) {
            cut -= 1;
        }
        log.truncate(cut);
    }
    ui.set_log(log.into());
}

fn err(ui: &AppWindow, e: anyhow::Error) {
    append_log(ui, &format!("{} {e:#}", tr!("Error:", "خطأ:")));
}

/// Runs `work` on a background thread, then `done` on the UI thread.
fn run_bg<T: Send + 'static>(
    ui: &AppWindow,
    status: &str,
    work: impl FnOnce() -> Result<T> + Send + 'static,
    done: impl FnOnce(&AppWindow, T) + Send + 'static,
) {
    ui.set_busy(true);
    ui.set_status(status.into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let r = work();
        let _ = weak.upgrade_in_event_loop(move |ui| {
            ui.set_busy(false);
            ui.set_status("".into());
            match r {
                Ok(v) => done(&ui, v),
                Err(e) => err(&ui, e),
            }
        });
    });
}

fn db_ready() -> bool {
    db::location().exists()
}

fn db_info() -> String {
    match std::fs::metadata(db::location()).and_then(|m| m.modified()) {
        Ok(t) => {
            let when = Local::from(t).format("%Y-%m-%d %H:%M");
            tr!(
                "Downloaded {when}. Save locations of 50,000+ games, from PCGamingWiki via Ludusavi.",
                "نزلت {when}. أماكن سيفات أكثر من 50,000 لعبة، من PCGamingWiki عن طريق Ludusavi."
            )
        }
        Err(_) => tr!("Not downloaded yet.", "ما نزلت بعد."),
    }
}

// ------------------------------------------------------------------ words and numbers

/// Arabic counted nouns: 1 = one, 2 = dual, 3-10 = plural, 11+ = singular.
fn ar_count(n: i64, one: &str, two: &str, few: &str) -> String {
    match n {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{n} {few}"),
        _ => format!("{n} {one}"),
    }
}

fn ago(t: &Local) -> String {
    let secs = (chrono::Local::now() - *t).num_seconds().max(0);
    let (m, h, d) = (secs / 60, secs / 3600, secs / 86400);
    if i18n::arabic() {
        return match () {
            _ if m < 1 => "هسه".into(),
            _ if h < 1 => format!("قبل {}", ar_count(m, "دقيقة", "دقيقتين", "دقايق")),
            _ if d < 1 => format!("قبل {}", ar_count(h, "ساعة", "ساعتين", "ساعات")),
            _ if d < 60 => format!("قبل {}", ar_count(d, "يوم", "يومين", "أيام")),
            _ => t.format("%Y-%m-%d").to_string(),
        };
    }
    let s = |n: i64, w: &str| format!("{n} {w}{} ago", if n == 1 { "" } else { "s" });
    match () {
        _ if m < 1 => "just now".into(),
        _ if h < 1 => s(m, "minute"),
        _ if d < 1 => s(h, "hour"),
        _ if d < 60 => s(d, "day"),
        _ => t.format("%Y-%m-%d").to_string(),
    }
}

fn n_backups(n: usize) -> String {
    if i18n::arabic() {
        if n == 0 { "ماكو باكاب".into() } else { ar_count(n as i64, "باكاب", "باكابين", "باكابات") }
    } else {
        format!("{n} backup{}", if n == 1 { "" } else { "s" })
    }
}

fn n_files(n: u64) -> String {
    if i18n::arabic() { ar_count(n as i64, "ملف", "ملفين", "ملفات") } else { format!("{n} file{}", if n == 1 { "" } else { "s" }) }
}

fn parse_time(rfc: &str) -> Option<Local> {
    chrono::DateTime::parse_from_rfc3339(rfc).ok().map(|t| t.with_timezone(&chrono::Local))
}

// ------------------------------------------------------------------ covers

fn covers_dir() -> PathBuf {
    Config::location().with_file_name("covers")
}

/// A Steam picture: the wide header (list) or the tall library one (grid).
type Pic = (u64, bool);

fn pic_stem((id, tall): Pic) -> String {
    if tall { format!("{id}p") } else { id.to_string() }
}

fn cover_file(pic: Pic) -> PathBuf {
    covers_dir().join(format!("{}.jpg", pic_stem(pic)))
}

fn none_file(pic: Pic) -> PathBuf {
    covers_dir().join(format!("{}.none", pic_stem(pic)))
}

thread_local! {
    /// Decoded pictures, so redraws (search, sort, new backups) don't decode
    /// every JPEG from disk again.
    static COVERS: RefCell<HashMap<Pic, Image>> = RefCell::new(HashMap::new());
}

/// The game's picture, decoded once and then kept in memory.
fn cover_image(pic: Pic) -> Option<Image> {
    COVERS.with(|cache| {
        if let Some(img) = cache.borrow().get(&pic) {
            return Some(img.clone());
        }
        let file = cover_file(pic);
        if !file.exists() {
            return None;
        }
        let img = Image::load_from_path(&file).ok()?;
        cache.borrow_mut().insert(pic, img.clone());
        Some(img)
    })
}

/// Downloads one Steam picture; false if Steam has none for this game.
fn download_cover(pic: Pic) -> bool {
    let (id, tall) = pic;
    let out = cover_file(pic);
    let part = out.with_extension(format!("{}.part", std::process::id()));
    let file = if tall { "library_600x900.jpg" } else { "header.jpg" };
    let status = Command::new(savevault::CURL)
        .args(["-fsSL", "--connect-timeout", "5", "--max-time", "20", "-o"])
        .arg(&part)
        .arg(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{id}/{file}"))
        .creation_flags_hidden()
        .status();
    let ok = status.as_ref().map(|s| s.success()).unwrap_or(false);
    if ok && std::fs::rename(&part, &out).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&part);
    // curl exits with 22 when Steam answers with an error page (no picture).
    // Anything else (offline, timeout) is retried on the next start.
    if status.ok().and_then(|s| s.code()) == Some(22) {
        let _ = std::fs::write(none_file(pic), b"");
    }
    false
}

/// Pictures being downloaded right now, so a refresh doesn't fetch them twice.
static IN_FLIGHT: std::sync::Mutex<Vec<Pic>> = std::sync::Mutex::new(Vec::new());

/// Puts the selected game's picture in the details pane without reloading the
/// whole game (which lists backups and resolves save folders).
fn refresh_shown_cover(ui: &AppWindow) {
    let idx = ui.get_game_index();
    let shown = st(|s| s.infos.iter().find(|g| g.idx as i32 == idx).map(|g| (g.name.clone(), g.steam)));
    if let Some((name, steam)) = shown {
        let (cover, has, _, _) = cover_of(&name, steam);
        ui.set_game_cover(cover);
        ui.set_game_has_cover(has);
    }
}

/// Picture, or a coloured tile with a letter.
fn cover_of(name: &str, steam: Option<u64>) -> (Image, bool, SharedString, Color) {
    const TINTS: [(u8, u8, u8); 8] =
        [(59, 130, 246), (139, 92, 246), (236, 72, 153), (239, 68, 68), (245, 158, 11), (34, 165, 90), (20, 184, 166), (100, 116, 139)];
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = TINTS[(h % 8) as usize];
    let initial: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    let img = steam.and_then(|id| cover_image((id, false)));
    let has = img.is_some();
    (img.unwrap_or_default(), has, initial.into(), Color::from_rgb_u8(r, g, b))
}

/// Downloads missing Steam pictures in the background, then redraws.
fn fetch_covers(ui: &AppWindow) {
    let ids: Vec<u64> = st(|s| s.infos.iter().filter_map(|g| g.steam).collect());
    let grid = ui.get_grid_view();
    let missing: Vec<Pic> = ids
        .into_iter()
        .flat_map(|id| {
            let mut v = vec![(id, false)];
            if grid {
                v.push((id, true));
            }
            v
        })
        .filter(|pic| {
            let fresh_none = std::fs::metadata(none_file(*pic))
                .and_then(|m| m.modified())
                .map(|t| t.elapsed().map(|e| e.as_secs() < 7 * 86400).unwrap_or(true))
                .unwrap_or(false);
            !cover_file(*pic).exists() && !fresh_none
        })
        .collect();
    let all_ids: Vec<u64> = st(|s| s.infos.iter().filter_map(|g| g.steam).collect());
    let unknown: Vec<u64> = st(|s| s.infos.iter().filter(|g| savevault::online::online_only(&g.name, g.steam).is_none()).filter_map(|g| g.steam).collect());
    if !unknown.is_empty() {
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            savevault::online::check(&all_ids);
            let _ = weak.upgrade_in_event_loop(|ui| show_games(&ui));
        });
    }
    let missing: Vec<Pic> = match IN_FLIGHT.lock() {
        Ok(mut busy) => {
            let fresh: Vec<Pic> = missing.into_iter().filter(|id| !busy.contains(id)).collect();
            busy.extend(&fresh);
            fresh
        }
        Err(_) => missing,
    };
    if missing.is_empty() {
        return;
    }
    // Several at once, and each picture shows up as soon as it arrives
    // instead of after the whole list.
    let _ = std::fs::create_dir_all(covers_dir());
    let workers = missing.len().min(8);
    let queue = std::sync::Arc::new(std::sync::Mutex::new(missing));
    let redraw_queued = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for _ in 0..workers {
        let queue = queue.clone();
        let redraw_queued = redraw_queued.clone();
        let weak = ui.as_weak();
        std::thread::spawn(move || loop {
            let Some(id) = queue.lock().ok().and_then(|mut q| q.pop()) else {
                break;
            };
            let got = download_cover(id);
            if let Ok(mut busy) = IN_FLIGHT.lock() {
                busy.retain(|other| *other != id);
            }
            if got && !redraw_queued.swap(true, std::sync::atomic::Ordering::AcqRel) {
                let redraw_queued = redraw_queued.clone();
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    redraw_queued.store(false, std::sync::atomic::Ordering::Release);
                    show_games(&ui);
                    refresh_shown_cover(&ui);
                });
            }
        });
    }
}

/// No console window flashing for curl.
trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}

impl Hidden for Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        self
    }
}

// ------------------------------------------------------------------ main view

/// Reload the config and redraw everything.
fn refresh(ui: &AppWindow) {
    let (root, keep, roots, auto, warn, first, watch_on, snapshots) = st(|s| {
        s.cfg = Config::load().unwrap_or_default();
        let root = s.cfg.backup_root();
        let steam_ids: Vec<Option<u64>> = {
            let cfg = std::mem::take(&mut s.cfg);
            let ids = if db_ready() {
                match s.ctx.both(&cfg) {
                    Ok((db, _)) => cfg.games.iter().map(|g| db.get(&g.name).and_then(|d| d.steam)).collect(),
                    Err(_) => vec![None; cfg.games.len()],
                }
            } else {
                vec![None; cfg.games.len()]
            };
            s.cfg = cfg;
            ids
        };
        s.infos = s
            .cfg
            .games
            .iter()
            .enumerate()
            .map(|(idx, g)| {
                let b = vault::list_backups(&root, &g.name);
                GameInfo {
                    idx,
                    name: g.name.clone(),
                    count: b.len(),
                    last: b.first().and_then(|x| parse_time(&x.manifest.created)),
                    disk: vault::game_disk_usage(&root, &g.name),
                    steam: steam_ids.get(idx).copied().flatten(),
                }
            })
            .collect();
        if db_ready() || s.cfg.games.iter().any(|g| !g.exe.is_empty()) {
            let cfg = std::mem::take(&mut s.cfg);
            s.marks = watch::game_marks(&cfg, &mut s.ctx);
            s.cfg = cfg;
            s.running = watch::running_games(&s.marks);
        }
        let roots: Vec<String> = s.cfg.roots.iter().map(|r| paths::expand(r).display().to_string()).collect();
        (
            root,
            s.cfg.keep,
            roots,
            s.cfg.auto_hours,
            savevault::backups_on_system_drive(&s.cfg),
            s.cfg.backup_dir.is_none(),
            s.cfg.watch,
            !s.cfg.plain_zips,
        )
    });
    ui.set_auto_on(auto > 0);
    ui.set_auto_hours(if auto > 0 { auto as i32 } else { 12 });
    ui.set_auto_status(
        if auto > 0 {
            format!("{} {}", tr!("Last:", "آخر مرة:"), savevault::last_auto_run().unwrap_or_else(|| tr!("not run yet", "بعد ما اشتغل")))
        } else {
            String::new()
        }
        .into(),
    );
    ui.set_watch_on(watch_on);
    ui.set_snapshots(snapshots);
    let (grid, hotkey, mirror, locked) =
        st(|s| (s.cfg.grid, s.cfg.hotkey, s.cfg.mirror_dir.clone().filter(|d| savevault::cloud::is_remote(d)).or_else(|| s.cfg.mirror_root().map(|p| p.display().to_string())).unwrap_or_default(), !s.cfg.mirror_key.is_empty()));
    ui.set_grid_view(grid);
    ui.set_hotkey_on(hotkey);
    ui.set_mirror_dir(mirror.into());
    ui.set_mirror_locked(locked);
    update_helper_status(ui);
    ui.set_warn_drive(warn);
    ui.set_first_run(first);
    let drives: Vec<SharedString> = savevault::other_drive_folders().into_iter().map(SharedString::from).collect();
    ui.set_drive_folders(ModelRc::new(VecModel::from(drives)));
    ui.set_backup_root(root.display().to_string().into());
    ui.set_keep(keep as i32);
    ui.set_keep_days(st(|s| s.cfg.keep_days) as i32);
    ui.set_roots_text(if roots.is_empty() { tr!("No extra folders.", "ماكو مجلدات زيادة.") } else { format!("{} {}", tr!("Extra:", "الزيادة:"), roots.join(", ")) }.into());
    ui.set_db_info(db_info().into());
    show_games(ui);
    let n = st(|s| s.cfg.games.len()) as i32;
    let idx = ui.get_game_index();
    let idx = if idx >= n { n - 1 } else { idx };
    ui.set_game_index(idx);
    load_game(ui, idx);
    fetch_covers(ui);
}

/// Fills the emulator dialog: the Switch/3DS emulators found and how many games each has.
fn show_emus(ui: &AppWindow) {
    let list = st(|s| savevault::emulators::installs(&s.cfg));
    ui.set_emu_text(savevault::emulators::report(&list).join("\n").into());
    let names: Vec<SharedString> = list.iter().enumerate().map(|(n, i)| SharedString::from(format!("{}) {}", n + 1, i.emu))).collect();
    let last = names.len() as i32 - 1;
    if ui.get_emu_from() > last {
        ui.set_emu_from(0);
    }
    if ui.get_emu_to() > last {
        ui.set_emu_to(last.clamp(0, 1));
    }
    ui.set_emu_names(ModelRc::new(VecModel::from(names)));
    // Profiles of the two picked emulators: "<first 8 of the ID> (<n> games)", most games first.
    let labels = |k: i32| -> Vec<SharedString> {
        let Some(i) = usize::try_from(k).ok().and_then(|k| list.get(k)) else { return vec![] };
        let p = savevault::emulators::profiles(i).unwrap_or_default();
        p.iter().map(|(id, n)| SharedString::from(tr!("{} ({n} games)", "{} ({n} لعبة)", &id[..8]))).collect()
    };
    let (fp, tp) = (labels(ui.get_emu_from()), labels(ui.get_emu_to()));
    if ui.get_emu_from_profile() >= fp.len() as i32 {
        ui.set_emu_from_profile(0);
    }
    if ui.get_emu_to_profile() >= tp.len() as i32 {
        ui.set_emu_to_profile(0);
    }
    ui.set_emu_from_profiles(ModelRc::new(VecModel::from(fp)));
    ui.set_emu_to_profiles(ModelRc::new(VecModel::from(tp)));
}

/// Fills the cloud part of the second-copy dialog.
fn show_cloud(ui: &AppWindow) {
    let labels: Vec<SharedString> = savevault::cloud::folders().iter().map(|(a, p)| format!("{a}  ({})", p.display()).into()).collect();
    ui.set_cloud_folders(ModelRc::new(VecModel::from(labels)));
    ui.set_has_rclone(savevault::cloud::rclone().is_some());
    let remotes: Vec<SharedString> = savevault::cloud::remotes().into_iter().map(Into::into).collect();
    if ui.get_remote_pick() >= remotes.len() as i32 {
        ui.set_remote_pick(0);
    }
    ui.set_rclone_remotes(ModelRc::new(VecModel::from(remotes)));
}

/// Sets the second copy's place, then copies what's already there so it's complete from the start.
fn use_mirror(ui: &AppWindow, place: &str) {
    if let Err(e) = st(|s| savevault::set_mirror(&mut s.cfg, place)) {
        err(ui, e);
        return;
    }
    refresh(ui);
    run_bg(ui, &tr!("making second copies", "دا أسوي النسخ الثانية"), || savevault::mirror_all(&Config::load()?), |ui, _| refresh(ui));
}

/// Opens a console window running rclone (Windows); elsewhere says what to type.
fn rclone_console(ui: &AppWindow, args: &[&str]) {
    #[cfg(windows)]
    {
        // The program found, not the name: this window's PATH predates an rclone just installed.
        if let Some(exe) = savevault::cloud::rclone() {
            let _ = Command::new("cmd").args(["/c", "start", ""]).arg(exe).args(args).spawn();
        }
    }
    #[cfg(not(windows))]
    append_log(ui, &tr!("Run this in a terminal: {}", "شغّل هذا بالترمنال: {}", args.join(" ")));
    let _ = ui;
}

/// Fills the souls dialog: accounts, save folders, and the games to pick from.
fn show_souls(ui: &AppWindow) {
    ui.set_souls_text(savevault::souls::report().join("\n").into());
    let games: Vec<SharedString> = savevault::souls::game_dirs().into_iter().map(|g| SharedString::from(g.name)).collect();
    if ui.get_souls_game() >= games.len() as i32 {
        ui.set_souls_game(0);
    }
    ui.set_souls_games(ModelRc::new(VecModel::from(games)));
}

fn update_helper_status(ui: &AppWindow) {
    let running = helper::is_running();
    ui.set_helper_running(running);
    ui.set_watch_status(
        if !ui.get_watch_on() {
            String::new()
        } else if running {
            tr!("watching ({} games)", "يراقب ({} لعبة)", st(|s| s.marks.len()))
        } else {
            tr!("helper not running", "المساعد مو شغّال")
        }
        .into(),
    );
}

/// Fill the game list from the cached infos, with the search and sort applied.
fn show_games(ui: &AppWindow) {
    let q = ui.get_game_query().to_lowercase();
    let sort = ui.get_game_sort();
    let show_online = ui.get_show_online_games();
    let is_online = |g: &GameInfo| savevault::online::online_only(&g.name, g.steam).unwrap_or(false);
    let hidden = st(|s| s.infos.iter().filter(|g| is_online(g)).count());
    ui.set_online_games_hidden(hidden as i32);
    let grid = ui.get_grid_view();
    let rows: Vec<GameRow> = st(|s| {
        let mut v: Vec<&GameInfo> = s
            .infos
            .iter()
            .filter(|g| show_online || !is_online(g))
            .filter(|g| q.trim().is_empty() || g.name.to_lowercase().contains(q.trim()))
            .collect();
        match sort {
            1 => v.sort_by(|a, b| b.last.cmp(&a.last)),
            2 => v.sort_by(|a, b| b.disk.cmp(&a.disk)),
            3 => v.sort_by_key(|g| (!s.running.contains(&g.name), g.name.to_lowercase())),
            _ => v.sort_by_key(|g| g.name.to_lowercase()),
        }
        v.into_iter()
            .map(|g| {
                let (cover, has_cover, initial, tint) = cover_of(&g.name, g.steam);
                let poster = if grid { g.steam.and_then(|id| cover_image((id, true))) } else { None };
                let has_poster = poster.is_some();
                let mut sub = n_backups(g.count);
                if let Some(t) = &g.last {
                    sub.push_str(&format!(" · {}", ago(t)));
                }
                if g.disk > 0 {
                    sub.push_str(&format!(" · {}", vault::fmt_size(g.disk)));
                }
                GameRow {
                    idx: g.idx as i32,
                    name: g.name.clone().into(),
                    sub: sub.into(),
                    cover,
                    has_cover,
                    initial,
                    tint,
                    running: s.running.contains(&g.name),
                    online: savevault::online::online_only(&g.name, g.steam).unwrap_or(false),
                    poster: poster.unwrap_or_default(),
                    has_poster,
                }
            })
            .collect()
    });
    ui.set_game_count(st(|s| s.infos.len()) as i32);
    ui.set_games(ModelRc::new(VecModel::from(rows)));
}

fn chip_of(note: &Option<String>) -> (String, i32) {
    match note.as_deref() {
        None | Some("") => (String::new(), 0),
        Some("auto") => (tr!("Automatic", "تلقائي"), 1),
        Some("after-play") => (tr!("After playing", "بعد اللعب"), 2),
        Some("quick") => (tr!("Quick key", "زر سريع"), 1),
        Some(n) if n == vault::SAFETY_NOTE => (tr!("Before restore", "قبل الريستور"), 3),
        Some(n) => (n.to_string(), 4),
    }
}

/// Show one game's save locations and backups.
fn load_game(ui: &AppWindow, idx: i32) {
    let shown = st(|s| {
        let game = usize::try_from(idx).ok().and_then(|i| s.cfg.games.get(i)).cloned()?;
        let backups = vault::list_backups(&s.cfg.backup_root(), &game.name);
        s.backups = backups.iter().map(|b| b.path.clone()).collect();
        let rows: Vec<BackupRow> = backups
            .iter()
            .map(|b| {
                let t = parse_time(&b.manifest.created);
                let (chip, chip_kind) = chip_of(&b.manifest.note);
                let info = if vault::is_snapshot(&b.path) {
                    format!(
                        "{} · {} · {}",
                        n_files(b.manifest.files),
                        vault::fmt_size(b.manifest.bytes),
                        if b.size < 4096 { tr!("nothing new stored", "ما انخزن شي جديد") } else { tr!("{} new", "{} جديد", vault::fmt_size(b.size)) }
                    )
                } else {
                    format!("{} · {} · zip", n_files(b.manifest.files), vault::fmt_size(b.size))
                };
                BackupRow {
                    date: vault::fmt_created(&b.manifest.created).into(),
                    ago: t.as_ref().map(ago).unwrap_or_default().into(),
                    info: info.into(),
                    chip: chip.into(),
                    chip_kind,
                }
            })
            .collect();
        let locations = if game.db && !db_ready() {
            tr!("The game database is still downloading...", "قاعدة بيانات الألعاب بعدها دا تنزل...")
        } else {
            match savevault::sources(&s.cfg, &mut s.ctx, &game) {
                Ok(src) => {
                    let mut l: Vec<String> = src.items.iter().map(|i| i.path.display().to_string()).collect();
                    l.extend(src.registry.iter().map(|r| format!("{} {r}", tr!("Registry:", "الريجستري:"))));
                    l.join("\n")
                }
                Err(e) => format!("{e:#}"),
            }
        };
        let kind = if game.db { tr!("from the game database", "من قاعدة بيانات الألعاب") } else { tr!("added by folder", "مضافة بالمجلد") };
        let info = s.infos.iter().find(|g| g.idx == idx as usize).cloned();
        let disk = info.as_ref().map(|g| g.disk).unwrap_or(0);
        let mut stats = n_backups(backups.len());
        if disk > 0 {
            stats.push_str(&tr!(" · {} on disk", " · {} على الهارد", vault::fmt_size(disk)));
        }
        if let Some(t) = backups.first().and_then(|b| parse_time(&b.manifest.created)) {
            stats.push_str(&tr!(" · last backup {}", " · آخر باكاب {}", ago(&t)));
        }
        let needs_exe = !game.db && game.exe.is_empty();
        let running = s.running.contains(&game.name);
        let steam = info.and_then(|g| g.steam);
        let online = (savevault::online::online_only(&game.name, steam).unwrap_or(false), game.backup_online);
        Some((game.name.clone(), stats, format!("{locations}\n({kind})"), rows, needs_exe, running, steam, online))
    });
    match shown {
        Some((title, stats, loc, rows, needs_exe, running, steam, (online, anyway))) => {
            ui.set_game_online(online);
            ui.set_game_backup_online(anyway);
            let (cover, has, initial, tint) = cover_of(&title, steam);
            ui.set_game_cover(cover);
            ui.set_game_has_cover(has);
            ui.set_game_initial(initial);
            ui.set_game_tint(tint);
            ui.set_game_title(title.into());
            ui.set_game_stats(stats.into());
            ui.set_locations(loc.into());
            ui.set_needs_exe(needs_exe);
            ui.set_game_running(running);
            ui.set_backups(ModelRc::new(VecModel::from(rows)));
        }
        None => {
            st(|s| s.backups.clear());
            ui.set_game_title("".into());
            ui.set_game_stats("".into());
            ui.set_locations("".into());
            ui.set_needs_exe(false);
            ui.set_game_running(false);
            ui.set_game_online(false);
            ui.set_backups(ModelRc::new(VecModel::<BackupRow>::default()));
        }
    }
    ui.set_backup_index(-1);
}

/// The found games, without online-only ones unless `show_online`. Ticks are kept in the full list.
fn show_detected(ui: &AppWindow, show_online: bool) {
    let Some(all) = st(|s| s.detected.clone()) else { return };
    let view = slint::FilterModel::new(ModelRc::from(all), move |r: &DetRow| show_online || !r.online);
    ui.set_detected(ModelRc::new(view));
}

/// Every few seconds: which games are running, and is the helper alive.
fn tick(ui: &AppWindow) {
    let changed = st(|s| {
        let now = watch::running_games(&s.marks);
        let changed = now != s.running;
        s.running = now;
        changed
    });
    if changed {
        show_games(ui);
        let running = st(|s| {
            let i = usize::try_from(ui.get_game_index()).ok()?;
            let g = s.cfg.games.get(i)?;
            Some(s.running.contains(&g.name))
        });
        ui.set_game_running(running.unwrap_or(false));
    }
    update_helper_status(ui);
}

/// One backup in the "Compare with" list.
fn backup_label(b: &vault::BackupInfo) -> String {
    let (chip, _) = chip_of(&b.manifest.note);
    let mut t = vault::fmt_created(&b.manifest.created);
    if let Some(when) = parse_time(&b.manifest.created) {
        t.push_str(&format!("  ({})", ago(&when)));
    }
    if !chip.is_empty() {
        t.push_str(&format!(" · {chip}"));
    }
    t
}

/// Compares the chosen backup with choice `k` (0 = the saves now), older to newer.
fn run_compare(ui: &AppWindow, k: i32) {
    let Some(name) = selected_game(ui) else { return };
    let Some((base, other)) = st(|s| Some((s.compare_base.clone()?, s.compare_choices.get(usize::try_from(k).ok()?)?.clone()))) else {
        return;
    };
    ui.set_comparing(true);
    ui.set_compare_rows(ModelRc::new(VecModel::<DiffRow>::default()));
    let work = move || -> Result<(vault::Diff, String, String)> {
        let cfg = Config::load()?;
        let label = |m: &vault::Manifest| tr!("the backup from {}", "باكاب {}", vault::fmt_created(&m.created));
        let base_m = vault::read_manifest(&base)?;
        let base_files = vault::backup_files(&base)?;
        let base_time = parse_time(&base_m.created);
        let (other_files, other_time, other_label) = match &other {
            None => {
                let mut ctx = Ctx::default();
                let game = cfg.find(&name).with_context(|| format!("no game called {name}"))?.clone();
                let src = savevault::sources(&cfg, &mut ctx, &game)?;
                (vault::current_files(&src)?, Some(chrono::Local::now()), tr!("the saves now", "السيفات اللي هسه"))
            }
            Some(p) => {
                let m = vault::read_manifest(p)?;
                (vault::backup_files(p)?, parse_time(&m.created), label(&m))
            }
        };
        let base_label = label(&base_m);
        Ok(if other_time >= base_time {
            (vault::diff(&base_files, &other_files), base_label, other_label)
        } else {
            (vault::diff(&other_files, &base_files), other_label, base_label)
        })
    };
    run_bg(
        ui,
        &tr!("comparing backups", "دا أقارن الباكابات"),
        move || Ok(work()),
        |ui, r| {
            ui.set_comparing(false);
            match r {
                Ok((d, old, new)) => {
                    let count = |c: vault::Change| d.changes.iter().filter(|x| x.0 == c).count();
                    let (a, c, r) = (count(vault::Change::Added), count(vault::Change::Changed), count(vault::Change::Removed));
                    let same = d.same;
                    ui.set_compare_title(tr!("From {old} to {new}:", "من {old} إلى {new}:").into());
                    ui.set_compare_summary(
                        if d.changes.is_empty() {
                            tr!("No differences: all {same} files are the same.", "ماكو فرق: كل الملفات ({same}) نفسها.")
                        } else {
                            tr!("{a} new, {c} changed, {r} deleted, {same} the same", "{a} جديد، {c} تغيّر، {r} انمسح، {same} نفسه")
                        }
                        .into(),
                    );
                    let rows: Vec<DiffRow> = d
                        .changes
                        .iter()
                        .map(|(kind, name, before, after)| {
                            let (kind, sizes) = match kind {
                                vault::Change::Added => (0, vault::fmt_size(*after)),
                                vault::Change::Changed => (1, format!("{} → {}", vault::fmt_size(*before), vault::fmt_size(*after))),
                                vault::Change::Removed => (2, vault::fmt_size(*before)),
                            };
                            DiffRow { kind, name: name.clone().into(), sizes: sizes.into() }
                        })
                        .collect();
                    ui.set_compare_rows(ModelRc::new(VecModel::from(rows)));
                }
                Err(e) => {
                    ui.set_compare_title(tr!("Couldn't compare: {e:#}", "ما كدرت أقارن: {e:#}").into());
                    ui.set_compare_summary("".into());
                }
            }
        },
    );
}

/// Pops up how a check went.
fn show_check(ui: &AppWindow, ok: usize, bad: usize, detail: String) {
    let (title, mut body) = if bad == 0 {
        (
            tr!("Backups are fine", "الباكابات سليمة"),
            tr!("{ok} checked, every file reads back correctly. They can be restored.", "انفحص {ok}، كل الملفات تنقرا صح. تنفع تترجّع."),
        )
    } else {
        (
            tr!("Broken backups found", "اكو باكابات خربانة"),
            tr!("{bad} broken, {ok} fine. Don't count on the broken ones: make a new backup.", "{bad} خربان، {ok} سليم. لا تعتمد على الخربانة: سوّي باكاب جديد."),
        )
    };
    if !detail.is_empty() {
        body.push_str("\n\n");
        body.push_str(&detail);
    }
    append_log(ui, &format!("{title}: {}", body.lines().next().unwrap_or_default()));
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(body)
        .set_level(if bad == 0 { rfd::MessageLevel::Info } else { rfd::MessageLevel::Warning })
        .show();
}

fn selected_game(ui: &AppWindow) -> Option<String> {
    let i = usize::try_from(ui.get_game_index()).ok()?;
    st(|s| s.cfg.games.get(i).map(|g| g.name.clone()))
}

fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

fn explorer(arg: &str) {
    #[cfg(windows)]
    let _ = Command::new("explorer").arg(arg).spawn();
    // xdg-open has no "/select," so open the folder holding the file.
    #[cfg(not(windows))]
    let _ = Command::new("xdg-open").arg(arg.strip_prefix("/select,").map(|f| std::path::Path::new(f).parent().unwrap_or(std::path::Path::new(f)).as_os_str().to_owned()).unwrap_or_else(|| arg.into())).spawn();
}

fn main() -> Result<(), slint::PlatformError> {
    // Started by Task Scheduler: back up quietly, no window.
    if std::env::args().any(|a| a == "--auto") {
        savevault::run_auto_mode(false);
        return Ok(());
    }
    // Started at Windows logon (or by the checkbox): the icon next to the clock.
    if std::env::args().any(|a| a == "--watch") {
        helper::run();
        return Ok(());
    }

    let ui = AppWindow::new()?;
    // Matches savevault.desktop, so GNOME and others show our name and icon for the window.
    let _ = slint::set_xdg_app_id("savevault");
    let arabic = Config::load().map(|c| c.lang == "ar").unwrap_or(false);
    i18n::set_arabic(arabic);
    ui.global::<L>().set_ar(arabic);
    ui.set_on_windows(cfg!(windows));

    let weak = ui.as_weak();
    savevault::log::set_sink(move |line: &str| {
        let line = line.to_string();
        let _ = weak.upgrade_in_event_loop(move |ui| append_log(&ui, &line));
    });

    refresh(&ui);

    let timer = slint::Timer::default();
    let w = ui.as_weak();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(5), move || {
        if let Some(ui) = w.upgrade() {
            tick(&ui);
        }
    });

    let w = ui.as_weak();
    ui.on_select_game(move |i| load_game(&w.unwrap(), i));

    let w = ui.as_weak();
    ui.on_filter_games(move |_, _| show_games(&w.unwrap()));

    let w = ui.as_weak();
    ui.on_delete_backup(move |i| {
        let ui = w.unwrap();
        let Some(path) = st(|s| s.backups.get(i as usize).cloned()) else { return };
        let when = vault::read_manifest(&path).map(|m| vault::fmt_created(&m.created)).unwrap_or_default();
        let yes = rfd::MessageDialog::new()
            .set_title(tr!("Delete backup", "مسح الباكاب"))
            .set_description(tr!("Delete the backup from {when}?
This can't be undone.", "تمسح باكاب {when}؟
ما تكدر ترجعه بعدين.", ))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if yes != rfd::MessageDialogResult::Yes {
            return;
        }
        let root = st(|s| s.cfg.backup_root());
        match vault::delete_backup(&root, &path) {
            Ok(()) => append_log(&ui, &tr!("Deleted the backup from {when}", "انمسح باكاب {when}")),
            Err(e) => err(&ui, e),
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_choose_exe(move || {
        let ui = w.unwrap();
        let Some(name) = selected_game(&ui) else { return };
        let Some(exe) = rfd::FileDialog::new()
            .set_title(tr!("Pick the game's program (.exe)", "اختار برنامج اللعبة (.exe)"))
            .add_filter("Program", &["exe"])
            .pick_file()
        else {
            return;
        };
        if let Err(e) = st(|s| savevault::set_exe(&mut s.cfg, &name, &exe.display().to_string())) {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_set_watch(move |on| {
        let ui = w.unwrap();
        if let Err(e) = st(|s| helper::set_watch(&mut s.cfg, on)) {
            err(&ui, e);
        }
        refresh(&ui);
        // The helper takes a moment to start.
        let w2 = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
            if let Some(ui) = w2.upgrade() {
                update_helper_status(&ui);
            }
        });
    });

    let w = ui.as_weak();
    ui.on_set_snapshots(move |on| {
        let ui = w.unwrap();
        let r = st(|s| {
            s.cfg.plain_zips = !on;
            s.cfg.save()
        });
        match r {
            Ok(()) => append_log(
                &ui,
                &if on {
                    tr!("New backups only store files that changed.", "الباكابات الجديدة تخزن بس الملفات اللي تغيرت.")
                } else {
                    tr!("New backups are full .zip files.", "الباكابات الجديدة تصير ملفات zip كاملة.")
                },
            ),
            Err(e) => err(&ui, e),
        }
    });

    let w = ui.as_weak();
    ui.on_set_lang(move |lang| {
        let ui = w.unwrap();
        let ar = lang == "ar";
        let r = st(|s| {
            s.cfg.lang = if ar { "ar".into() } else { String::new() };
            s.cfg.save()
        });
        if let Err(e) = r {
            err(&ui, e);
        }
        i18n::set_arabic(ar);
        ui.global::<L>().set_ar(ar);
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_backup(move |note| {
        let ui = w.unwrap();
        let Some(name) = selected_game(&ui) else { return };
        let note = note.to_string();
        run_bg(
            &ui,
            &tr!("backing up {name}", "دا أسوي باكاب لـ {name}"),
            move || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                savevault::backup_one(&cfg, &mut ctx, &name, None, (!note.trim().is_empty()).then_some(note.as_str())).map(|_| ())
            },
            |ui, ()| refresh(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_backup_all(move || {
        let ui = w.unwrap();
        run_bg(
            &ui,
            &tr!("backing up all games", "دا أسوي باكاب لكل الألعاب"),
            || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                let (mut ok, mut bad) = (0, 0);
                for g in &cfg.games {
                    match savevault::backup_one(&cfg, &mut ctx, &g.name, None, None) {
                        Ok(true) => ok += 1,
                        Ok(false) => {}
                        Err(e) => {
                            say!("{}: FAILED: {e:#}", g.name);
                            bad += 1;
                        }
                    }
                }
                say!("{}", tr!("Done: {ok} backed up, {bad} failed", "خلص: {ok} انسوالها باكاب، {bad} فشلت"));
                Ok(())
            },
            |ui, ()| refresh(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_ask_restore(move |i| {
        let ui = w.unwrap();
        let Some(zip) = st(|s| s.backups.get(i as usize).cloned()) else { return };
        match vault::read_manifest(&zip) {
            Ok(m) => {
                let (when, files) = (vault::fmt_created(&m.created), n_files(m.files));
                let note = m.note.map(|n| format!(" ({n})")).unwrap_or_default();
                ui.set_restore_text(
                    format!(
                        "{}\n{}",
                        m.game,
                        tr!(
                            "Backup from {when}, {files}{note}.\n\nThe saves go back where the game reads them. Your current saves are backed up first, so nothing is lost.\n\nClose the game before restoring.",
                            "باكاب {when}، {files}{note}.\n\nالسيفات ترجع لمكانها اللي تقرا منه اللعبة. السيفات اللي هسه ينسوالها باكاب أول، فما يضيع شي.\n\nسد اللعبة قبل الريستور."
                        )
                    )
                    .into(),
                );
                st(|s| {
                    s.pending_restore = Some(zip);
                    s.pending_files.clear();
                });
                ui.set_restore_picking(false);
                ui.set_restore_files(ModelRc::new(VecModel::<FilePick>::default()));
                ui.set_dialog("restore".into());
            }
            Err(e) => err(&ui, e),
        }
    });

    let w = ui.as_weak();
    ui.on_pick_restore_files(move || {
        let ui = w.unwrap();
        let Some(zip) = st(|s| s.pending_restore.clone()) else { return };
        ui.set_restore_picking(true);
        run_bg(
            &ui,
            &tr!("reading the backup", "دا أقرا الباكاب"),
            move || Ok(vault::backup_files(&zip)),
            |ui, r| match r {
                Ok(mut files) => {
                    files.sort_by_key(|f| f.label.to_lowercase());
                    let rows: Vec<FilePick> = files
                        .iter()
                        .map(|f| FilePick { name: f.label.clone().into(), size: vault::fmt_size(f.size).into(), on: false })
                        .collect();
                    st(|s| s.pending_files = files.into_iter().map(|f| f.key).collect());
                    ui.set_restore_files(ModelRc::new(VecModel::from(rows)));
                }
                Err(e) => {
                    ui.set_restore_picking(false);
                    err(&ui, e);
                }
            },
        );
    });

    let w = ui.as_weak();
    ui.on_do_restore(move || {
        let ui = w.unwrap();
        let Some(zip) = st(|s| s.pending_restore.take()) else { return };
        let keys = st(|s| std::mem::take(&mut s.pending_files));
        let only: Option<std::collections::HashSet<String>> = ui.get_restore_picking().then(|| {
            ui.get_restore_files().iter().zip(keys).filter(|(f, _)| f.on).map(|(_, k)| k).collect()
        });
        if only.as_ref().is_some_and(|o| o.is_empty()) {
            err(&ui, anyhow::anyhow!(tr!("No file was ticked, so nothing was restored.", "ما أشّرت على ولا ملف، فما رجّعت شي.")));
            return;
        }
        run_bg(
            &ui,
            &tr!("restoring", "دا أرجّع الباكاب"),
            move || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                savevault::restore_files(&cfg, &mut ctx, &zip, None, false, only.as_ref())
            },
            |ui, ()| refresh(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_extract(move |i| {
        let ui = w.unwrap();
        let Some(zip) = st(|s| s.backups.get(i as usize).cloned()) else { return };
        let Some(dir) = pick_folder(&tr!("Extract the backup into which folder?", "بيا مجلد أطلّع الباكاب؟")) else { return };
        run_bg(
            &ui,
            &tr!("extracting", "دا أطلّع الملفات"),
            move || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                savevault::restore_one(&cfg, &mut ctx, &zip, Some(&dir), false)?;
                Ok(dir)
            },
            |_, dir| explorer(&dir.display().to_string()),
        );
    });

    let w = ui.as_weak();
    ui.on_export(move |all| {
        let ui = w.unwrap();
        let Some(name) = selected_game(&ui) else { return };
        let Some(dir) = pick_folder(&tr!("Copy the backup to which folder? (USB, cloud folder...)", "لوين أنسخ الباكاب؟ (فلاشة، مجلد سحابي...)")) else { return };
        let root = st(|s| s.cfg.backup_root());
        match vault::export(&root, &name, &dir, all) {
            Ok(files) => {
                for f in files {
                    append_log(&ui, &tr!("Copied {}", "انسخ {}", f.display()));
                }
            }
            Err(e) => err(&ui, e),
        }
    });

    ui.on_open_backups(|| {
        let root = st(|s| s.cfg.backup_root());
        let _ = std::fs::create_dir_all(&root);
        explorer(&root.display().to_string());
    });

    let w = ui.as_weak();
    ui.on_open_location(move || {
        let ui = w.unwrap();
        let Some(i) = usize::try_from(ui.get_game_index()).ok() else { return };
        let first = st(|s| {
            let g = s.cfg.games.get(i)?.clone();
            let src = savevault::sources(&s.cfg, &mut s.ctx, &g).ok()?;
            src.items.first().map(|x| x.path.clone())
        });
        match first {
            Some(p) if p.is_file() => explorer(&format!("/select,{}", p.display())),
            Some(p) => explorer(&p.display().to_string()),
            None => append_log(&ui, &tr!("No save folder on this PC yet.", "ماكو مجلد سيفات بالحاسبة بعد.")),
        }
    });

    let w = ui.as_weak();
    ui.on_remove_game(move || {
        let ui = w.unwrap();
        let Some(name) = selected_game(&ui) else { return };
        let yes = rfd::MessageDialog::new()
            .set_title(tr!("Remove game", "شيل اللعبة"))
            .set_description(tr!("Remove {name} from the list?\nIts backups stay on disk.", "تشيل {name} من القائمة؟\nالباكابات مالتها تبقى على الهارد."))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if yes != rfd::MessageDialogResult::Yes {
            return;
        }
        if let Err(e) = st(|s| savevault::remove_game(&mut s.cfg, &name)) {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_detect(move || {
        let ui = w.unwrap();
        ui.set_detected(ModelRc::new(VecModel::<DetRow>::default()));
        ui.set_detecting(true);
        ui.set_dialog("detect".into());
        run_bg(
            &ui,
            &tr!("looking for installed games", "دا أدوّر على الألعاب المنصّبة"),
            || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                let found = savevault::detect(&cfg, &mut ctx)?;
                Ok(found
                    .into_iter()
                    .map(|d| {
                        let (files, size, played) = (n_files(d.files), vault::fmt_size(d.bytes), savevault::scan::fmt_time(d.modified));
                        let info = tr!("{files}, {size}, last played {played}", "{files}، {size}، آخر لعب {played}");
                        let added = cfg.find(&d.name).is_some();
                        (d.name, info, added, d.online)
                    })
                    .collect::<Vec<_>>())
            },
            |ui, rows| {
                let rows: Vec<DetRow> = rows
                    .into_iter()
                    .map(|(name, info, added, online)| DetRow { name: name.into(), info: info.into(), checked: false, added, online })
                    .collect();
                let hidden = rows.iter().filter(|r| r.online).count();
                append_log(
                    ui,
                    &tr!(
                        "Found {} games with saves on this PC ({hidden} online-only hidden)",
                        "لكيت {} لعبة سيفاتها بالحاسبة ({hidden} أونلاين مخفية)",
                        rows.len() - hidden
                    ),
                );
                st(|s| s.detected = Some(std::rc::Rc::new(VecModel::from(rows))));
                ui.set_online_hidden(hidden as i32);
                ui.set_show_online(false);
                show_detected(ui, false);
                ui.set_detecting(false);
            },
        );
    });

    let w = ui.as_weak();
    ui.on_toggle_online(move |on| show_detected(&w.unwrap(), on));

    let w = ui.as_weak();
    ui.on_select_all_detected(move || {
        let ui = w.unwrap();
        let m = ui.get_detected();
        for i in 0..m.row_count() {
            if let Some(mut r) = m.row_data(i) {
                if !r.added && !r.checked {
                    r.checked = true;
                    m.set_row_data(i, r);
                }
            }
        }
    });

    let w = ui.as_weak();
    ui.on_add_detected(move || {
        let ui = w.unwrap();
        let names: Vec<String> = ui.get_detected().iter().filter(|r| r.checked && !r.added).map(|r| r.name.to_string()).collect();
        if names.is_empty() {
            append_log(&ui, &tr!("Tick some games first.", "أشّر على ألعاب أول."));
            return;
        }
        if let Err(e) = st(|s| savevault::add_db_games(&mut s.cfg, &names)) {
            err(&ui, e);
        }
        ui.set_dialog("".into());
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_search(move |q| {
        let ui = w.unwrap();
        if !db_ready() {
            ui.set_hits(ModelRc::new(VecModel::from(vec![HitRow { name: tr!("The game database is still downloading, try again in a moment", "قاعدة البيانات بعدها دا تنزل، جرّب بعد شوية").into(), found: false, online: false }])));
            return;
        }
        let rows = st(|s| {
            let cfg = std::mem::take(&mut s.cfg);
            let rows: Vec<(String, bool, bool)> = match s.ctx.both(&cfg) {
                Ok((db, env)) if !q.trim().is_empty() => db
                    .search(&q, 40)
                    .into_iter()
                    .map(|g| {
                        let online = savevault::online::online_only(&g.name, g.steam).unwrap_or(false);
                        (g.name.clone(), savevault::found_any(&env.resolve(g)), online)
                    })
                    .collect(),
                _ => vec![],
            };
            s.cfg = cfg;
            s.hits = rows.iter().map(|(n, _, _)| n.clone()).collect();
            rows
        });
        let rows: Vec<HitRow> = rows.into_iter().map(|(n, f, o)| HitRow { name: n.into(), found: f, online: o }).collect();
        ui.set_hits(ModelRc::new(VecModel::from(rows)));
    });

    let w = ui.as_weak();
    ui.on_add_hit(move |i| {
        let ui = w.unwrap();
        let Some(name) = st(|s| s.hits.get(i as usize).cloned()) else { return };
        match st(|s| savevault::add_db_games(&mut s.cfg, std::slice::from_ref(&name))) {
            Ok(()) => {
                ui.set_dialog("".into());
                ui.set_hits(ModelRc::new(VecModel::<HitRow>::default()));
                refresh(&ui);
                // select the new game
                let idx = st(|s| s.cfg.index_of(&name));
                if let Some(idx) = idx {
                    ui.set_game_index(idx as i32);
                    load_game(&ui, idx as i32);
                }
            }
            Err(e) => err(&ui, e),
        }
    });

    let w = ui.as_weak();
    ui.on_browse_save_folder(move || {
        let ui = w.unwrap();
        if let Some(p) = pick_folder(&tr!("Pick the game's save folder (or the emulator's folder)", "اختار مجلد سيفات اللعبة (أو مجلد المحاكي)")) {
            if ui.get_folder_name().is_empty() {
                if let Some((emu, _)) = savevault::emulators::portable(&p) {
                    ui.set_folder_name(emu.into());
                } else if let Some(n) = p.file_name() {
                    ui.set_folder_name(n.to_string_lossy().to_string().into());
                }
            }
            ui.set_folder_path(p.display().to_string().into());
        }
    });

    let w = ui.as_weak();
    ui.on_add_folder(move || {
        let ui = w.unwrap();
        let (name, path) = (ui.get_folder_name().to_string(), ui.get_folder_path().to_string());
        match st(|s| savevault::add_game(&mut s.cfg, &name, &path)) {
            Ok(()) => {
                ui.set_dialog("".into());
                refresh(&ui);
            }
            Err(e) => err(&ui, e),
        }
    });

    let w = ui.as_weak();
    ui.on_import_zip(move || {
        let ui = w.unwrap();
        let Some(files) = rfd::FileDialog::new().set_title(tr!("Pick SaveVault backups", "اختار باكابات SaveVault")).add_filter("Backup", &["zip"]).pick_files() else { return };
        for f in files {
            if let Err(e) = st(|s| savevault::import_one(&mut s.cfg, &f)) {
                err(&ui, e);
            }
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_change_backup_dir(move || {
        let ui = w.unwrap();
        let Some(p) = pick_folder(&tr!("Where should backups go?", "وين تنحفظ الباكابات؟")) else { return };
        if let Err(e) = st(|s| savevault::set_dir(&mut s.cfg, &p.display().to_string())) {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_set_keep(move |v| {
        let ui = w.unwrap();
        let r = st(|s| {
            s.cfg.keep = v.max(0) as usize;
            s.cfg.save()
        });
        if let Err(e) = r {
            err(&ui, e);
        }
    });

    let w = ui.as_weak();
    ui.on_open_souls(move || {
        let ui = w.unwrap();
        show_souls(&ui);
        ui.set_dialog("souls".into());
    });

    let w = ui.as_weak();
    ui.on_souls_move(move |i, swap| {
        let ui = w.unwrap();
        let Some(g) = savevault::souls::game_dirs().into_iter().nth(i.max(0) as usize) else { return };
        run_bg(
            &ui,
            &tr!("moving the save", "دا أنقل السيف"),
            move || savevault::souls::move_save(&g.short, None, None, swap),
            |ui, ()| show_souls(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_open_emu_move(move || {
        let ui = w.unwrap();
        show_emus(&ui);
        ui.set_dialog("emu-move".into());
    });

    let w = ui.as_weak();
    ui.on_emu_picked(move || show_emus(&w.unwrap()));

    let w = ui.as_weak();
    ui.on_emu_move(move |from, to, from_profile, to_profile| {
        let ui = w.unwrap();
        let (cfg_backups, list) = st(|s| (s.cfg.backup_root(), savevault::emulators::installs(&s.cfg)));
        // The list is found again here: only go on if both picks are still the emulators shown.
        let text = ui.get_emu_text().to_string();
        let shown: Vec<&str> = text.lines().collect();
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else { return };
        let same = |k: usize| list.get(k).zip(shown.get(k)).is_some_and(|(i, l)| l.starts_with(&format!("{} - ", savevault::emulators::head(k, i))));
        if !same(from) || !same(to) {
            show_emus(&ui);
            err(&ui, anyhow::anyhow!(tr!("The emulator list changed. Check it and pick again.", "قائمة المحاكيات تغيّرت. شوفها واختار مرة ثانية.")));
            return;
        }
        let (f, t) = (list[from].clone(), list[to].clone());
        run_bg(
            &ui,
            &tr!("moving the saves", "دا أنقل السيفات"),
            // A profile label starts with the first 8 characters of its ID.
            move || {
                let (from_profile, to_profile) = (from_profile.to_string(), to_profile.to_string());
                let id = |l: &str| l.split(' ').next().filter(|s| !s.is_empty()).map(str::to_string);
                savevault::emulators::move_saves(&f, &t, &cfg_backups, id(&from_profile).as_deref(), id(&to_profile).as_deref())
            },
            |ui, ()| show_emus(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_souls_swap_file(move || {
        let ui = w.unwrap();
        let Some(file) = rfd::FileDialog::new()
            .set_title(tr!("Pick the save file (.sl2)", "اختار ملف السيف (.sl2)"))
            .add_filter("Souls save", &["sl2"])
            .pick_file()
        else {
            return;
        };
        run_bg(
            &ui,
            &tr!("changing the Steam ID", "دا أبدّل الـ Steam ID"),
            move || {
                let to = savevault::souls::active_account()
                    .context(tr!("couldn't tell which Steam account is signed in", "ما عرفت يا حساب ستيم داخل هسه"))?;
                savevault::souls::swap_file(&file, to, None, None, true).map(|_| ())
            },
            |ui, ()| show_souls(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_set_keep_days(move |v| {
        let ui = w.unwrap();
        let r = st(|s| {
            s.cfg.keep_days = v.max(0) as u32;
            s.cfg.save()
        });
        if let Err(e) = r {
            err(&ui, e);
        }
    });

    let w = ui.as_weak();
    ui.on_add_root(move || {
        let ui = w.unwrap();
        let Some(p) = pick_folder(&tr!("Folder where you install games", "المجلد اللي تنصّب بيه ألعاب")) else { return };
        let r = st(|s| {
            let r = savevault::add_root(&mut s.cfg, &p.display().to_string());
            s.ctx = Ctx::default(); // look again with the new folder
            r
        });
        if let Err(e) = r {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_update_db(move || {
        let ui = w.unwrap();
        run_bg(
            &ui,
            &tr!("downloading the game database", "دا أنزّل قاعدة بيانات الألعاب"),
            || {
                let d = db::update()?;
                Ok(d.games.len())
            },
            |ui, n| {
                append_log(ui, &tr!("Game database ready: {n} games", "قاعدة البيانات جاهزة: {n} لعبة"));
                st(|s| s.ctx = Ctx::default());
                refresh(ui);
            },
        );
    });

    let w = ui.as_weak();
    ui.on_set_auto(move |on, hours| {
        let ui = w.unwrap();
        let hours = if on { hours.max(1) as u32 } else { 0 };
        if let Err(e) = st(|s| savevault::set_auto(&mut s.cfg, hours)) {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_choose_location(move |d| {
        let ui = w.unwrap();
        let path = if d.is_empty() {
            match pick_folder(&tr!("Where should backups go?", "وين تنحفظ الباكابات؟")) {
                Some(p) => p.display().to_string(),
                None => return,
            }
        } else {
            d.to_string()
        };
        let move_old = ui.get_move_old();
        run_bg(
            &ui,
            &tr!("changing the backups folder", "دا أغيّر مجلد الباكابات"),
            move || {
                let mut cfg = Config::load()?;
                savevault::change_backup_dir(&mut cfg, &path, move_old)
            },
            |ui, ()| {
                ui.set_dialog("".into());
                refresh(ui);
            },
        );
    });

    let w = ui.as_weak();
    ui.on_keep_location(move || {
        let ui = w.unwrap();
        let first = st(|s| s.cfg.backup_dir.is_none());
        if first {
            let r = st(|s| {
                let p = s.cfg.backup_root().display().to_string();
                savevault::set_dir(&mut s.cfg, &p)
            });
            if let Err(e) = r {
                err(&ui, e);
            }
        }
        ui.set_dialog("".into());
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_ask_restore_all(move || {
        let ui = w.unwrap();
        let plan = st(|s| {
            let _ = savevault::adopt_vault(&mut s.cfg);
            savevault::restore_all_plan(&s.cfg)
        });
        refresh(&ui);
        if plan.is_empty() {
            append_log(&ui, &tr!("There are no backups to restore yet.", "ماكو باكابات ترجعها بعد."));
            return;
        }
        let text: Vec<String> = plan
            .iter()
            .map(|b| format!("{}  ({}, {} files)", b.manifest.game, vault::fmt_created(&b.manifest.created), b.manifest.files))
            .collect();
        ui.set_restore_all_text(text.join("\n").into());
        ui.set_dialog("restore-all".into());
    });

    let w = ui.as_weak();
    ui.on_do_restore_all(move || {
        let ui = w.unwrap();
        run_bg(
            &ui,
            &tr!("restoring all games", "دا أرجّع كل الألعاب"),
            || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                savevault::restore_all(&cfg, &mut ctx)
            },
            |ui, ()| refresh(ui),
        );
    });

    let w = ui.as_weak();
    ui.on_ask_compare(move |i| {
        let ui = w.unwrap();
        let Some(base) = st(|s| s.backups.get(i as usize).cloned()) else { return };
        let Some(name) = selected_game(&ui) else { return };
        let root = st(|s| s.cfg.backup_root());
        let mut labels = vec![SharedString::from(tr!("The saves on this PC now", "السيفات اللي بالحاسبة هسه"))];
        let mut choices = vec![None];
        for b in vault::list_backups(&root, &name).iter().filter(|b| b.path != base) {
            labels.push(backup_label(b).into());
            choices.push(Some(b.path.clone()));
        }
        st(|s| {
            s.compare_base = Some(base);
            s.compare_choices = choices;
        });
        ui.set_compare_choices(ModelRc::new(VecModel::from(labels)));
        ui.set_compare_choice(0);
        ui.set_compare_title("".into());
        ui.set_compare_summary("".into());
        ui.set_dialog("compare".into());
        run_compare(&ui, 0);
    });

    let w = ui.as_weak();
    ui.on_compare_with(move |k| run_compare(&w.unwrap(), k));

    let w = ui.as_weak();
    ui.on_check_backup(move |i| {
        let ui = w.unwrap();
        let Some(path) = st(|s| s.backups.get(i as usize).cloned()) else { return };
        run_bg(
            &ui,
            &tr!("checking the backup", "دا أفحص الباكاب"),
            move || Ok(vault::check(&path, &mut HashSet::new())),
            |ui, r| match r {
                Ok(r) if r.problems.is_empty() => show_check(ui, 1, 0, String::new()),
                Ok(r) => show_check(ui, 0, 1, r.problems.iter().take(15).cloned().collect::<Vec<_>>().join("\n")),
                Err(e) => show_check(ui, 0, 1, format!("{e:#}")),
            },
        );
    });

    let w = ui.as_weak();
    ui.on_check_game(move || {
        let ui = w.unwrap();
        let Some(name) = selected_game(&ui) else { return };
        run_bg(
            &ui,
            &tr!("checking the backups of {name}", "دا أفحص باكابات {name}"),
            move || Ok(savevault::check_backups(&Config::load()?, &[name])),
            |ui, (ok, bad)| show_check(ui, ok, bad, if bad > 0 { tr!("The log below lists what's wrong.", "السجل تحت بيه شنو الخربان.") } else { String::new() }),
        );
    });

    let w = ui.as_weak();
    ui.on_check_everything(move || {
        let ui = w.unwrap();
        run_bg(
            &ui,
            &tr!("checking every backup", "دا أفحص كل الباكابات"),
            || {
                let cfg = Config::load()?;
                let names: Vec<String> = cfg.games.iter().map(|g| g.name.clone()).collect();
                Ok(savevault::check_backups(&cfg, &names))
            },
            |ui, (ok, bad)| show_check(ui, ok, bad, if bad > 0 { tr!("The log below lists what's wrong.", "السجل تحت بيه شنو الخربان.") } else { String::new() }),
        );
    });

    let w = ui.as_weak();
    ui.on_choose_mirror(move || {
        let ui = w.unwrap();
        let Some(p) = pick_folder(&tr!("Where should the second copies go? (USB, OneDrive, Google Drive...)", "وين تنحط النسخ الثانية؟ (فلاشة، OneDrive، Google Drive...)")) else { return };
        use_mirror(&ui, &p.display().to_string());
    });

    let w = ui.as_weak();
    ui.on_open_mirror(move || {
        let ui = w.unwrap();
        show_cloud(&ui);
        ui.set_dialog("mirror".into());
    });

    let w = ui.as_weak();
    ui.on_use_cloud_folder(move |i| {
        let ui = w.unwrap();
        if let Some((_, p)) = usize::try_from(i).ok().and_then(|i| savevault::cloud::folders().into_iter().nth(i)) {
            use_mirror(&ui, &p.join("SaveVault").display().to_string());
        }
    });

    let w = ui.as_weak();
    ui.on_use_remote(move |i| {
        let ui = w.unwrap();
        if let Some(r) = usize::try_from(i).ok().and_then(|i| savevault::cloud::remotes().into_iter().nth(i)) {
            use_mirror(&ui, &r);
        }
    });

    let w = ui.as_weak();
    ui.on_connect_gdrive(move || {
        let ui = w.unwrap();
        run_bg(
            &ui,
            &tr!("sign in to Google Drive in the browser", "سجّل دخول لـ Google Drive بالمتصفح"),
            savevault::cloud::connect_google_drive,
            |ui, remote| {
                show_cloud(ui);
                use_mirror(ui, &remote);
            },
        );
    });

    let w = ui.as_weak();
    ui.on_rclone_setup(move || {
        let ui = w.unwrap();
        rclone_console(&ui, &["config"]);
        append_log(&ui, &tr!("Set up the cloud in rclone's window, then open this dialog again.", "ضبّط الكلاود بنافذة rclone، وبعدين افتح هالنافذة مرة ثانية."));
    });

    let w = ui.as_weak();
    ui.on_install_rclone(move || {
        let ui = w.unwrap();
        #[cfg(windows)]
        let _ = Command::new("cmd").args(["/c", "start", "winget", "install", "-e", "--id", "Rclone.Rclone"]).spawn();
        #[cfg(not(windows))]
        append_log(&ui, &tr!("Install rclone with your package manager (e.g. sudo apt install rclone), then open this dialog again.", "نصّب rclone من مدير الحزم (مثلاً sudo apt install rclone)، وبعدين افتح هالنافذة مرة ثانية."));
        #[cfg(windows)]
        append_log(&ui, &tr!("Installing rclone in the new window. When it's done, open this dialog again.", "دا ينصّب rclone بالنافذة الجديدة. لمن يخلص، افتح هالنافذة مرة ثانية."));
    });

    let w = ui.as_weak();
    ui.on_mirror_off(move || {
        let ui = w.unwrap();
        if let Err(e) = st(|s| savevault::set_mirror(&mut s.cfg, "")) {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_mirror_all(move || {
        let ui = w.unwrap();
        run_bg(&ui, &tr!("making second copies", "دا أسوي النسخ الثانية"), || savevault::mirror_all(&Config::load()?), |ui, _| refresh(ui));
    });

    let w = ui.as_weak();
    ui.on_set_password(move |pw| {
        let ui = w.unwrap();
        let r = st(|s| {
            s.cfg.set_password(&pw)?;
            s.cfg.save()
        });
        match r {
            Ok(()) if pw.is_empty() => append_log(&ui, &tr!("Password removed: new second copies are not locked.", "انشالت كلمة السر: النسخ الثانية الجديدة مو مقفولة.")),
            Ok(()) => append_log(&ui, &tr!("Password saved: new second copies are locked. Write it down somewhere safe.", "انحفظت كلمة السر: النسخ الثانية الجديدة مقفولة. اكتبها بمكان أمين.")),
            Err(e) => err(&ui, e),
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_set_hotkey(move |on| {
        let ui = w.unwrap();
        if let Err(e) = st(|s| helper::set_hotkey(&mut s.cfg, on)) {
            err(&ui, e);
        }
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_set_backup_online(move |on| {
        let ui = w.unwrap();
        let i = ui.get_game_index();
        let r = st(|s| match usize::try_from(i).ok().and_then(|i| s.cfg.games.get(i)).map(|g| g.name.clone()) {
            Some(name) => savevault::set_backup_online(&mut s.cfg, &name, on),
            None => Ok(()),
        });
        if let Err(e) = r {
            err(&ui, e);
        }
    });

    // Tell about a newer release once per start; no internet = no banner.
    #[cfg(windows)]
    savevault::update::remove_old();
    st(|s| helper::resume(&s.cfg));
    let update_url: std::sync::Arc<std::sync::Mutex<String>> = Default::default();
    {
        let weak = ui.as_weak();
        let url = update_url.clone();
        std::thread::spawn(move || {
            if let Some((tag, page)) = savevault::online::newer_release() {
                if let Ok(mut u) = url.lock() {
                    *u = page;
                }
                let _ = weak.upgrade_in_event_loop(move |ui| ui.set_update_tag(tag.into()));
            }
        });
    }
    let w = ui.as_weak();
    ui.on_open_update(move || {
        let ui = w.unwrap();
        // Windows: download and swap in the new version, then quit so it can take over.
        if cfg!(windows) {
            let tag = ui.get_update_tag().to_string();
            run_bg(&ui, &tr!("downloading SaveVault {}", "دا أنزّل SaveVault {}", tag), move || savevault::update::update_to(&tag), |_, ()| {
                let _ = slint::quit_event_loop();
            });
        } else if let Ok(u) = update_url.lock() {
            explorer(&u);
        }
    });

    let w = ui.as_weak();
    ui.on_set_grid(move |on| {
        let ui = w.unwrap();
        let r = st(|s| {
            s.cfg.grid = on;
            s.cfg.save()
        });
        if let Err(e) = r {
            err(&ui, e);
        }
        show_games(&ui);
        fetch_covers(&ui);
    });

    let w = ui.as_weak();
    ui.on_last_hope(move || {
        let ui = w.unwrap();
        let yes = rfd::MessageDialog::new()
            .set_title(tr!("Last hope", "الأمل الأخير"))
            .set_description(tr!(
                "For before you reinstall Windows or the PC dies:

1. Backs up every game.
2. If the backups are on the Windows drive, moves them to the drive you pick.
3. Copies SaveVault itself, with your games and settings, to that drive.

Afterwards, open SaveVault.exe from there and press Restore all.

Next, pick a folder on a drive that isn't the Windows drive.",
                "قبل ما تنصّب ويندوز جديد أو إذا الحاسبة دا تخرب:

1. يسوي باكاب لكل الألعاب.
2. إذا الباكابات على قرص الويندوز، ينقلها للقرص اللي تختاره.
3. ينسخ SaveVault نفسه، وياه ألعابك وإعداداتك، لنفس القرص.

بعدين افتح SaveVault.exe من هناك ودوس ريستور للكل.

هسه اختار مجلد على قرص غير قرص الويندوز."
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show();
        if yes != rfd::MessageDialogResult::Ok {
            return;
        }
        let Some(dir) = pick_folder(&tr!("Last hope: pick a folder on another drive", "الأمل الأخير: اختار مجلد على قرص ثاني")) else { return };
        run_bg(
            &ui,
            &tr!("last hope: backing up everything and copying SaveVault", "الأمل الأخير: دا أسوي باكاب للكل وأنسخ SaveVault"),
            move || {
                let mut cfg = Config::load()?;
                let mut ctx = Ctx::default();
                savevault::last_hope(&mut cfg, &mut ctx, &dir)
            },
            |ui, app| {
                refresh(ui);
                explorer(&app.display().to_string());
            },
        );
    });

    if st(|s| s.cfg.backup_dir.is_none()) {
        ui.set_dialog("location".into());
    }

    // First run: get the database in the background.
    if !db_ready() {
        ui.invoke_update_db();
    }

    ui.run()
}
