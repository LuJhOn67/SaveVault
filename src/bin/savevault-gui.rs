//! SaveVault window (Slint). Heavy work (finding games, backups, downloads) runs on a
//! background thread with its own Config/Ctx; the window reloads from disk when it's done.

#![windows_subsystem = "windows"]

slint::include_modules!();

use anyhow::Result;
use savevault::{config::Config, db, helper, i18n, paths, say, tr, vault, watch, Ctx};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::HashSet,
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
    /// Every game "Find my installed games" found; the dialog shows a filtered view of it.
    detected: Option<std::rc::Rc<VecModel<DetRow>>>,
    infos: Vec<GameInfo>,
    marks: Vec<(String, PathBuf)>,
    running: HashSet<String>,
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
                "Downloaded {when}. Save locations of 20,000+ games, from PCGamingWiki via Ludusavi.",
                "نزلت {when}. أماكن سيفات أكثر من 20,000 لعبة، من PCGamingWiki عن طريق Ludusavi."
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

fn cover_file(id: u64) -> PathBuf {
    covers_dir().join(format!("{id}.jpg"))
}

/// Picture, or a coloured tile with a letter.
fn cover_of(name: &str, steam: Option<u64>) -> (Image, bool, SharedString, Color) {
    const TINTS: [(u8, u8, u8); 8] =
        [(59, 130, 246), (139, 92, 246), (236, 72, 153), (239, 68, 68), (245, 158, 11), (34, 165, 90), (20, 184, 166), (100, 116, 139)];
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = TINTS[(h % 8) as usize];
    let initial: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    let img = steam.map(cover_file).filter(|p| p.exists()).and_then(|p| Image::load_from_path(&p).ok());
    let has = img.is_some();
    (img.unwrap_or_default(), has, initial.into(), Color::from_rgb_u8(r, g, b))
}

/// Downloads missing Steam pictures in the background, then redraws.
fn fetch_covers(ui: &AppWindow) {
    let ids: Vec<u64> = st(|s| s.infos.iter().filter_map(|g| g.steam).collect());
    let missing: Vec<u64> = ids
        .into_iter()
        .filter(|id| {
            let none = covers_dir().join(format!("{id}.none"));
            let fresh_none = std::fs::metadata(&none)
                .and_then(|m| m.modified())
                .map(|t| t.elapsed().map(|e| e.as_secs() < 7 * 86400).unwrap_or(true))
                .unwrap_or(false);
            !cover_file(*id).exists() && !fresh_none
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
    if missing.is_empty() {
        return;
    }
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(covers_dir());
        let mut got = 0;
        for id in missing {
            let out = cover_file(id);
            let part = out.with_extension("part");
            let ok = Command::new("curl.exe")
                .args(["-fsSL", "--max-time", "20", "-o"])
                .arg(&part)
                .arg(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{id}/header.jpg"))
                .creation_flags_hidden()
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok && std::fs::rename(&part, &out).is_ok() {
                got += 1;
            } else {
                let _ = std::fs::remove_file(&part);
                let _ = std::fs::write(covers_dir().join(format!("{id}.none")), b"");
            }
        }
        if got > 0 {
            let _ = weak.upgrade_in_event_loop(|ui| {
                show_games(&ui);
                load_game(&ui, ui.get_game_index());
            });
        }
    });
}

/// No console window flashing for curl.
trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}

impl Hidden for Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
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
    update_helper_status(ui);
    ui.set_warn_drive(warn);
    ui.set_first_run(first);
    let drives: Vec<SharedString> = savevault::other_drive_folders().into_iter().map(SharedString::from).collect();
    ui.set_drive_folders(ModelRc::new(VecModel::from(drives)));
    ui.set_backup_root(root.display().to_string().into());
    ui.set_keep(keep as i32);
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
        Some((game.name.clone(), stats, format!("{locations}\n({kind})"), rows, needs_exe, running, steam))
    });
    match shown {
        Some((title, stats, loc, rows, needs_exe, running, steam)) => {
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

fn selected_game(ui: &AppWindow) -> Option<String> {
    let i = usize::try_from(ui.get_game_index()).ok()?;
    st(|s| s.cfg.games.get(i).map(|g| g.name.clone()))
}

fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

fn explorer(arg: &str) {
    let _ = Command::new("explorer").arg(arg).spawn();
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
    let arabic = Config::load().map(|c| c.lang == "ar").unwrap_or(false);
    i18n::set_arabic(arabic);
    ui.global::<L>().set_ar(arabic);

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
                savevault::backup_one(&cfg, &mut ctx, &name, None, (!note.trim().is_empty()).then_some(note.as_str()))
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
                        Ok(()) => ok += 1,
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
                ui.set_restore_text(
                    format!(
                        "{}\nBackup from {}, {} files{}.\n\nThe saves go back where the game reads them. \
                         Your current saves are backed up first, so nothing is lost.\n\nClose the game before restoring.",
                        m.game,
                        vault::fmt_created(&m.created),
                        m.files,
                        m.note.map(|n| format!(" ({n})")).unwrap_or_default()
                    )
                    .into(),
                );
                st(|s| s.pending_restore = Some(zip));
                ui.set_dialog("restore".into());
            }
            Err(e) => err(&ui, e),
        }
    });

    let w = ui.as_weak();
    ui.on_do_restore(move || {
        let ui = w.unwrap();
        let Some(zip) = st(|s| s.pending_restore.take()) else { return };
        run_bg(
            &ui,
            &tr!("restoring", "دا أرجّع الباكاب"),
            move || {
                let cfg = Config::load()?;
                let mut ctx = Ctx::default();
                savevault::restore_one(&cfg, &mut ctx, &zip, None, false)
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
        if let Some(p) = pick_folder(&tr!("Pick the game's save folder", "اختار مجلد سيفات اللعبة")) {
            if ui.get_folder_name().is_empty() {
                if let Some(n) = p.file_name() {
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

    if st(|s| s.cfg.backup_dir.is_none()) {
        ui.set_dialog("location".into());
    }

    // First run: get the database in the background.
    if !db_ready() {
        ui.invoke_update_db();
    }

    ui.run()
}
