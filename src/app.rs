//! Actions shared by the command line, the console menu and the GUI.
//! Output goes through `say!` so the GUI can show it in its log.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

use crate::{
    config::{Config, Game},
    db, paths, resolve, say, scan,
    vault::{self, Source, Sources},
};

/// The game database and the scan of this PC, loaded only when needed.
#[derive(Default)]
pub struct Ctx {
    db: Option<db::Db>,
    env: Option<resolve::Env>,
}

impl Ctx {
    pub fn both(&mut self, cfg: &Config) -> Result<(&db::Db, &resolve::Env)> {
        if self.db.is_none() {
            self.db = Some(match db::load()? {
                Some(d) => d,
                None => {
                    say!("Downloading the game database (one time, about 18 MB)...");
                    let d = db::update()?;
                    say!("Game database ready: {} games.", d.games.len());
                    d
                }
            });
        }
        if self.env.is_none() {
            let extra: Vec<PathBuf> = cfg.roots.iter().map(PathBuf::from).collect();
            self.env = Some(resolve::Env::new(&extra));
        }
        Ok((self.db.as_ref().unwrap(), self.env.as_ref().unwrap()))
    }

    pub fn set_db(&mut self, d: db::Db) {
        self.db = Some(d);
    }
}



pub fn found_any(s: &Sources) -> bool {
    !s.items.is_empty() || !s.registry.is_empty()
}

pub fn print_sources(s: &Sources) {
    if !found_any(s) {
        say!("     (nothing found on this PC)");
    }
    for i in &s.items {
        say!("     {}", i.path.display());
    }
    for r in &s.registry {
        say!("     registry: {r}");
    }
}

/// Where a game's saves are right now.
pub fn sources(cfg: &Config, ctx: &mut Ctx, game: &Game) -> Result<Sources> {
    if !game.db {
        let p = paths::expand(&game.path);
        if !p.exists() {
            bail!("save location not found: {}", p.display());
        }
        return Ok(Sources { items: vec![Source { path: p, base: None }], registry: vec![], clean: true });
    }
    let (db, env) = ctx.both(cfg)?;
    let g = db
        .get(&game.name)
        .with_context(|| format!("{} isn't in the game database anymore", game.name))?;
    env.forget(); // the env can live for minutes (helper, window): look at the folders as they are now
    let s = env.resolve(g);
    if !found_any(&s) {
        bail!("no saves of {} found on this PC (installed and played at least once?)", game.name);
    }
    Ok(s)
}

pub fn list(cfg: &Config, ctx: &mut Ctx) {
    say!("Backups folder: {}", cfg.backup_root().display());
    if cfg.games.is_empty() {
        say!("No games yet.");
        return;
    }
    let root = cfg.backup_root();
    for (i, g) in cfg.games.iter().enumerate() {
        let backups = vault::list_backups(&root, &g.name);
        let last = backups
            .first()
            .map(|b| format!("last {}", vault::fmt_created(&b.manifest.created)))
            .unwrap_or_else(|| "never backed up".into());
        say!("{:>3}) {}  [{} backup(s), {}]", i + 1, g.name, backups.len(), last);
        match sources(cfg, ctx, g) {
            Ok(s) => print_sources(&s),
            Err(e) => say!("     ({e:#})"),
        }
    }
}

pub fn print_backups(list: &[vault::BackupInfo]) {
    for (i, b) in list.iter().enumerate() {
        say!(
            "{:>3}) {}  {} files, {}{}",
            i + 1,
            vault::fmt_created(&b.manifest.created),
            b.manifest.files,
            vault::fmt_size(b.size),
            b.manifest.note.as_deref().map(|n| format!("  ({n})")).unwrap_or_default()
        );
    }
}

pub struct Detected {
    pub name: String,
    pub sources: Sources,
    pub files: u64,
    pub bytes: u64,
    pub modified: Option<std::time::SystemTime>,
    pub steam: Option<u64>,
    /// Online-only game (progress lives on servers): hidden unless asked for.
    pub online: bool,
}

/// Every database game with saves on this PC, most recently played first.
pub fn detect(cfg: &Config, ctx: &mut Ctx) -> Result<Vec<Detected>> {
    let (db, env) = ctx.both(cfg)?;
    env.forget();
    let mut v: Vec<Detected> = db
        .games
        .iter()
        .filter_map(|g| {
            let s = env.resolve(g);
            if !found_any(&s) {
                return None;
            }
            let (mut files, mut bytes, mut modified) = (0, 0, None);
            for i in &s.items {
                let (f, b, m) = scan::stats(&i.path);
                files += f;
                bytes += b;
                modified = modified.max(m);
            }
            Some(Detected { name: g.name.clone(), sources: s, files, bytes, modified, steam: g.steam, online: false })
        })
        .collect();
    let ids: Vec<u64> = v.iter().filter_map(|d| d.steam).collect();
    crate::online::check(&ids);
    for d in &mut v {
        d.online = crate::online::online_only(&d.name, d.steam).unwrap_or(false);
    }
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(v)
}

pub fn print_detected(cfg: &Config, found: &[Detected]) {
    if found.is_empty() {
        say!("No games from the database found on this PC.");
    }
    for (i, d) in found.iter().enumerate() {
        let online = if d.online { "  [ONLINE ONLY]" } else { "" };
        say!(
            "{:>3}) {}{}{online}  [{} files, {}, played {}]",
            i + 1,
            d.name,
            if cfg.find(&d.name).is_some() { "  (added)" } else { "" },
            d.files,
            vault::fmt_size(d.bytes),
            scan::fmt_time(d.modified)
        );
    }
}

