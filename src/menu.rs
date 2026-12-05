//! The menu you get when you double-click the exe.

use anyhow::Result;
use std::io::{self, Write};
use std::path::PathBuf;

use crate::{config::Config, db, paths, scan, vault, Ctx};

fn ask(msg: &str) -> String {
    print!("{msg}");
    let _ = io::stdout().flush();
    let mut s = String::new();
    if io::stdin().read_line(&mut s).unwrap_or(0) == 0 {
        std::process::exit(0); // stdin closed
    }
    s.trim().to_string()
}

fn ask_num(msg: &str, max: usize) -> Option<usize> {
    match ask(msg).parse::<usize>() {
        Ok(n) if n >= 1 && n <= max => Some(n - 1),
        _ => None,
    }
}

/// "1,3,5-8" or "all" -> zero-based indexes.
fn ask_many(msg: &str, max: usize) -> Vec<usize> {
    let s = ask(msg).to_lowercase();
    if s == "all" || s == "a" {
        return (0..max).collect();
    }
    let mut v = Vec::new();
    for part in s.split([',', ' ']).filter(|p| !p.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
            for n in a.min(b)..=a.max(b) {
                if n >= 1 && n <= max && !v.contains(&(n - 1)) {
                    v.push(n - 1);
                }
            }
        }
    }
    v
}

fn yes(msg: &str) -> bool {
    matches!(ask(msg).to_lowercase().as_str(), "y" | "yes")
}

fn pick_game(cfg: &Config) -> Option<String> {
    if cfg.games.is_empty() {
        println!("No games yet. Add some first (4, 5 or 6).");
        return None;
    }
    for (i, g) in cfg.games.iter().enumerate() {
        println!("{:>3}) {}", i + 1, g.name);
    }
    ask_num("Game number: ", cfg.games.len()).map(|i| cfg.games[i].name.clone())
}

pub fn run() -> Result<()> {
    let mut ctx = Ctx::default();
    loop {
        let mut cfg = Config::load()?;
        println!();
        println!("==== SaveVault: game save backups ====");
        println!("Backups folder: {}", cfg.backup_root().display());
        println!("  1) Back up a game");
        println!("  2) Back up ALL my games");
        println!("  3) Restore a backup");
        println!("  4) Find my installed games (database of 50,000+ games)");
        println!("  5) Add a game by name (e.g. Silent Hill 2)");
        println!("  6) Add a game by folder (type or drag its save folder)");
        println!("  7) Guess other save folders (games not in the database)");
        println!("  8) List my games and backups");
        println!("  9) Import a backup .zip (from USB / another PC)");
        println!(" 10) Export a backup to a folder");
        println!(" 11) Remove a game");
        println!(" 12) Settings (backups folder, keep, game folders, update database)");
        println!("  0) Exit");
        let choice = ask("> ");
        println!();
        let r = match choice.as_str() {
            "1" => backup(&cfg, &mut ctx),
            "2" => backup_all(&cfg, &mut ctx),
            "3" => restore(&cfg, &mut ctx),
            "4" => find_installed(&mut cfg, &mut ctx),
            "5" => add_by_name(&mut cfg, &mut ctx),
            "6" => add_by_folder(&mut cfg),
            "7" => scan_and_add(&mut cfg),
            "8" => {
                crate::list(&cfg, &mut ctx);
                Ok(())
            }
            "9" => {
                let p = paths::expand(&ask("Path of the .zip (you can drag it here): "));
                crate::import_one(&mut cfg, &p)
            }
            "10" => export(&cfg),
            "11" => match pick_game(&cfg) {
                Some(n) if yes(&format!("Remove {n} from the list? Backups stay on disk. (y/n): ")) => {
                    crate::remove_game(&mut cfg, &n)
                }
                _ => Ok(()),
            },
            "12" => settings(&mut cfg, &mut ctx),
            "0" | "q" | "exit" => return Ok(()),
            _ => Ok(()),
        };
        if let Err(e) = r {
            println!("Error: {e:#}");
        }
    }
}

fn backup(cfg: &Config, ctx: &mut Ctx) -> Result<()> {
    let Some(n) = pick_game(cfg) else { return Ok(()) };
    let note = ask("Note for this backup (Enter to skip): ");
    let dest = ask("Save to another folder? Enter = backups folder, or type/drag a folder: ");
    let dest = (!dest.is_empty()).then(|| paths::expand(&dest));
    crate::backup_one(cfg, ctx, &n, dest.as_deref(), (!note.is_empty()).then_some(note.as_str())).map(|_| ())
}

fn backup_all(cfg: &Config, ctx: &mut Ctx) -> Result<()> {
    if cfg.games.is_empty() {
        println!("No games yet. Try 4 to find your installed games.");
    }
    for g in &cfg.games {
        if let Err(e) = crate::backup_one(cfg, ctx, &g.name, None, None) {
            println!("  {}: FAILED: {e:#}", g.name);
        }
    }
    Ok(())
}

