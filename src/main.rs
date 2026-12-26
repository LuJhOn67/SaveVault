use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use savevault::*;
use std::path::PathBuf;

use savevault::config::Config;

#[derive(Parser)]
#[command(name = "savevault", version, about = "Back up game saves, move them anywhere, and put them back.\nRun with no arguments for the menu.")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// List registered games and their backups
    List,
    /// Find every installed game whose saves are on this PC (uses the game database)
    Detect {
        /// Add all of them
        #[arg(long)]
        add: bool,
        /// Also show online-only games (their progress is on servers, so they're hidden)
        #[arg(long)]
        all: bool,
    },
    /// Add a game. With only a name it's looked up in the game database; with a path, that folder/file is used
    Add { name: String, path: Option<String> },
    /// Unregister a game (its backups stay on disk)
    Remove { name: String },
    /// Back up one game, or every game with --all
    Backup {
        name: Option<String>,
        #[arg(long)]
        all: bool,
        /// Write the backup to this folder instead of the backups folder
        #[arg(long)]
        dest: Option<PathBuf>,
        /// A short note added to the file name, e.g. "before-boss"
        #[arg(long)]
        note: Option<String>,
        /// Skip games whose saves haven't changed since a backup
        #[arg(long)]
        changed_only: bool,
        /// Back up the games running right now (to bind to a key in your desktop's settings)
        #[arg(long, conflicts_with_all = ["name", "all"])]
        running: bool,
    },
    /// Put a backup back (the game's newest one, unless --pick or --file)
    Restore {
        name: Option<String>,
        /// Every game's newest backup, back where the games read them
        #[arg(long)]
        all: bool,
        /// Which backup: 1 = newest, 2 = the one before...
        #[arg(long, default_value_t = 1)]
        pick: usize,
        /// Restore this zip file directly
        #[arg(long)]
        file: Option<PathBuf>,
        /// Extract to this folder instead of where the game reads it (nothing gets deleted)
        #[arg(long)]
        to: Option<PathBuf>,
        /// Keep files at the save location that aren't in the backup
        #[arg(long)]
        merge: bool,
        /// Restore even if the game seems to be running
        #[arg(long)]
        force: bool,
        /// Only this file (its name as `diff` shows it). Repeat for more files.
        #[arg(long, conflicts_with = "all")]
        only: Vec<String>,
    },
    /// Look for save folders by guessing (for games the database doesn't know)
    Scan,
    /// The game database
    Db {
        #[command(subcommand)]
        cmd: DbCmd,
    },
    /// Bring a backup .zip (from another PC, USB...) into the backups folder
    Import { zip: PathBuf },
    /// Copy a game's newest backup (or --all) to a folder
    Export {
        name: String,
        dest: PathBuf,
        #[arg(long)]
        all: bool,
    },
    /// Delete old backups of a game, keeping the newest N
    Prune {
        name: String,
        #[arg(long)]
        keep: usize,
    },
    /// Change where backups are stored
    SetDir {
        path: String,
        /// Also move the existing backups there
        #[arg(long = "move")]
        move_old: bool,
    },
    /// Automatic backups through Windows Task Scheduler
    Auto {
        #[command(subcommand)]
        cmd: AutoCmd,
    },
    /// Keep only the newest N backups per game after each backup (0 = keep all)
    SetKeep { n: usize },
    /// Delete backups older than N days after each backup; the newest one always stays (0 = off)
    SetKeepDays { days: u32 },
    /// Add a folder where you install games (Steam, Epic and GOG are found on their own)
    AddRoot { path: String },
    /// Back up each game right after it closes (a helper icon next to the clock, starts with Windows)
    Watch {
        #[command(subcommand)]
        cmd: WatchCmd,
    },
    /// Tell SaveVault which program is the game (only needed for games added by folder), so it knows when it runs
    SetExe { name: String, exe: String },
    /// Plain zip backups (true) or snapshots that only store changed files (false, default)
    SetPlain {
        #[arg(action = clap::ArgAction::Set)]
        on: bool,
    },
    /// Which of your games are running now
    Running,
    /// Souls games: Steam accounts and save folders; move a save to another account (`souls` alone lists)
    Souls {
        #[command(subcommand)]
        cmd: Option<SoulsCmd>,
    },
    /// Copy saves from one Switch or 3DS emulator to another (Yuzu -> Eden, Ryujinx -> Eden, Citra -> Azahar...). Alone it lists them
    EmuMove {
        /// Number from the list
        from: Option<usize>,
        /// Number from the list
        to: Option<usize>,
        /// Switch profile to take saves from (any start of its ID; default: the one with the most games)
        #[arg(long)]
        from_profile: Option<String>,
        /// Switch profile to put saves into (any start of its ID; default: the one with the most games)
        #[arg(long)]
        to_profile: Option<String>,
    },
    /// Read every backup and make sure it can be restored (one game, or --all)
    Check {
        name: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// What changed between two backups of a game (1 = newest). Without B: compared with the saves now
    Compare { name: String, a: usize, b: Option<usize> },
    /// A second folder (USB, OneDrive...) or rclone remote ("gdrive:SaveVault") that gets a .zip copy of every new backup. "off" turns it off
    Mirror {
        path: String,
        /// Lock the copies with this password (AES-256; 7-Zip opens them). "" removes it
        #[arg(long)]
        password: Option<String>,
    },
    /// Copy every backup that has no second copy yet
    MirrorAll,
    /// Before reinstalling Windows: back up every game, get the backups off the Windows drive,
    /// and copy SaveVault (portable, same settings) to <dest>\SaveVault
    LastHope { dest: PathBuf },
    /// Back up a game even though it counts as online-only (on/off)
    BackupOnline {
        name: String,
        #[arg(action = clap::ArgAction::Set)]
        on: bool,
    },
    /// Ctrl+Shift+F5 backs up the game you're playing (on/off)
    Hotkey {
        #[arg(action = clap::ArgAction::Set)]
        on: bool,
    },
}