pub fn add_db_games(cfg: &mut Config, names: &[String]) -> Result<()> {
    let mut n = 0;
    for name in names {
        if cfg.find(name).is_some() {
            continue;
        }
        cfg.games.push(Game { name: name.clone(), path: String::new(), db: true, ..Default::default() });
        say!("{}", crate::tr!("Added {name}", "انضافت {name}"));
        n += 1;
    }
    if n > 0 {
        cfg.save()?;
    } else {
        say!("{}", crate::tr!("Nothing new to add.", "ماكو شي جديد أضيفه."));
    }
    Ok(())
}

pub fn add_game(cfg: &mut Config, name: &str, path: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        bail!("the name is empty");
    }
    let real = paths::expand(path);
    if !real.exists() {
        bail!("{} doesn't exist", real.display());
    }
    let mut real = std::fs::canonicalize(&real).map(strip_unc).unwrap_or(real);
    // A portable emulator's own folder: back up its save folder, and watch the emulator itself.
    let mut exe = String::new();
    if let Some((emu, saves)) = crate::emulators::portable(&real) {
        say!("{}", crate::tr!("{emu} folder: saves are in {}", "مجلد {emu}: السيفات بـ {}", saves.display()));
        exe = paths::tokenize(&real);
        real = saves;
    }
    let token = paths::tokenize(&real);
    match cfg.index_of(name) {
        Some(i) => {
            cfg.games[i].path = token;
            cfg.games[i].db = false;
            if !exe.is_empty() {
                cfg.games[i].exe = exe;
            }
            say!("Updated {name}: {}", real.display());
        }
        None => {
            cfg.games.push(Game { name: name.to_string(), path: token, db: false, exe, ..Default::default() });
            say!("Added {name}: {}", real.display());
        }
    }
    cfg.save()
}