fn restore(cfg: &Config, ctx: &mut Ctx) -> Result<()> {
    println!("  1) Pick from a game's backups");
    println!("  2) Restore a .zip file from anywhere");
    let zip: PathBuf = match ask("> ").as_str() {
        "1" => {
            let Some(n) = pick_game(cfg) else { return Ok(()) };
            let list = vault::list_backups(&cfg.backup_root(), &n);
            if list.is_empty() {
                println!("{n} has no backups yet.");
                return Ok(());
            }
            crate::print_backups(&list);
            let Some(i) = ask_num("Backup number (1 = newest): ", list.len()) else { return Ok(()) };
            list[i].path.clone()
        }
        "2" => paths::expand(&ask("Path of the .zip (you can drag it here): ")),
        _ => return Ok(()),
    };
    let m = vault::read_manifest(&zip)?;
    println!("Backup of {} from {} ({} files)", m.game, vault::fmt_created(&m.created), m.files);
    println!("  1) Put it back where the game reads it");
    println!("  2) Extract to another folder");
    match ask("> ").as_str() {
        "1" => {
            println!("Close the game first. Your current saves get backed up before anything is replaced.");
            if yes("Restore now? (y/n): ") {
                crate::restore_one(cfg, ctx, &zip, None, false)?;
            }
        }
        "2" => {
            let to = paths::expand(&ask("Folder: "));
            crate::restore_one(cfg, ctx, &zip, Some(&to), false)?;
        }
        _ => {}
    }
    Ok(())
}

fn find_installed(cfg: &mut Config, ctx: &mut Ctx) -> Result<()> {
    println!("Looking for games on this PC...");
    let found = crate::detect(cfg, ctx)?;
    crate::print_detected(cfg, &found);
    if found.is_empty() {
        return Ok(());
    }
    let picks = ask_many("Which to add? Numbers like 1,3,5-8, or \"all\" (Enter to go back): ", found.len());
    let names: Vec<String> = picks.into_iter().map(|i| found[i].name.clone()).collect();
    if names.is_empty() {
        return Ok(());
    }
    crate::add_db_games(cfg, &names)
}

fn add_by_name(cfg: &mut Config, ctx: &mut Ctx) -> Result<()> {
    let q = ask("Game name: ");
    if q.is_empty() {
        return Ok(());
    }
    let (db, env) = ctx.both(cfg)?;
    let hits: Vec<(String, bool)> = db
        .search(&q, 25)
        .into_iter()
        .map(|g| (g.name.clone(), crate::found_any(&env.resolve(g))))
        .collect();
    if hits.is_empty() {
        println!("\"{q}\" isn't in the database. Use 6 to add it by folder.");
        return Ok(());
    }
    for (i, (name, found)) in hits.iter().enumerate() {
        println!("{:>3}) {}{}", i + 1, name, if *found { "  [saves found on this PC]" } else { "" });
    }
    let Some(i) = ask_num("Number to add (Enter to go back): ", hits.len()) else { return Ok(()) };
    let (name, found) = &hits[i];
    if !found {
        println!("No saves of {name} on this PC yet. It's added anyway: backups work once the game has saved,");
        println!("and you can restore backups of it from another PC.");
    }
    crate::add_db_games(cfg, std::slice::from_ref(name))
}

fn add_by_folder(cfg: &mut Config) -> Result<()> {
    let name = ask("Game name: ");
    if name.is_empty() {
        return Ok(());
    }
    let path = ask("Save folder or file (type it or drag it here): ");
    crate::add_game(cfg, &name, &path)
}

fn scan_and_add(cfg: &mut Config) -> Result<()> {
    println!("Scanning...");
    let found = scan::scan();
    if found.is_empty() {
        println!("Nothing found. Add the folder yourself with 6.");
        return Ok(());
    }
    for (i, c) in found.iter().enumerate() {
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
    let Some(i) = ask_num("Number to add (Enter to go back): ", found.len()) else { return Ok(()) };
    let c = &found[i];
    let default = c.label.rsplit([':', '/']).next().unwrap_or(&c.label).replace(" (Unreal)", "");
    let default = default.trim();
    let name = ask(&format!("Name [{default}]: "));
    let name = if name.is_empty() { default.to_string() } else { name };
    crate::add_game(cfg, &name, &c.path.to_string_lossy())
}

fn export(cfg: &Config) -> Result<()> {
    let Some(n) = pick_game(cfg) else { return Ok(()) };
    let dest = ask("Copy to which folder (USB, cloud folder...): ");
    if dest.is_empty() {
        return Ok(());
    }
    let all = yes("All backups of this game? (y = all, n = newest only): ");
    for p in vault::export(&cfg.backup_root(), &n, &paths::expand(&dest), all)? {
        println!("Copied {}", p.display());
    }
    Ok(())
}

fn settings(cfg: &mut Config, ctx: &mut Ctx) -> Result<()> {
    println!("Config file: {}", cfg.file.display());
    println!("  1) Change backups folder (now: {})", cfg.backup_root().display());
    println!(
        "  2) Backups to keep per game (now: {})",
        if cfg.keep == 0 { "all".into() } else { cfg.keep.to_string() }
    );
    println!("  3) Add a folder where you install games (Steam, Epic, GOG are found on their own)");
    println!("  4) Update the game database");
    match ask("> ").as_str() {
        "1" => {
            let p = ask("New folder: ");
            if !p.is_empty() {
                crate::set_dir(cfg, &p)?;
            }
        }
        "2" => {
            if let Ok(n) = ask("How many (0 = keep all): ").parse::<usize>() {
                cfg.keep = n;
                cfg.save()?;
                println!("Saved.");
            }
        }
        "3" => {
            let p = ask("Folder (e.g. D:\\Games): ");
            if !p.is_empty() {
                crate::add_root(cfg, &p)?;
                *ctx = Ctx::default(); // rescan with the new folder
            }
        }
        "4" => {
            println!("Downloading...");
            let d = db::update()?;
            println!("Game database ready: {} games.", d.games.len());
            ctx.set_db(d);
        }
        _ => {}
    }
    Ok(())
}