#[derive(Subcommand)]
enum WatchCmd {
    On,
    Off,
    Status,
    /// Watch in this console (for testing; the helper icon normally does this)
    Run,
}

#[derive(Subcommand)]
enum SoulsCmd {
    /// Copy a game's save into another account's folder (default: the signed-in account)
    Move {
        /// e.g. EldenRing, Nightreign, DarkSoulsIII, Sekiro
        game: String,
        /// SteamID64 (or account id) the save is under now
        #[arg(long)]
        from: Option<u64>,
        /// SteamID64 to move it to (default: signed-in account)
        #[arg(long)]
        to: Option<u64>,
        /// Also change the Steam ID inside the save (Elden Ring, Nightreign, Dark Souls III, Sekiro)
        #[arg(long)]
        swap: bool,
    },
    /// Change the Steam ID inside one save file (a copy of the original is kept)
    Swap {
        file: PathBuf,
        /// The ID inside it now (default: read from the file)
        #[arg(long)]
        from: Option<u64>,
        /// New SteamID64 (default: signed-in account)
        #[arg(long)]
        to: Option<u64>,
        /// Write here instead of changing the file
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum AutoCmd {
    /// Back up changed games every N hours (default 12)
    On {
        #[arg(long, default_value_t = 12)]
        hours: u32,
    },
    Off,
    /// Do an automatic backup right now
    Run,
    Status,
}

#[derive(Subcommand)]
enum DbCmd {
    /// Download the newest game database
    Update,
    /// Search games by name
    Search { query: String },
    /// Show where a game keeps its saves, and what's on this PC
    Show { name: String },
}

fn main() {
    if std::env::args().any(|a| a == "--auto") {
        run_auto_mode(true);
        return;
    }
    let cli = Cli::parse();
    let result = match cli.cmd {
        None => menu::run(),
        Some(cmd) => run(cmd),
    };
    if let Err(e) = result {
        eprintln!("Error: {e:#}");
        std::process::exit(1);
    }
}

fn run(cmd: Cmd) -> Result<()> {
    let mut cfg = Config::load()?;
    let mut ctx = Ctx::default();
    match cmd {
        Cmd::List => list(&cfg, &mut ctx),
        Cmd::Detect { add, all } => {
            let mut found = detect(&cfg, &mut ctx)?;
            let hidden = found.iter().filter(|d| d.online).count();
            if !all {
                found.retain(|d| !d.online);
            }
            print_detected(&cfg, &found);
            if hidden > 0 && !all {
                println!("({hidden} online-only game(s) hidden; their progress is on servers. --all shows them)");
            }
            if add {
                let names: Vec<String> = found.iter().map(|d| d.name.clone()).collect();
                add_db_games(&mut cfg, &names)?;
            }
        }
        Cmd::Add { name, path: Some(path) } => add_game(&mut cfg, &name, &path)?,
        Cmd::Add { name, path: None } => {
            let (db, _) = ctx.both(&cfg)?;
            let g = match db.get(&name) {
                Some(g) => g.name.clone(),
                None => {
                    let hits = db.search(&name, 15);
                    match hits.len() {
                        0 => bail!("{name} isn't in the game database. Add it with a path: savevault add \"{name}\" <save folder>"),
                        1 => hits[0].name.clone(),
                        _ => {
                            println!("Which one? Use the exact name:");
                            for h in hits {
                                println!("  {}", h.name);
                            }
                            return Ok(());
                        }
                    }
                }
            };
            add_db_games(&mut cfg, &[g])?;
        }
        Cmd::Remove { name } => remove_game(&mut cfg, &name)?,
        Cmd::Backup { name, all, dest, mut note, mut changed_only, running } => {
            let names: Vec<String> = if running {
                savevault::i18n::set_arabic(cfg.lang == "ar"); // the notification follows the window's language
                changed_only = true; // pressing the key twice mustn't make two backups
                note.get_or_insert_with(|| "quick".into());
                let marks = watch::game_marks(&cfg, &mut ctx);
                // Not browsers: one is nearly always open, and an open browser can't be backed up.
                let games: Vec<String> = watch::running_games(&marks).into_iter().filter(|g| savevault::browsers::programs(g).is_empty()).collect();
                if games.is_empty() {
                    let title = tr!("No game is running", "ماكو لعبة شغّالة");
                    helper::desktop_notify(&title, &tr!("Nothing was backed up.", "ما انسوى أي باكاب."));
                    bail!("none of your games are running");
                }
                games
            } else if all {
                cfg.games.iter().map(|g| g.name.clone()).collect()
            } else {
                vec![name.context("give a game name, or --all")?]
            };
            if names.is_empty() {
                bail!("no games added yet (try: savevault detect --add)");
            }
            let (mut saved, mut failed) = (vec![], 0);
            for n in &names {
                let r = if changed_only && dest.is_none() {
                    backup_if_changed(&cfg, &mut ctx, n, note.as_deref()).map(|done| {
                        if done {
                            saved.push(n.clone());
                        } else {
                            println!("  {n}: unchanged");
                        }
                    })
                } else {
                    backup_one(&cfg, &mut ctx, n, dest.as_deref(), note.as_deref()).map(|done| {
                        if done {
                            saved.push(n.clone());
                        }
                    })
                };
                if let Err(e) = r {
                    eprintln!("  {n}: FAILED: {e:#}");
                    if running {
                        helper::desktop_notify(&tr!("Couldn't back up {n}", "ما كدرت أسوي باكاب لـ {n}"), &format!("{e:#}"));
                    }
                    failed += 1;
                }
            }
            // Run from a key press there's no terminal to read, so say it on the desktop.
            if running && failed == 0 {
                if saved.is_empty() {
                    // Unchanged, or an online-only game that's skipped: don't claim it was saved now.
                    let games = names.join(", ");
                    helper::desktop_notify(&tr!("No new backup", "ماكو باكاب جديد"), &tr!("Nothing to save: {games}", "ماكو شي جديد ينحفظ: {games}"));
                } else {
                    let games = saved.join(", ");
                    helper::desktop_notify(&tr!("Saved: {games}", "انحفظ: {games}"), "");
                }
            }
            if failed > 0 {
                bail!("{failed} of {} backups failed", names.len());
            }
        }
        Cmd::Restore { all: true, force, .. } => {
            adopt_vault(&mut cfg)?;
            if !force {
                let marks = watch::game_marks(&cfg, &mut ctx);
                let running = watch::running_games(&marks);
                if !running.is_empty() {
                    bail!("close these first (or add --force): {}", running.into_iter().collect::<Vec<_>>().join(", "));
                }
            }
            restore_all(&cfg, &mut ctx)?;
        }
        Cmd::Restore { name, pick, file, to, merge, force, only, .. } => {
            let zip = match (file, name) {
                (Some(f), _) => f,
                (None, Some(n)) => {
                    let game = cfg.find(&n).with_context(|| format!("no game called {n}"))?;
                    let list = vault::list_backups(&cfg.backup_root(), &game.name);
                    let b = list.get(pick.max(1) - 1).with_context(|| {
                        format!("{} has {} backup(s), there is no #{pick}", game.name, list.len())
                    })?;
                    b.path.clone()
                }
                (None, None) => bail!("give a game name or --file <zip>"),
            };
            if to.is_none() && !force {
                let game = vault::read_manifest(&zip)?.game;
                if watch::is_running(&cfg, &mut ctx, &game) {
                    bail!("{game} is running. Close it first, or add --force");
                }
            }
            let keys = if only.is_empty() {
                None
            } else {
                let files = vault::backup_files(&zip)?;
                let mut keys = std::collections::HashSet::new();
                for want in &only {
                    let f = files.iter().find(|f| f.label.eq_ignore_ascii_case(want));
                    keys.insert(f.with_context(|| format!("the backup has no file called {want}"))?.key.clone());
                }
                Some(keys)
            };
            restore_files(&cfg, &mut ctx, &zip, to.as_deref(), merge, keys.as_ref())?;
        }
        Cmd::Check { name, all } => {
            let names: Vec<String> = if all {
                cfg.games.iter().map(|g| g.name.clone()).collect()
            } else {
                let n = name.context("give a game name, or --all")?;
                vec![cfg.find(&n).with_context(|| format!("no game called {n}"))?.name.clone()]
            };
            let (_, bad) = check_backups(&cfg, &names);
            if bad > 0 {
                bail!("{bad} broken backup(s)");
            }
        }
        Cmd::Compare { name, a, b } => {
            let game = cfg.find(&name).with_context(|| format!("no game called {name}"))?.clone();
            let list = vault::list_backups(&cfg.backup_root(), &game.name);
            let pick = |n: usize| list.get(n.max(1) - 1).with_context(|| format!("{} has {} backup(s), there is no #{n}", game.name, list.len()));
            let first = pick(a)?;
            let (old, new) = match b {
                Some(b) => {
                    let second = pick(b)?;
                    // list is newest first: the higher number is older
                    let (o, n) = if b > a { (second, first) } else { (first, second) };
                    println!("From {} to {}:", vault::fmt_created(&o.manifest.created), vault::fmt_created(&n.manifest.created));
                    (vault::backup_files(&o.path)?, vault::backup_files(&n.path)?)
                }
                None => {
                    println!("From {} to the saves now:", vault::fmt_created(&first.manifest.created));
                    let src = sources(&cfg, &mut ctx, &game)?;
                    (vault::backup_files(&first.path)?, vault::current_files(&src)?)
                }
            };
            let d = vault::diff(&old, &new);
            for (kind, file, before, after) in &d.changes {
                let k = match kind {
                    vault::Change::Added => "new    ",
                    vault::Change::Changed => "changed",
                    vault::Change::Removed => "deleted",
                };
                println!("  {k}  {file}  ({} -> {})", vault::fmt_size(*before), vault::fmt_size(*after));
            }
            println!("{} changed, {} the same", d.changes.len(), d.same);
        }
        Cmd::Mirror { path, password } => {
            if let Some(pw) = password {
                cfg.set_password(&pw)?;
                cfg.save()?;
                println!("{}", if pw.is_empty() { "Password removed." } else { "Password set: new copies are locked." });
            }
            set_mirror(&mut cfg, if path.eq_ignore_ascii_case("off") { "" } else { &path })?;
        }
        Cmd::MirrorAll => {
            mirror_all(&cfg)?;
        }
        Cmd::LastHope { dest } => {
            last_hope(&mut cfg, &mut ctx, &dest)?;
        }
        Cmd::Hotkey { on } => helper::set_hotkey(&mut cfg, on)?,
        Cmd::BackupOnline { name, on } => set_backup_online(&mut cfg, &name, on)?,
        Cmd::Scan => {
            for (i, c) in scan::scan().iter().enumerate() {
                println!(
                    "{:>3}) {}  [{} files, {}, changed {}]\n     {}",
                    i + 1,
                    c.label,
                    c.files,
                    vault::fmt_size(c.bytes),
                    scan::fmt_time(c.modified),
                    c.path.display()
                );
            }
        }
        Cmd::Db { cmd } => match cmd {
            DbCmd::Update => {
                println!("Downloading the game database...");
                let d = db::update()?;
                println!("Game database ready: {} games.", d.games.len());
            }
            DbCmd::Search { query } => {
                let (db, env) = ctx.both(&cfg)?;
                let hits = db.search(&query, 30);
                if hits.is_empty() {
                    println!("No game matches \"{query}\".");
                }
                for g in hits {
                    let s = env.resolve(g);
                    println!("  {}{}", g.name, if found_any(&s) { "  [saves found on this PC]" } else { "" });
                }
            }
            DbCmd::Show { name } => {
                let (db, env) = ctx.both(&cfg)?;
                let g = db
                    .get(&name)
                    .or_else(|| db.search(&name, 1).into_iter().next())
                    .with_context(|| format!("{name} isn't in the game database"))?;
                println!("{}", g.name);
                println!("Where it keeps saves:");
                for f in &g.files {
                    println!("  {f}");
                }
                for r in &g.registry {
                    println!("  registry: {r}");
                }
                if let Some(d) = env.find_install_dir(g) {
                    println!("Installed at: {}", d.display());
                }
                let s = env.resolve(g);
                println!("Found on this PC:");
                print_sources(&s);
            }
        },
        Cmd::Import { zip } => import_one(&mut cfg, &zip)?,
        Cmd::Export { name, dest, all } => {
            let game = cfg.find(&name).with_context(|| format!("no game called {name}"))?;
            for p in vault::export(&cfg.backup_root(), &game.name, &dest, all)? {
                println!("Copied {}", p.display());
            }
        }
        Cmd::Prune { name, keep } => {
            let game = cfg.find(&name).with_context(|| format!("no game called {name}"))?;
            let n = vault::prune(&cfg.backup_root(), &game.name, keep)?;
            println!("Deleted {n} old backup(s) of {}", game.name);
        }
        Cmd::SetDir { path, move_old } => change_backup_dir(&mut cfg, &path, move_old)?,
        Cmd::Auto { cmd } => match cmd {
            AutoCmd::On { hours } => set_auto(&mut cfg, hours.max(1))?,
            AutoCmd::Off => set_auto(&mut cfg, 0)?,
            AutoCmd::Run => run_auto_mode(true),
            AutoCmd::Status => {
                if cfg.auto_hours > 0 {
                    println!("On: every {} hours, into {}", cfg.auto_hours, cfg.backup_root().display());
                } else {
                    println!("Off");
                }
                println!("Last run: {}", last_auto_run().unwrap_or_else(|| "never".into()));
            }
        },
        Cmd::SetKeep { n } => {
            cfg.keep = n;
            cfg.save()?;
            println!("Keep: {}", if n == 0 { "all backups".into() } else { format!("newest {n} per game") });
        }
        Cmd::SetKeepDays { days } => {
            cfg.keep_days = days;
            cfg.save()?;
            println!("Keep by age: {}", if days == 0 { "off".into() } else { format!("delete backups older than {days} days") });
        }
        Cmd::AddRoot { path } => add_root(&mut cfg, &path)?,
        Cmd::Watch { cmd } => match cmd {
            WatchCmd::On => helper::set_watch(&mut cfg, true)?,
            WatchCmd::Off => helper::set_watch(&mut cfg, false)?,
            WatchCmd::Run => {
                if !cfg.watch {
                    cfg.watch = true;
                    cfg.save()?;
                }
                let on_event = |e: watch::Event| match e {
                    watch::Event::Started(g) => println!("{g} started"),
                    watch::Event::BackedUp(g) => println!("{g} closed: backed up"),
                    watch::Event::Unchanged(g) => println!("{g} closed: saves didn't change"),
                    watch::Event::Failed(g, e) => println!("{g} closed: backup FAILED: {e}"),
                };
                watch::watch_loop(&|| false, &on_event)?;
            }
            WatchCmd::Status => {
                println!("Back up when a game closes: {}", if cfg.watch { "on" } else { "off" });
                println!("Helper running: {}", if helper::is_running() { "yes" } else { "no" });
                println!("Starts when you log in: {}", if helper::autostart_on() { "yes" } else { "no" });
                let marks = watch::game_marks(&cfg, &mut ctx);
                println!("Games it can see start and stop: {} of {}", marks.len(), cfg.games.len());
                for (n, m) in &marks {
                    println!("  {n}: {}", m.display());
                }
            }
        },
        Cmd::SetExe { name, exe } => set_exe(&mut cfg, &name, &exe)?,
        Cmd::SetPlain { on } => {
            cfg.plain_zips = on;
            cfg.save()?;
            println!("{}", if on { "New backups are full zip files." } else { "New backups only store files that changed." });
        }
        Cmd::Souls { cmd: None } => {
            for l in savevault::souls::report() {
                println!("{l}");
            }
        }
        Cmd::Souls { cmd: Some(SoulsCmd::Move { game, from, to, swap }) } => savevault::souls::move_save(&game, from, to, swap)?,
        Cmd::Souls { cmd: Some(SoulsCmd::Swap { file, from, to, out }) } => {
            let to = match to {
                Some(t) => t,
                None => savevault::souls::active_account().context("couldn't tell which Steam account is signed in; use --to <SteamID64>")?,
            };
            savevault::souls::swap_file(&file, to, from, out.as_deref(), true)?;
        }
        Cmd::EmuMove { from, to, from_profile, to_profile } => {
            let list = savevault::emulators::installs(&cfg);
            match (from, to) {
                (Some(f), Some(t)) => {
                    let pick = |n: usize| list.get(n.wrapping_sub(1)).with_context(|| format!("no emulator number {n} (emu-move alone lists them)"));
                    savevault::emulators::move_saves(pick(f)?, pick(t)?, &cfg.backup_root(), from_profile.as_deref(), to_profile.as_deref())?;
                }
                _ => {
                    for l in savevault::emulators::report(&list) {
                        println!("{l}");
                    }
                    println!("savevault emu-move <from> <to>");
                }
            }
        }
        Cmd::Running => {
            let marks = watch::game_marks(&cfg, &mut ctx);
            let r = watch::running_games(&marks);
            if r.is_empty() {
                println!("None of your games are running.");
            }
            for g in r {
                println!("  {g}");
            }
        }
    }
    Ok(())
}