/// canonicalize returns `\\?\C:\...`; keep paths readable.
fn strip_unc(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// Which program is the game (for games added by folder), so the watcher sees it start and stop.
pub fn set_exe(cfg: &mut Config, name: &str, exe: &str) -> Result<()> {
    let i = cfg.index_of(name).with_context(|| format!("no game called {name}"))?;
    let p = paths::expand(exe);
    if !p.exists() {
        bail!("{} doesn't exist", p.display());
    }
    cfg.games[i].exe = paths::tokenize(&p);
    cfg.save()?;
    say!("{}", crate::tr!("{name} runs from {}", "{name} تشتغل من {}", p.display()));
    Ok(())
}

pub fn remove_game(cfg: &mut Config, name: &str) -> Result<()> {
    let i = cfg.index_of(name).with_context(|| format!("no game called {name}"))?;
    let g = cfg.games.remove(i);
    cfg.save()?;
    say!("Removed {} (its backups are still in {})", g.name, vault::game_dir(&cfg.backup_root(), &g.name).display());
    Ok(())
}

/// Rule: online-only games are never backed up, their progress is on the game's servers,
/// unless the user ticked "back up anyway" for that game. Says so and returns true for those.
/// Unknown (not asked Steam yet) counts as not online.
fn skip_online(cfg: &Config, ctx: &mut Ctx, game: &Game) -> bool {
    if game.backup_online {
        return false;
    }
    let steam = if game.db { ctx.both(cfg).ok().and_then(|(db, _)| db.get(&game.name)).and_then(|g| g.steam) } else { None };
    if !crate::online::online_only(&game.name, steam).unwrap_or(false) {
        return false;
    }
    say!("  {}: {}", game.name, crate::tr!(
        "no backup, online-only game (its progress is on the game's servers)",
        "ما ينسوّاله باكاب، لعبة أونلاين (تقدمها محفوظ بسيرفرات اللعبة)"
    ));
    true
}

/// Backs up one game. `Ok(false)` = skipped on purpose (online-only game).
pub fn backup_one(cfg: &Config, ctx: &mut Ctx, name: &str, dest: Option<&Path>, note: Option<&str>) -> Result<bool> {
    let game = cfg.find(name).with_context(|| format!("no game called {name}"))?;
    if skip_online(cfg, ctx, game) {
        return Ok(false);
    }
    // An open browser locks its files; "back up when a game closes" catches it once it's closed.
    let browser: Vec<(String, PathBuf)> = crate::browsers::programs(&game.name).iter().map(|p| (game.name.clone(), PathBuf::from(p))).collect();
    if !browser.is_empty() && !crate::watch::running_games(&browser).is_empty() {
        say!("{}", crate::tr!("  {}: skipped, close the browser first (its files are locked while it's open)", "  {}: انتخطى، سد المتصفح أول (ملفاته مقفولة وهو مفتوح)", game.name));
        return Ok(false);
    }
    let src = sources(cfg, ctx, game)?;
    let root = dest.map(|d| d.to_path_buf()).unwrap_or_else(|| cfg.backup_root());
    // A backup into another folder must work on its own, so it's always a full zip.
    let b = vault::backup(&game.name, &src, &root, note, cfg.plain_zips || dest.is_some())?;
    let places = src.items.len() + src.registry.len();
    let size = if vault::is_snapshot(&b.path) {
        format!("{}, {} new", vault::fmt_size(b.manifest.bytes), vault::fmt_size(b.size))
    } else {
        vault::fmt_size(b.size)
    };
    say!(
        "  {}: {} files ({size}){} -> {}",
        game.name,
        b.manifest.files,
        if places > 1 { format!(" from {places} places") } else { String::new() },
        b.path.display()
    );
    if cfg.keep > 0 && dest.is_none() {
        let n = vault::prune(&root, &game.name, cfg.keep)?;
        if n > 0 {
            say!("  deleted {n} old backup(s), keeping the newest {}", cfg.keep);
        }
    }
    if cfg.keep_days > 0 && dest.is_none() {
        let n = vault::prune_older(&root, &game.name, cfg.keep_days)?;
        if n > 0 {
            say!("  deleted {n} backup(s) older than {} days", cfg.keep_days);
        }
    }
    if dest.is_none() {
        second_copy(cfg, &game.name, &b.path);
    }
    Ok(true)
}

/// "Back up anyway" for a game counted as online-only (e.g. it has a single-player part too).
pub fn set_backup_online(cfg: &mut Config, name: &str, on: bool) -> Result<()> {
    let g = cfg.games.iter_mut().find(|g| g.name.eq_ignore_ascii_case(name)).with_context(|| format!("no game called {name}"))?;
    g.backup_online = on;
    cfg.save()
}

/// Copies a new backup to the second-copy folder. A missing drive only warns: the backup
/// itself is already safe.
fn second_copy(cfg: &Config, game: &str, backup: &Path) {
    let Some(mirror) = cfg.mirror_root() else { return };
    match vault::mirror_one(backup, &mirror, game) {
        Ok(_) => {
            say!("{}", crate::tr!("  second copy -> {}", "  النسخة الثانية -> {}", vault::mirror_path(&mirror, game, backup).display()));
            if cfg.keep > 0 {
                let _ = vault::prune_mirror(&mirror, game, cfg.keep);
            }
            if let Err(e) = crate::cloud::push(cfg, &[game]) {
                say!("{}", crate::tr!("  cloud upload FAILED (the backup and the local copy are fine): {e:#}", "  الرفع للكلاود فشل (الباكاب والنسخة المحلية سليمة): {e:#}"));
            }
        }
        Err(e) => say!("{}", crate::tr!("  second copy FAILED (the backup itself is fine): {e:#}", "  النسخة الثانية فشلت (الباكاب نفسه سليم): {e:#}")),
    }
}

/// Sets (or clears, with an empty path) the second-copy folder.
pub fn set_mirror(cfg: &mut Config, path: &str) -> Result<()> {
    if path.trim().is_empty() {
        cfg.mirror_dir = None;
        cfg.save()?;
        say!("{}", crate::tr!("Second copies are off.", "انطفت النسخة الثانية."));
        return Ok(());
    }
    if crate::cloud::is_remote(path) {
        let remote = crate::cloud::target(path);
        if crate::cloud::rclone().is_none() {
            bail!("rclone isn't installed (rclone.org/downloads, or: winget install Rclone.Rclone)");
        }
        let name = &remote[..=remote.find(':').unwrap_or(0)];
        if !crate::cloud::remotes().iter().any(|r| r == name) {
            bail!("rclone has no remote called {name} (set one up with: rclone config)");
        }
        cfg.mirror_dir = Some(remote.clone());
        std::fs::create_dir_all(crate::cloud::staging(cfg))?;
        cfg.save()?;
        say!("{}", crate::tr!("Every new backup also gets a copy in {remote} (through rclone)", "كل باكاب جديد تنحط منه نسخة هم بـ {remote} (عن طريق rclone)"));
        return Ok(());
    }
    let p = paths::expand(path);
    std::fs::create_dir_all(&p).with_context(|| format!("can't create {}", p.display()))?;
    if std::fs::canonicalize(&p).ok() == std::fs::canonicalize(cfg.backup_root()).ok() {
        bail!("the second copy must go to a different folder from the backups");
    }
    cfg.mirror_dir = Some(paths::tokenize(&p));
    cfg.save()?;
    say!("{}", crate::tr!("Every new backup also gets a copy in {}", "كل باكاب جديد تنحط منه نسخة هم بـ {}", p.display()));
    Ok(())
}

/// Copies every backup that has no second copy yet (e.g. after plugging the drive back in).
/// Returns how many were copied.
pub fn mirror_all(cfg: &Config) -> Result<usize> {
    let mirror = cfg.mirror_root().context("no second copy folder is set")?;
    let root = cfg.backup_root();
    let mut n = 0;
    for g in &cfg.games {
        let list = vault::list_backups(&root, &g.name);
        // Oldest first, so pruning keeps the newest.
        for b in list.iter().rev().filter(|b| b.manifest.note.as_deref() != Some(vault::SAFETY_NOTE)) {
            if vault::mirror_one(&b.path, &mirror, &g.name)? {
                n += 1;
            }
        }
        if cfg.keep > 0 {
            vault::prune_mirror(&mirror, &g.name, cfg.keep)?;
        }
    }
    let names: Vec<&str> = cfg.games.iter().map(|g| g.name.as_str()).collect();
    crate::cloud::push(cfg, &names)?;
    let place = cfg.mirror_dir.clone().filter(|d| crate::cloud::is_remote(d)).unwrap_or_else(|| mirror.display().to_string());
    say!("{}", crate::tr!("Second copies: {n} copied to {}", "النسخ الثانية: انسخ {n} لـ {}", place));
    Ok(n)
}

/// Checks every backup of the given games. Returns (backups checked, broken ones).
pub fn check_backups(cfg: &Config, games: &[String]) -> (usize, usize) {
    let root = cfg.backup_root();
    let (mut ok, mut bad) = (0, 0);
    for g in games {
        let mut seen = std::collections::HashSet::new();
        for b in vault::list_backups(&root, g) {
            let when = vault::fmt_created(&b.manifest.created);
            match vault::check(&b.path, &mut seen) {
                Ok(r) if r.problems.is_empty() => ok += 1,
                Ok(r) => {
                    bad += 1;
                    say!("{}", crate::tr!("{g} {when}: BROKEN, {} problem(s):", "{g} {when}: خربان، {} مشكلة:", r.problems.len()));
                    for p in r.problems.iter().take(10) {
                        say!("     {p}");
                    }
                }
                Err(e) => {
                    bad += 1;
                    say!("{}", crate::tr!("{g} {when}: BROKEN: {e:#}", "{g} {when}: خربان: {e:#}"));
                }
            }
        }
    }
    say!("{}", crate::tr!("Check finished: {ok} fine, {bad} broken", "خلص الفحص: {ok} سليم، {bad} خربان"));
    (ok, bad)
}

pub fn restore_one(cfg: &Config, ctx: &mut Ctx, zip: &Path, to: Option<&Path>, merge: bool) -> Result<()> {
    restore_files(cfg, ctx, zip, to, merge, None)
}

/// Like `restore_one`, but `only` = just these files (`FileSig::key`s from `vault::backup_files`).
pub fn restore_files(
    cfg: &Config,
    ctx: &mut Ctx,
    zip: &Path,
    to: Option<&Path>,
    merge: bool,
    only: Option<&std::collections::HashSet<String>>,
) -> Result<()> {
    let m = vault::read_manifest(zip)?;
    let game = cfg.find(&m.game).cloned();
    // A game added by folder restores to its current folder.
    let custom = game.as_ref().filter(|g| !g.db).map(|g| paths::expand(&g.path));
    // Saves inside an install folder follow the game if it was installed somewhere else.
    let install = if to.is_none() && m.roots.iter().any(|r| r.base.is_some()) {
        match ctx.both(cfg) {
            Ok((db, env)) => db.get(&m.game).and_then(|g| env.find_install_dir(g)),
            Err(_) => None,
        }
    } else {
        None
    };
    // Made on Windows (its paths have `\`), restored on Linux: Windows folders go inside the
    // game's Proton prefix.
    let from_windows = |r: &vault::RootEntry| r.source.contains('\\') && paths::in_prefix(&r.source, Path::new("")).is_some();
    let drive_c = if !cfg!(windows) && to.is_none() && !(custom.is_some() && m.roots.len() == 1) && m.roots.iter().any(from_windows) {
        let (db, env) = ctx.both(cfg)?;
        let id = db.get(&m.game).and_then(|g| g.steam).with_context(|| crate::tr!(
            "This backup was made on Windows, and {} isn't a Steam game, so there's no Proton folder to put it in. Extract it with --to (or \"Extract...\") and copy the files yourself.",
            "هذا الباكاب انسوّى بالويندوز، و{} مو لعبة ستيم، فماكو مجلد Proton أحطه بيه. طلّعه بـ --to (أو \"طلّع...\") وانسخ الملفات بإيدك.",
            m.game
        ))?;
        let c = env.proton_drives(id).into_iter().next().with_context(|| crate::tr!(
            "This backup was made on Windows. Start {} once through Steam (Proton) so its Proton folder exists, then restore again.",
            "هذا الباكاب انسوّى بالويندوز. شغّل {} مرة وحدة من ستيم (Proton) حتى ينسوّى مجلد Proton مالها، وبعدين سوّي ريستور مرة ثانية.",
            m.game
        ))?;
        Some(c)
    } else {
        None
    };
    let home = move |m: &vault::Manifest, r: &vault::RootEntry| -> PathBuf {
        if m.roots.len() == 1 {
            if let Some(p) = &custom {
                return p.clone();
            }
        }
        if let Some(p) = drive_c.as_deref().filter(|_| from_windows(r)).and_then(|c| paths::in_prefix(&r.source, c)) {
            return p;
        }
        let src = paths::expand(&r.source);
        if let (Some(b), Some(new)) = (&r.base, &install) {
            let old = paths::expand(b);
            if !old.exists() {
                if let Ok(rel) = src.strip_prefix(&old) {
                    return new.join(rel);
                }
            }
        }
        src
    };
    let r = vault::restore(zip, &cfg.backup_root(), to, merge, cfg.plain_zips, &home, only)?;
    if let Some(s) = &r.safety {
        say!("{}", crate::tr!("Your previous saves were backed up first: {}", "السيفات اللي جانت قبل انسوالها باكاب أول: {}", s.path.display()));
    }
    say!("{}", crate::tr!("Restored {} files of {}:", "رجعت {} ملف من {}:", r.files, m.game));
    for t in &r.targets {
        say!("     {}", t.display());
    }
    if r.registry > 0 {
        say!("     + {} registry key(s)", r.registry);
    }
    for w in &r.warnings {
        say!("Warning: {w}");
    }
    Ok(())
}

pub fn import_one(cfg: &mut Config, zip: &Path) -> Result<()> {
    let (dest, m) = vault::import(cfg, zip)?;
    if cfg.find(&m.game).is_none() {
        cfg.games.push(game_from_manifest(&m));
        cfg.save()?;
        say!("New game added: {}", m.game);
    }
    say!("Imported backup of {} from {}: {}", m.game, vault::fmt_created(&m.created), dest.display());
    Ok(())
}

/// Single-folder backups become a folder game; the rest come from the database.
fn game_from_manifest(m: &vault::Manifest) -> Game {
    match (m.roots.as_slice(), m.registry.is_empty() && m.clean) {
        ([r], true) => Game { name: m.game.clone(), path: r.source.clone(), db: false, ..Default::default() },
        _ => Game { name: m.game.clone(), path: String::new(), db: true, ..Default::default() },
    }
}

/// Adds every game that has backups in the backups folder but isn't in the list
/// (a new PC, a fresh Windows, or a backups folder from somewhere else).
pub fn adopt_vault(cfg: &mut Config) -> Result<Vec<String>> {
    let root = cfg.backup_root();
    let mut added = Vec::new();
    for dir in std::fs::read_dir(&root).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
        let Some(path) = std::fs::read_dir(dir.path())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| vault::is_backup_file(p))
        else {
            continue;
        };
        let Ok(m) = vault::read_manifest(&path) else { continue };
        if cfg.find(&m.game).is_none() {
            cfg.games.push(game_from_manifest(&m));
            added.push(m.game);
        }
    }
    if !added.is_empty() {
        cfg.save()?;
        say!("Found backups of {} more game(s) in the backups folder: {}", added.len(), added.join(", "));
    }
    Ok(added)
}

// ------------------------------------------------ restore all

/// The newest real backup (not a "before-restore" safety copy) of every game.
pub fn restore_all_plan(cfg: &Config) -> Vec<vault::BackupInfo> {
    let root = cfg.backup_root();
    cfg.games
        .iter()
        .filter_map(|g| {
            vault::list_backups(&root, &g.name)
                .into_iter()
                .find(|b| b.manifest.note.as_deref() != Some(vault::SAFETY_NOTE))
        })
        .collect()
}

/// Puts every game's newest backup back where the game reads it.
pub fn restore_all(cfg: &Config, ctx: &mut Ctx) -> Result<()> {
    let plan = restore_all_plan(cfg);
    if plan.is_empty() {
        bail!("there are no backups to restore");
    }
    let (mut ok, mut bad) = (0, 0);
    for b in &plan {
        match restore_one(cfg, ctx, &b.path, None, false) {
            Ok(()) => ok += 1,
            Err(e) => {
                say!("{}: {} {e:#}", b.manifest.game, crate::tr!("FAILED:", "فشل:"));
                bad += 1;
            }
        }
    }
    say!("{}", crate::tr!("Restore all: {ok} game(s) restored, {bad} failed", "ريستور للكل: رجعت {ok} لعبة، {bad} فشلت"));
    Ok(())
}

// ------------------------------------------------ automatic backups

pub const TASK_NAME: &str = "SaveVault Auto Backup";
const AUTO_DONE: &str = "Automatic backup finished:";

pub fn auto_log_path() -> PathBuf {
    Config::location().with_file_name("auto.log")
}

/// Backs up a game only if its saves changed since any of its backups. Returns true if it did.
pub fn backup_if_changed(cfg: &Config, ctx: &mut Ctx, name: &str, note: Option<&str>) -> Result<bool> {
    let game = cfg.find(name).with_context(|| format!("no game called {name}"))?;
    if skip_online(cfg, ctx, game) {
        return Ok(false);
    }
    let src = sources(cfg, ctx, game)?;
    let fp = vault::fingerprint(&src)?;
    let root = cfg.backup_root();
    if vault::list_backups(&root, &game.name).iter().any(|b| b.manifest.fingerprint.as_deref() == Some(fp.as_str())) {
        return Ok(false);
    }
    backup_one(cfg, ctx, name, None, note)
}

/// What the scheduled task runs: back up every game whose saves changed.
pub fn auto_backup() -> Result<()> {
    let cfg = Config::load()?;
    let mut ctx = Ctx::default();
    let root = cfg.backup_root();
    std::fs::create_dir_all(&root)
        .with_context(|| format!("the backups folder {} isn't reachable (drive unplugged?)", root.display()))?;
    let (mut saved, mut same, mut skipped, mut bad) = (0, 0, 0, 0);
    for g in &cfg.games {
        match backup_if_changed(&cfg, &mut ctx, &g.name, Some("auto")) {
            Ok(true) => saved += 1,
            Ok(false) => same += 1,
            Err(e) => {
                let msg = format!("{e:#}");
                if msg.starts_with("no saves of") || msg.starts_with("save location not found") {
                    skipped += 1; // not installed here: not an error
                } else {
                    say!("{}: FAILED: {msg}", g.name);
                    bad += 1;
                }
            }
        }
    }
    say!(
        "{AUTO_DONE} {saved} backed up, {same} unchanged{}{}",
        if skipped > 0 { format!(", {skipped} not on this PC") } else { String::new() },
        if bad > 0 { format!(", {bad} failed") } else { String::new() }
    );
    Ok(())
}

pub const AUTO_FAILED: &str = "Automatic backup failed:";

/// The last "finished" (or "failed") line of the automatic backup log.
pub fn last_auto_run() -> Option<String> {
    let text = std::fs::read_to_string(auto_log_path()).ok()?;
    text.lines()
        .rev()
        .find(|l| l.contains(AUTO_DONE) || l.contains(AUTO_FAILED))
        .map(|l| l.replace(AUTO_DONE, "").trim().to_string())
}

/// Sends `say!` output to auto.log (and the console when `echo`).
pub fn log_auto_to_file(echo: bool) {
    log_to_file(auto_log_path(), echo);
}

/// Sends `say!` output to a log file (and the console when `echo`).
pub fn log_to_file(path: PathBuf, echo: bool) {
    crate::log::set_sink(move |line: &str| {
        use std::io::Write;
        if echo {
            println!("{line}");
        }
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // Keep the log small: drop the older half past 512 KB.
        if std::fs::metadata(&path).map(|m| m.len() > 512_000).unwrap_or(false) {
            if let Ok(t) = std::fs::read_to_string(&path) {
                let mut cut = t.len() / 2;
                while !t.is_char_boundary(cut) {
                    cut += 1;
                }
                let rest = &t[cut..];
                let rest = rest.find('\n').map(|i| &rest[i + 1..]).unwrap_or(rest);
                let _ = std::fs::write(&path, rest);
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M"), line.trim());
        }
    });
}

/// Entry point for the scheduled task (`--auto`).
pub fn run_auto_mode(echo: bool) {
    log_auto_to_file(echo);
    if let Err(e) = auto_backup() {
        say!("{AUTO_FAILED} {e:#}");
    }
}

/// The program the scheduled task should start: the window exe (no console flashing).
fn auto_exe() -> Result<PathBuf> {
    let me = std::env::current_exe()?;
    let dir = me.parent().context("no exe folder")?;
    for name in ["savevault-gui.exe", "SaveVault.exe"] {
        let p = dir.join(name);
        if p.exists() && !p.file_name().unwrap().eq_ignore_ascii_case(me.file_name().unwrap()) {
            return Ok(p);
        }
    }
    Ok(me)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Turns automatic backups on (every `hours`) or off (0), through Windows Task Scheduler.
pub fn set_auto(cfg: &mut Config, hours: u32) -> Result<()> {
    use std::process::{Command, Stdio};
    if !cfg!(windows) {
        return set_auto_systemd(cfg, hours);
    }
    if hours == 0 {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        cfg.auto_hours = 0;
        cfg.save()?;
        say!("Automatic backups are off.");
        return Ok(());
    }
    let exe = auto_exe()?;
    let workdir = exe.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let start = (chrono::Local::now() + chrono::Duration::minutes(15)).format("%Y-%m-%dT%H:%M:%S");
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>SaveVault: backs up game saves that changed.</Description></RegistrationInfo>
  <Triggers>
    <TimeTrigger>
      <Repetition><Interval>PT{hours}H</Interval><StopAtDurationEnd>false</StopAtDurationEnd></Repetition>
      <StartBoundary>{start}</StartBoundary>
      <Enabled>true</Enabled>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT2H</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{cmd}</Command><Arguments>--auto</Arguments><WorkingDirectory>{wd}</WorkingDirectory></Exec>
  </Actions>
</Task>
"#,
        user = xml_escape(&user),
        cmd = xml_escape(&exe.display().to_string()),
        wd = xml_escape(&workdir),
    );
    // Task Scheduler wants UTF-16 with a BOM.
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let tmp = std::env::temp_dir().join(format!("savevault-task-{}.xml", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    let out = Command::new("schtasks")
        .args(["/Create", "/TN", TASK_NAME, "/F", "/XML"])
        .arg(&tmp)
        .output()
        .context("couldn't run schtasks")?;
    let _ = std::fs::remove_file(&tmp);
    if !out.status.success() {
        bail!("Task Scheduler refused: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    cfg.auto_hours = hours;
    cfg.save()?;
    say!("Automatic backups are on: every {hours} hours (first one in 15 minutes), into {}", cfg.backup_root().display());
    Ok(())
}

/// Where this user's own systemd units live.
pub(crate) fn systemd_dir() -> Result<PathBuf> {
    Ok(dirs::config_dir().context("no config folder")?.join("systemd").join("user"))
}

pub(crate) fn systemctl(args: &[&str]) -> Result<()> {
    let out = std::process::Command::new("systemctl").arg("--user").args(args).output().context("couldn't run systemctl (no systemd?)")?;
    if !out.status.success() {
        bail!("systemctl {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// A program path for `ExecStart=`: in double quotes, `\` and `"` escaped, `%` doubled.
pub(crate) fn systemd_quote(path: &Path) -> String {
    format!("\"{}\"", path.display().to_string().replace('\\', r"\\").replace('"', "\\\"").replace('%', "%%"))
}

/// Linux: automatic backups through a systemd user timer (`savevault-auto.timer`).
fn set_auto_systemd(cfg: &mut Config, hours: u32) -> Result<()> {
    let dir = systemd_dir()?;
    let (service, timer) = (dir.join("savevault-auto.service"), dir.join("savevault-auto.timer"));
    if hours == 0 {
        let _ = systemctl(&["disable", "--now", "savevault-auto.timer"]);
        let _ = std::fs::remove_file(&timer);
        let _ = std::fs::remove_file(&service);
        let _ = systemctl(&["daemon-reload"]);
        cfg.auto_hours = 0;
        cfg.save()?;
        say!("Automatic backups are off.");
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    let exe = systemd_quote(&std::env::current_exe()?);
    std::fs::write(
        &service,
        format!("[Unit]\nDescription=SaveVault: back up game saves that changed\n\n[Service]\nType=oneshot\nExecStart={exe} --auto\n"),
    )?;
    // First run 15 minutes after login (or after turning it on), then every `hours`.
    std::fs::write(
        &timer,
        format!("[Unit]\nDescription=SaveVault automatic backups every {hours} hours\n\n[Timer]\nOnActiveSec=15min\nOnUnitActiveSec={hours}h\n\n[Install]\nWantedBy=timers.target\n"),
    )?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "savevault-auto.timer"])?;
    systemctl(&["restart", "savevault-auto.timer"])?; // picks up a new interval
    cfg.auto_hours = hours;
    cfg.save()?;
    say!("Automatic backups are on: every {hours} hours (first one in 15 minutes), into {}", cfg.backup_root().display());
    Ok(())
}

// ------------------------------------------------ backup location

#[cfg(windows)]
fn drive_of(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(l), Some(':')) if l.is_ascii_alphabetic() => Some(format!("{}:", l.to_ascii_uppercase())),
        _ => None,
    }
}

#[cfg(windows)]
pub fn system_drive() -> String {
    std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase()
}

/// True when `p` is on the system drive (Windows: the Windows drive; Linux: the disk holding `/`).
pub fn on_system_drive(p: &Path) -> bool {
    #[cfg(windows)]
    return drive_of(p).is_none_or(|d| d == system_drive());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // The folder may not exist yet: look at the nearest part that does.
        let dev = |p: &Path| p.ancestors().find_map(|a| std::fs::metadata(a).ok()).map(|m| m.dev());
        dev(p).is_none_or(|d| Some(d) == dev(Path::new("/")))
    }
}

/// True when backups sit on the Windows drive, next to the saves they protect.
pub fn backups_on_system_drive(cfg: &Config) -> bool {
    on_system_drive(&cfg.backup_root())
}

/// Suggested backup folders on the other drives.
pub fn other_drive_folders() -> Vec<String> {
    #[cfg(windows)]
    let drives: Vec<PathBuf> = {
        let sys = system_drive();
        (b'D'..=b'Z').map(|c| format!("{}:", c as char)).filter(|d| *d != sys).map(|d| PathBuf::from(format!("{d}\\"))).collect()
    };
    // Linux: disks mounted where desktops put them.
    #[cfg(unix)]
    let drives: Vec<PathBuf> = {
        let user = std::env::var("USER").unwrap_or_default();
        [format!("/media/{user}"), format!("/run/media/{user}"), "/mnt".into()]
            .iter()
            .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()))
            .filter(|p| !on_system_drive(p))
            .collect()
    };
    drives.into_iter().filter(|d| d.exists()).map(|d| d.join("SaveVault Backups").display().to_string()).collect()
}

/// Changes the backups folder and moves the backups that were in the old one.
pub fn change_backup_dir(cfg: &mut Config, path: &str, move_old: bool) -> Result<()> {
    let old = cfg.backup_root();
    set_dir(cfg, path)?;
    let new = cfg.backup_root();
    if move_old {
        let n = vault::move_backups(&old, &new)?;
        if n > 0 {
            say!("Moved {n} backup(s) from {} to {}", old.display(), new.display());
        }
    }
    adopt_vault(cfg)?;
    if cfg.auto_hours > 0 {
        say!("Automatic backups now go to {}", new.display());
    }
    Ok(())
}

/// "Last hope", e.g. before reinstalling Windows: backs up every game, moves the backups off the
/// Windows drive if they're on it, and copies SaveVault itself (portable, with these settings) to
/// `<dest>\SaveVault`. Returns that folder.
pub fn last_hope(cfg: &mut Config, ctx: &mut Ctx, dest: &Path) -> Result<PathBuf> {
    if on_system_drive(dest) {
        bail!("pick a folder on another drive, not the system drive");
    }
    let (mut ok, mut bad) = (0, 0);
    for g in cfg.games.clone() {
        match backup_one(cfg, ctx, &g.name, None, None) {
            Ok(true) => ok += 1,
            Ok(false) => {}
            Err(e) => {
                say!("{}: FAILED: {e:#}", g.name);
                bad += 1;
            }
        }
    }
    say!("{}", crate::tr!("Backed up {ok} game(s), {bad} failed", "انسوّى باكاب لـ {ok} لعبة، {bad} فشلت"));
    if backups_on_system_drive(cfg) {
        change_backup_dir(cfg, &dest.join("SaveVault Backups").display().to_string(), true)?;
    }
    let app = dest.join("SaveVault");
    std::fs::create_dir_all(&app).with_context(|| format!("can't create {}", app.display()))?;
    let me = std::env::current_exe()?;
    // Already running from that copy (Last hope again after a reinstall): it can't copy itself onto itself.
    let same = std::fs::canonicalize(&app).ok() == me.parent().and_then(|p| std::fs::canonicalize(p).ok());
    let copy = |from: &Path, name: &str| -> Result<()> {
        if same {
            return Ok(());
        }
        std::fs::copy(from, app.join(name)).with_context(|| format!("can't copy {} to {}", from.display(), app.display()))?;
        Ok(())
    };
    // Whichever exe runs this (window or command line), the copy's window is SaveVault(.exe).
    let (gui_name, cli_name) = (format!("SaveVault{}", std::env::consts::EXE_SUFFIX), format!("savevault-cli{}", std::env::consts::EXE_SUFFIX));
    let gui = me.with_file_name(&gui_name);
    copy(if gui.exists() { &gui } else { &me }, &gui_name)?;
    let cli = me.with_file_name(&cli_name);
    if cli.exists() {
        copy(&cli, &cli_name)?;
    }
    if db::location().exists() {
        copy(&db::location(), "games-db.json")?;
    }
    // savevault.toml next to the exe = portable mode with the same games and backups folder.
    std::fs::write(app.join("savevault.toml"), toml::to_string_pretty(&*cfg)?)?;
    if !cfg.mirror_key.is_empty() {
        say!("{}", crate::tr!(
            "Note: on a new Windows the second-copy password has to be typed again (Settings > Second copy).",
            "ملاحظة: بالويندوز الجديد لازم تكتب كلمة سر النسخة الثانية مرة ثانية (الإعدادات ← النسخة الثانية)."
        ));
    }
    say!("{}", crate::tr!(
        "Last hope done: SaveVault is in {}. After reinstalling Windows, open SaveVault.exe from there and press Restore all.",
        "خلص الأمل الأخير: SaveVault صار بـ {}. بعد ما تنصّب الويندوز، افتح SaveVault.exe من هناك ودوس ريستور للكل.",
        app.display()
    ));
    Ok(app)
}

pub fn set_dir(cfg: &mut Config, path: &str) -> Result<()> {
    let p = paths::expand(path);
    std::fs::create_dir_all(&p).with_context(|| format!("can't create {}", p.display()))?;
    cfg.backup_dir = Some(paths::tokenize(&p));
    cfg.save()?;
    say!("Backups now go to {}", p.display());
    Ok(())
}

pub fn add_root(cfg: &mut Config, path: &str) -> Result<()> {
    let p = paths::expand(path);
    if !p.is_dir() {
        bail!("{} isn't a folder", p.display());
    }
    let t = paths::tokenize(&p);
    if !cfg.roots.contains(&t) {
        cfg.roots.push(t);
        cfg.save()?;
    }
    say!("Games installed in {} will be found now.", p.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn online_game_gets_no_backup() {
        let t = std::env::temp_dir().join(format!("sv-online-{}", std::process::id()));
        std::fs::create_dir_all(t.join("saves")).unwrap();
        std::fs::write(t.join("saves").join("a.sav"), "x").unwrap();
        let mut cfg = crate::config::Config { backup_dir: Some(t.join("backups").display().to_string()), ..Default::default() };
        for name in ["Fortnite", "My Game"] {
            cfg.games.push(crate::config::Game { name: name.into(), path: t.join("saves").display().to_string(), ..Default::default() });
        }
        let mut ctx = super::Ctx::default();
        assert!(!super::backup_one(&cfg, &mut ctx, "Fortnite", None, None).unwrap());
        assert!(!super::backup_if_changed(&cfg, &mut ctx, "Fortnite", None).unwrap());
        assert!(crate::vault::list_backups(&cfg.backup_root(), "Fortnite").is_empty());
        // "Back up anyway" lifts the rule for that game.
        cfg.games[0].backup_online = true;
        assert!(super::backup_one(&cfg, &mut ctx, "Fortnite", None, None).unwrap());
        assert!(super::backup_one(&cfg, &mut ctx, "My Game", None, None).unwrap());
        assert_eq!(crate::vault::list_backups(&cfg.backup_root(), "My Game").len(), 1);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn restore_some_files_leaves_the_rest() {
        use std::fs;
        for plain in [false, true] {
            let t = std::env::temp_dir().join(format!("sv-pick-{}-{plain}", std::process::id()));
            let saves = t.join("saves");
            fs::create_dir_all(saves.join("sub")).unwrap();
            fs::write(saves.join("a.sav"), "old").unwrap();
            fs::write(saves.join("sub").join("b.sav"), "old").unwrap();
            let mut cfg = crate::config::Config { backup_dir: Some(t.join("backups").display().to_string()), plain_zips: plain, ..Default::default() };
            cfg.games.push(crate::config::Game { name: "G".into(), path: saves.display().to_string(), ..Default::default() });
            let mut ctx = super::Ctx::default();
            assert!(super::backup_one(&cfg, &mut ctx, "G", None, None).unwrap());
            fs::write(saves.join("a.sav"), "new").unwrap();
            fs::write(saves.join("sub").join("b.sav"), "new").unwrap();
            fs::write(saves.join("c.sav"), "new").unwrap();

            let zip = crate::vault::list_backups(&cfg.backup_root(), "G")[0].path.clone();
            let keys = crate::vault::backup_files(&zip).unwrap().into_iter().filter(|f| f.label == "a.sav").map(|f| f.key).collect();
            super::restore_files(&cfg, &mut ctx, &zip, None, false, Some(&keys)).unwrap();
            assert_eq!(fs::read_to_string(saves.join("a.sav")).unwrap(), "old");
            assert_eq!(fs::read_to_string(saves.join("sub").join("b.sav")).unwrap(), "new");
            assert!(saves.join("c.sav").exists(), "a folder game isn't cleared for a few files");

            // By age: everything but the newest goes (0 days = older than now).
            let root = cfg.backup_root();
            assert_eq!(crate::vault::list_backups(&root, "G").len(), 2); // + the safety backup
            assert_eq!(crate::vault::prune_older(&root, "G", 0).unwrap(), 1);
            assert_eq!(crate::vault::prune_older(&root, "G", 0).unwrap(), 0);
            assert_eq!(crate::vault::list_backups(&root, "G").len(), 1);
            let _ = fs::remove_dir_all(&t);
        }
    }
}
