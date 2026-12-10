//! Emulators: where they keep saves, installed or portable, on Windows and Linux.
//! Added on top of the game database, so they survive `db update`.
//! A path that doesn't exist on this PC is simply not found, so extra candidates are harmless.

use crate::config::Config;
use crate::db::{Db, DbGame};
use crate::{paths, resolve, say};
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Emu {
    pub name: &'static str,
    /// Lowercase start of the program's file name, for spotting a portable emulator folder.
    pub exe: &'static str,
    /// Templates in the database's format. `<base>/...` = next to the program (portable).
    pub files: &'static [&'static str],
}

pub const EMUS: &[Emu] = &[
    Emu { name: "PCSX2", exe: "pcsx2", files: &[
        "<base>/memcards", "<base>/sstates",
        "<winDocuments>/PCSX2/memcards", "<winDocuments>/PCSX2/sstates",
        "<xdgConfig>/PCSX2/memcards", "<xdgConfig>/PCSX2/sstates",
        "<home>/.var/app/net.pcsx2.PCSX2/config/PCSX2/memcards", "<home>/.var/app/net.pcsx2.PCSX2/config/PCSX2/sstates",
    ] },
    Emu { name: "RPCS3", exe: "rpcs3", files: &[
        "<base>/dev_hdd0/home",
        "<xdgConfig>/rpcs3/dev_hdd0/home",
        "<home>/.var/app/net.rpcs3.RPCS3/config/rpcs3/dev_hdd0/home",
    ] },
    Emu { name: "shadPS4", exe: "shadps4", files: &[
        "<base>/user/savedata",
        "<winAppData>/shadPS4/savedata",
        "<xdgData>/shadPS4/savedata",
        "<home>/.var/app/net.shadps4.shadPS4/data/shadPS4/savedata",
    ] },
    Emu { name: "Eden Emulator", exe: "eden", files: &[
        "<base>/user/nand/user/save",
        "<winAppData>/eden/nand/user/save",
        "<xdgData>/eden/nand/user/save",
    ] },
    Emu { name: "Yuzu", exe: "yuzu", files: &[
        "<base>/user/nand/user/save",
        "<winAppData>/yuzu/nand/user/save",
        "<xdgData>/yuzu/nand/user/save",
        "<home>/.var/app/org.yuzu_emu.yuzu/data/yuzu/nand/user/save",
    ] },
    Emu { name: "Suyu", exe: "suyu", files: &["<base>/user/nand/user/save", "<winAppData>/suyu/nand/user/save", "<xdgData>/suyu/nand/user/save"] },
    Emu { name: "Sudachi", exe: "sudachi", files: &["<base>/user/nand/user/save", "<winAppData>/sudachi/nand/user/save", "<xdgData>/sudachi/nand/user/save"] },
    Emu { name: "Citron", exe: "citron", files: &["<base>/user/nand/user/save", "<winAppData>/citron/nand/user/save", "<xdgData>/citron/nand/user/save"] },
    // Ryujinx finds user saves through the index in system save 8000000000000000, so that goes too.
    Emu { name: "Ryujinx", exe: "ryujinx", files: &[
        "<base>/portable/bis/user/save", "<base>/portable/bis/system/save/8000000000000000",
        "<winAppData>/Ryujinx/bis/user/save", "<winAppData>/Ryujinx/bis/system/save/8000000000000000",
        "<xdgConfig>/Ryujinx/bis/user/save", "<xdgConfig>/Ryujinx/bis/system/save/8000000000000000",
        "<home>/.var/app/org.ryujinx.Ryujinx/config/Ryujinx/bis/user/save",
        "<home>/.var/app/org.ryujinx.Ryujinx/config/Ryujinx/bis/system/save/8000000000000000",
    ] },
    Emu { name: "DuckStation", exe: "duckstation", files: &[
        "<base>/memcards", "<base>/savestates",
        "<winDocuments>/DuckStation/memcards", "<winDocuments>/DuckStation/savestates",
        "<winLocalAppData>/DuckStation/memcards", "<winLocalAppData>/DuckStation/savestates",
        "<xdgData>/duckstation/memcards", "<xdgData>/duckstation/savestates",
        "<home>/.var/app/org.duckstation.DuckStation/data/duckstation/memcards",
        "<home>/.var/app/org.duckstation.DuckStation/data/duckstation/savestates",
    ] },
    Emu { name: "Dolphin", exe: "dolphin", files: &[
        "<base>/User/GC", "<base>/User/Wii", "<base>/User/StateSaves",
        "<xdgData>/dolphin-emu/GC", "<xdgData>/dolphin-emu/Wii", "<xdgData>/dolphin-emu/StateSaves",
        "<home>/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/GC",
        "<home>/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Wii",
        "<home>/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/StateSaves",
    ] },
    Emu { name: "PPSSPP", exe: "ppsspp", files: &[
        "<base>/memstick/PSP/SAVEDATA", "<base>/memstick/PSP/PPSSPP_STATE",
        "<winDocuments>/PPSSPP/PSP/SAVEDATA", "<winDocuments>/PPSSPP/PSP/PPSSPP_STATE",
        "<xdgConfig>/ppsspp/PSP/SAVEDATA", "<xdgConfig>/ppsspp/PSP/PPSSPP_STATE",
        "<home>/.var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SAVEDATA",
    ] },
    Emu { name: "Cemu", exe: "cemu", files: &[
        "<base>/mlc01/usr/save",
        "<winAppData>/Cemu/mlc01/usr/save",
        "<xdgData>/Cemu/mlc01/usr/save",
        "<home>/.var/app/info.cemu.Cemu/data/Cemu/mlc01/usr/save",
    ] },
    // 3DS: only the save folders, not the installed games next to them.
    Emu { name: "Azahar", exe: "azahar", files: &[
        "<winAppData>/Azahar/sdmc/Nintendo 3DS/*/*/title/*/*/data",
        "<xdgData>/azahar-emu/sdmc/Nintendo 3DS/*/*/title/*/*/data",
        "<home>/.var/app/org.azahar_emu.Azahar/data/azahar-emu/sdmc/Nintendo 3DS/*/*/title/*/*/data",
    ] },
    Emu { name: "Lime3DS", exe: "lime3ds", files: &[
        "<winAppData>/Lime3DS/sdmc/Nintendo 3DS/*/*/title/*/*/data",
        "<xdgData>/lime3ds-emu/sdmc/Nintendo 3DS/*/*/title/*/*/data",
    ] },
    Emu { name: "Citra", exe: "citra", files: &[
        "<base>/user/sdmc/Nintendo 3DS/*/*/title/*/*/data",
        "<winAppData>/Citra/sdmc/Nintendo 3DS/*/*/title/*/*/data",
        "<xdgData>/citra-emu/sdmc/Nintendo 3DS/*/*/title/*/*/data",
    ] },
    // Xbox 360: game saves are content type 00000001 (older builds: no profile folder).
    Emu { name: "Xenia", exe: "xenia", files: &[
        "<base>/content/*/00000001", "<base>/content/*/*/00000001",
        "<winDocuments>/Xenia/content/*/00000001", "<winDocuments>/Xenia/content/*/*/00000001",
    ] },
    Emu { name: "Vita3K", exe: "vita3k", files: &[
        "<winAppData>/Vita3K/Vita3K/ux0/user/00/savedata",
        "<xdgData>/Vita3K/Vita3K/ux0/user/00/savedata",
    ] },
    Emu { name: "RetroArch", exe: "retroarch", files: &[
        "<base>/saves", "<base>/states",
        "<winAppData>/RetroArch/saves", "<winAppData>/RetroArch/states",
        "<xdgConfig>/retroarch/saves", "<xdgConfig>/retroarch/states",
        "<home>/.var/app/org.libretro.RetroArch/config/retroarch/saves",
        "<home>/.var/app/org.libretro.RetroArch/config/retroarch/states",
    ] },
    // Older emulators that keep saves next to the program (portable by design).
    Emu { name: "ePSXe", exe: "epsxe", files: &["<base>/memcards", "<base>/sstates"] },
    Emu { name: "Project64", exe: "project64", files: &["<base>/Save"] },
    Emu { name: "Snes9x", exe: "snes9x", files: &["<base>/Saves"] },
    Emu { name: "DeSmuME", exe: "desmume", files: &["<base>/Battery", "<base>/States"] },
    Emu { name: "Flycast", exe: "flycast", files: &[
        "<base>/data",
        "<xdgData>/flycast",
        "<home>/.var/app/org.flycast.Flycast/data/flycast",
    ] },
    Emu { name: "Mupen64Plus", exe: "mupen64plus", files: &["<xdgData>/mupen64plus/save"] },
];

/// Adds the emulators to the database: missing paths go into the existing entry, missing emulators are added.
pub fn add_to(db: &mut Db) {
    for e in EMUS {
        let files = e.files.iter().filter(|p| crate::db::here(p)).map(|p| p.to_string());
        match db.games.iter_mut().find(|g| g.name.eq_ignore_ascii_case(e.name)) {
            Some(g) => {
                for f in files {
                    if !g.files.contains(&f) {
                        g.files.push(f);
                    }
                }
            }
            None => {
                // A games folder named after the program counts too (`D:\Games\Eden` for "Eden Emulator").
                let mut install_dirs = vec![e.name.to_string()];
                if !e.name.eq_ignore_ascii_case(e.exe) {
                    install_dirs.push(e.exe.into());
                }
                db.games.push(DbGame { name: e.name.into(), files: files.collect(), registry: vec![], install_dirs, steam: None })
            }
        }
    }
}

/// A portable emulator folder (its program sits in it): the emulator's name and its main save folder.
/// Only plain `<base>/...` paths count; the first one that exists wins (memory cards before save states).
pub fn portable(dir: &Path) -> Option<(&'static str, PathBuf)> {
    let names: Vec<String> = std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().to_lowercase()).collect();
    // Ryujinx needs two folders (saves + their index) and a folder game holds one.
    EMUS.iter().filter(|e| e.name != "Ryujinx" && names.iter().any(|n| n.starts_with(e.exe))).find_map(|e| {
        e.files
            .iter()
            .filter_map(|f| f.strip_prefix("<base>/"))
            .filter(|rel| !rel.contains('*'))
            .map(|rel| dir.join(rel.split('/').collect::<PathBuf>()))
            .find(|p| p.is_dir())
            .map(|p| (e.name, p))
    })
}

// ------------------------------------------------------------------ moving saves between emulators
// Switch: the Yuzu family keeps `nand/user/save/0000000000000000/<profile>/<title ID>/`, device saves
// (shared by every profile) under the all-zero profile (Eden's savedata_factory.cpp).
// Ryujinx keeps `bis/user/save/<save ID, lowercase hex>/0/` and finds them through its index,
// `bis/system/save/8000000000000000/0/imkvdb.arc`. Layout checked against LibHac, the library
// Ryujinx uses (Kvdb/KeyValueArchive.cs, Fs/Common/SaveDataTypes.cs, FsSrv/SaveDataIndexerValue.cs,
// Fs/Common/Path.cs, FsSystem/DirectorySaveDataFileSystem.cs at git.ryujinx.app/projects/LibHac).
// 3DS: Citra, Lime3DS and Azahar share `sdmc/Nintendo 3DS/<id0>/<id1>/title/<high>/<low>/data/`.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layout {
    Yuzu,
    Ryujinx,
    N3ds,
}

#[derive(Clone)]
pub struct Install {
    pub emu: String,
    pub layout: Layout,
    pub root: PathBuf,
}

impl Install {
    fn console(&self) -> &'static str {
        if self.layout == Layout::N3ds { "3DS" } else { "Switch" }
    }

    /// The real folder: a fork can link its folder to another emulator's (the "link old directory" migration).
    fn real_key(&self) -> String {
        resolve::key(&std::fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone()))
    }
}

/// The start of an emulator's line in `report`: number, name, console, folder.
pub fn head(n: usize, i: &Install) -> String {
    format!("{}) {} ({}): {}", n + 1, i.emu, i.console(), i.root.display())
}

fn layout_of(p: &Path) -> Option<Layout> {
    let s = p.to_string_lossy().replace('\\', "/").to_lowercase();
    if s.ends_with("/nand/user/save") {
        Some(Layout::Yuzu)
    } else if s.ends_with("/bis/user/save") {
        Some(Layout::Ryujinx)
    } else if s.ends_with("/sdmc/nintendo 3ds") {
        Some(Layout::N3ds)
    } else {
        None
    }
}

/// Switch and 3DS emulators on this PC, plus folder games that point at one (portable installs).
pub fn installs(cfg: &Config) -> Vec<Install> {
    let extra: Vec<PathBuf> = cfg.roots.iter().map(PathBuf::from).collect();
    let env = resolve::Env::new(&extra);
    let mut out: Vec<Install> = Vec::new();
    let mut add = |emu: &str, root: PathBuf| {
        if let Some(layout) = layout_of(&root) {
            let new = Install { emu: emu.to_string(), layout, root };
            if !out.iter().any(|i| i.real_key() == new.real_key()) {
                out.push(new);
            }
        }
    };
    for e in EMUS {
        let files: Vec<String> = e
            .files
            .iter()
            .filter(|f| crate::db::here(f))
            .filter_map(|f| match f.find("/sdmc/Nintendo 3DS/") {
                Some(i) => Some(f[..i + "/sdmc/Nintendo 3DS".len()].to_string()),
                None => (f.ends_with("/nand/user/save") || f.ends_with("/bis/user/save")).then(|| f.to_string()),
            })
            .collect();
        if files.is_empty() {
            continue;
        }
        let g = DbGame { name: e.name.into(), files, registry: vec![], install_dirs: vec![e.name.into(), e.exe.into()], steam: None };
        for s in env.resolve(&g).items {
            add(e.name, s.path);
        }
    }
    for g in cfg.games.iter().filter(|g| !g.db && !g.path.is_empty()) {
        add(&g.name, paths::expand(&g.path));
    }
    out
}

fn dirs(p: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    v.sort();
    v
}

fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit())
}

fn not_empty(p: &Path) -> bool {
    p.read_dir().is_ok_and(|mut d| d.next().is_some())
}

const ZERO_USER: &str = "00000000000000000000000000000000";
const ACCOUNT: u8 = 1;
const DEVICE: u8 = 3;

/// Ryujinx's save index: (program ID, user ID as Ryujinx writes it, save type, save ID) for every save.
fn ryujinx_index(b: &[u8]) -> Result<Vec<(u64, String, u8, u64)>> {
    let u32_at = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize);
    let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    if b.get(0..4) != Some(b"IMKV") {
        bail!("Ryujinx's save index isn't in the format SaveVault knows");
    }
    let n = u32_at(8).context("Ryujinx's save index is cut short")?;
    let mut out = Vec::new();
    let mut o = 12;
    for _ in 0..n {
        let (Some(ks), Some(vs)) = (u32_at(o + 4), u32_at(o + 8)) else { bail!("Ryujinx's save index is cut short") };
        if b.get(o..o + 4) != Some(b"IMEN") || ks < 0x21 || vs < 8 || b.len() < o + 12 + ks + vs {
            bail!("Ryujinx's save index isn't in the format SaveVault knows");
        }
        let (k, v) = (o + 12, o + 12 + ks);
        // UserId is two numbers, High then Low.
        out.push((u64_at(k), format!("{:016x}{:016x}", u64_at(k + 8), u64_at(k + 16)), b[k + 0x20], u64_at(v)));
        o = v + vs;
    }
    Ok(out)
}

fn ryujinx_entries(i: &Install) -> Result<Vec<(u64, String, u8, u64)>> {
    let index = i.root.ancestors().nth(2).map(|bis| bis.join("system/save/8000000000000000/0/imkvdb.arc"));
    match index.map(std::fs::read) {
        Some(Ok(b)) => ryujinx_index(&b),
        _ => Ok(vec![]),
    }
}

/// Switch user profiles and how many games each has saves for, most first. Empty for 3DS.
pub fn profiles(i: &Install) -> Result<Vec<(String, usize)>> {
    let mut v: Vec<(String, usize)> = match i.layout {
        Layout::Yuzu => dirs(&i.root.join("0000000000000000"))
            .into_iter()
            .filter(|(n, _)| hex(n, 32) && !n.eq_ignore_ascii_case(ZERO_USER))
            .map(|(n, p)| (n, dirs(&p).iter().filter(|(t, _)| hex(t, 16)).count()))
            .collect(),
        Layout::Ryujinx => {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for (_, user, kind, _) in ryujinx_entries(i)? {
                if kind == ACCOUNT {
                    *counts.entry(user).or_default() += 1;
                }
            }
            counts.into_iter().collect()
        }
        Layout::N3ds => vec![],
    };
    v.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(v)
}

/// The profile asked for (any start of its ID, any case), or the one with the most games.
fn pick_profile(i: &Install, want: Option<&str>) -> Result<Option<String>> {
    let list = profiles(i)?;
    match want.map(str::to_lowercase) {
        None => Ok(list.into_iter().next().map(|p| p.0)),
        Some(w) => list
            .into_iter()
            .find(|p| p.0.to_lowercase().starts_with(&w))
            .map(|p| Some(p.0))
            .with_context(|| crate::tr!("{} has no profile {w}", "{} ما بيه بروفايل {w}", i.emu)),
    }
}

/// Each game's save folder(s), keyed by title ID (device saves: `device/<title ID>`, 3DS: `high/low`),
/// and the folder new games go into.
fn saves(i: &Install, profile: Option<&str>) -> Result<(BTreeMap<String, Vec<PathBuf>>, Option<PathBuf>)> {
    let mut titles: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    match i.layout {
        Layout::Yuzu => {
            let base = i.root.join("0000000000000000");
            for (n, p) in dirs(&base.join(ZERO_USER)).into_iter().filter(|(n, _)| hex(n, 16)) {
                titles.insert(format!("device/{}", n.to_uppercase()), vec![p]);
            }
            let Some(user) = pick_profile(i, profile)? else { return Ok((titles, None)) };
            let profile = base.join(user);
            for (n, p) in dirs(&profile).into_iter().filter(|(n, _)| hex(n, 16)) {
                titles.insert(n.to_uppercase(), vec![p]);
            }
            Ok((titles, Some(profile)))
        }
        Layout::Ryujinx => {
            let user = pick_profile(i, profile)?;
            for (program, u, kind, id) in ryujinx_entries(i)? {
                let key = match kind {
                    ACCOUNT if Some(&u) == user.as_ref() => format!("{program:016X}"),
                    DEVICE => format!("device/{program:016X}"),
                    _ => continue,
                };
                let dir = i.root.join(format!("{id:016x}"));
                let parts: Vec<PathBuf> = ["0", "1"].iter().map(|s| dir.join(s)).filter(|p| p.is_dir()).collect();
                if !parts.is_empty() {
                    titles.insert(key, parts);
                }
            }
            Ok((titles, None))
        }
        Layout::N3ds => {
            let mut best: Option<(usize, PathBuf)> = None;
            for (_, id0) in dirs(&i.root) {
                for (_, id1) in dirs(&id0) {
                    let t = id1.join("title");
                    let mut n = 0;
                    for (high, hp) in dirs(&t) {
                        for (low, lp) in dirs(&hp) {
                            if lp.join("data").is_dir() {
                                titles.entry(format!("{}/{}", high.to_lowercase(), low.to_lowercase())).or_insert_with(|| vec![lp.join("data")]);
                                n += 1;
                            }
                        }
                    }
                    if best.as_ref().is_none_or(|b| n > b.0) {
                        best = Some((n, t));
                    }
                }
            }
            Ok((titles, best.map(|b| b.1)))
        }
    }
}

/// One line per emulator, numbered from 1, with how many games have saves in it.
pub fn report(list: &[Install]) -> Vec<String> {
    if list.is_empty() {
        return vec![crate::tr!("No Switch or 3DS emulator found.", "ما لكيت محاكي سويتش أو 3DS.").to_string()];
    }
    list.iter()
        .enumerate()
        .map(|(n, i)| {
            let mut games = match saves(i, None) {
                Ok((t, _)) => crate::tr!("{} games", "{} لعبة", t.keys().filter(|k| !k.starts_with("device/")).count()),
                Err(e) => format!("{e:#}"),
            };
            if let Ok(p) = profiles(i) {
                if p.len() > 1 {
                    let list: Vec<String> = p.iter().map(|(id, n)| format!("{} {n}", &id[..8])).collect();
                    games += &crate::tr!(" (profiles: {})", " (البروفايلات: {})", list.join(", "));
                }
            }
            format!("{} - {games}", head(n, i))
        })
        .collect()
}

/// Copies every game's save from one emulator to another of the same console.
/// Saves already in the target are first copied to `<backups>/Emulator moves/<time>/`.
/// Profiles: any start of the ID; None = the one with the most games.
pub fn move_saves(from: &Install, to: &Install, backups: &Path, from_profile: Option<&str>, to_profile: Option<&str>) -> Result<()> {
    // Same real folder (also through a link): emptying the target would empty the source.
    if from.real_key() == to.real_key() {
        bail!("{}", crate::tr!("pick two different emulators", "اختار محاكيين مختلفين"));
    }
    if from.console() != to.console() {
        bail!("{}", crate::tr!("{} saves don't work on a {} emulator", "سيفات {} ما تشتغل على محاكي {}", from.console(), to.console()));
    }
    let (src, _) = saves(from, from_profile)?;
    let (dst, new_dir) = saves(to, to_profile)?;
    if src.is_empty() {
        bail!("{}", crate::tr!("{} has no saves", "{} ما بيه سيفات", from.emu));
    }
    let keep = backups.join("Emulator moves").join(chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string());
    let (mut moved, mut missing) = (0, Vec::new());
    let done = (|| -> Result<()> {
        for (title, s) in &src {
            let s = &s[0];
            if !not_empty(s) {
                continue;
            }
            let targets: Vec<PathBuf> = match (dst.get(title), to.layout, &new_dir) {
                (Some(t), _, _) => t.clone(),
                (None, Layout::Yuzu, _) if title.starts_with("device/") => {
                    vec![to.root.join("0000000000000000").join(ZERO_USER).join(&title["device/".len()..])]
                }
                (None, Layout::Yuzu, Some(p)) => vec![p.join(title)],
                (None, Layout::N3ds, Some(p)) => vec![p.join(title.replace('/', std::path::MAIN_SEPARATOR_STR)).join("data")],
                // 3DS target with no saves yet: same id folders as the source.
                (None, Layout::N3ds, None) => match s.strip_prefix(&from.root) {
                    Ok(rel) => vec![to.root.join(rel)],
                    Err(_) => continue,
                },
                _ => {
                    missing.push(title.clone());
                    continue;
                }
            };
            for (n, t) in targets.iter().enumerate() {
                if not_empty(t) {
                    crate::souls::copy_dir(t, &keep.join(&to.emu).join(title.replace('/', "-")).join(n.to_string()), |_| true)?;
                    std::fs::remove_dir_all(t).with_context(|| format!("can't empty {}", t.display()))?;
                }
                crate::souls::copy_dir(s, t, |_| true)?;
            }
            moved += 1;
        }
        Ok(())
    })();
    say!("{}", crate::tr!("Copied {moved} game saves from {} to {}.", "انسخت سيفات {moved} لعبة من {} لـ {}.", from.emu, to.emu));
    // Said even after an error, so the saves that were replaced can be found.
    if keep.exists() {
        say!("{}", crate::tr!("The saves that were there are kept in {}", "السيفات اللي جانت هناك محفوظة بـ {}", keep.display()));
    }
    done?;
    if !missing.is_empty() {
        let why = match (to.layout, &new_dir) {
            (Layout::Ryujinx, _) => crate::tr!(
                "Ryujinx only takes saves of games started in it once. Start these once, close it, and move again: {}",
                "Ryujinx ياخذ بس سيفات الألعاب اللي اشتغلت بيه مرة. شغّل هذني مرة، سده، وانقل مرة ثانية: {}",
                missing.join(", ")
            ),
            _ => crate::tr!(
                "{} has no user profile yet. Start any game in it once, close it, and move again.",
                "{} بعده ما بيه بروفايل. شغّل أي لعبة بيه مرة، سده، وانقل مرة ثانية.",
                to.emu
            ),
        };
        say!("{why}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// One IMEN entry the way LibHac lays it out: 0x40-byte key, 0x40-byte value.
    fn imen(program: u64, user: u8, kind: u8, id: u64) -> Vec<u8> {
        let mut e = b"IMEN".to_vec();
        e.extend(0x40u32.to_le_bytes());
        e.extend(0x40u32.to_le_bytes());
        let mut k = [0u8; 0x40];
        k[..8].copy_from_slice(&program.to_le_bytes());
        k[8] = user;
        k[0x20] = kind;
        let mut v = [0u8; 0x40];
        v[..8].copy_from_slice(&id.to_le_bytes());
        e.extend(k);
        e.extend(v);
        e
    }

    #[test]
    fn switch_saves_go_yuzu_to_ryujinx_and_eden() {
        let d = std::env::temp_dir().join(format!("sv-emumove-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let yuzu = d.join("yuzu/nand/user/save");
        put(&yuzu.join("0000000000000000/A1B2C3D4E5F60718293A4B5C6D7E8F90/0100F2C0115B6000/save.dat"), "zelda");
        put(&yuzu.join("0000000000000000/A1B2C3D4E5F60718293A4B5C6D7E8F90/01006F8002326000/save.dat"), "acnh");
        // Ryujinx knows only the first game; its old save there must be kept aside.
        let ryu = d.join("Ryujinx/bis/user/save");
        let mut idx = b"IMKV".to_vec();
        idx.extend(0u32.to_le_bytes());
        idx.extend(2u32.to_le_bytes());
        idx.extend(imen(0x0100F2C0115B6000, 1, 1, 1));
        idx.extend(imen(0x0100000000001000, 0, 0, 2)); // a system save: ignored
        put(&d.join("Ryujinx/bis/system/save/8000000000000000/0/imkvdb.arc"), "");
        std::fs::write(d.join("Ryujinx/bis/system/save/8000000000000000/0/imkvdb.arc"), &idx).unwrap();
        put(&ryu.join("0000000000000001/0/old.dat"), "old");
        let eden = d.join("eden/nand/user/save");
        std::fs::create_dir_all(eden.join("0000000000000000/FFFFFFFFFFFFFFFF0000000000000001")).unwrap();

        let inst = |root: &Path| Install { emu: "x".into(), layout: layout_of(root).unwrap(), root: root.to_path_buf() };
        let keep = d.join("backups");
        move_saves(&inst(&yuzu), &inst(&ryu), &keep, None, None).unwrap();
        assert_eq!(std::fs::read_to_string(ryu.join("0000000000000001/0/save.dat")).unwrap(), "zelda");
        assert!(!ryu.join("0000000000000001/0/old.dat").exists());
        let kept = std::fs::read_dir(keep.join("Emulator moves")).unwrap().next().unwrap().unwrap().path();
        assert_eq!(std::fs::read_to_string(kept.join("x/0100F2C0115B6000/0/old.dat")).unwrap(), "old");

        move_saves(&inst(&ryu), &inst(&eden), &keep, None, None).unwrap();
        assert_eq!(std::fs::read_to_string(eden.join("0000000000000000/FFFFFFFFFFFFFFFF0000000000000001/0100F2C0115B6000/save.dat")).unwrap(), "zelda");
        move_saves(&inst(&yuzu), &inst(&eden), &keep, None, None).unwrap();
        assert!(eden.join("0000000000000000/FFFFFFFFFFFFFFFF0000000000000001/01006F8002326000/save.dat").exists());

        let n3ds = d.join("Citra/sdmc/Nintendo 3DS");
        put(&n3ds.join("0000/1111/title/00040000/00055D00/data/00000001/main"), "pokemon");
        let azahar = d.join("Azahar/sdmc/Nintendo 3DS");
        std::fs::create_dir_all(&azahar).unwrap();
        assert!(move_saves(&inst(&n3ds), &inst(&eden), &keep, None, None).is_err(), "3DS saves never go to a Switch emulator");
        move_saves(&inst(&n3ds), &inst(&azahar), &keep, None, None).unwrap();
        assert!(azahar.join("0000/1111/title/00040000/00055D00/data/00000001/main").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn picks_profile_and_moves_device_saves() {
        let d = std::env::temp_dir().join(format!("sv-emuprof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let yuzu = d.join("yuzu/nand/user/save/0000000000000000");
        let (big, small) = ("A1B2C3D4E5F60718293A4B5C6D7E8F90", "00000000000000000000000000000ABC");
        put(&yuzu.join(big).join("0100F2C0115B6000/a"), "big1");
        put(&yuzu.join(big).join("01006F8002326000/a"), "big2");
        put(&yuzu.join(small).join("0100F2C0115B6000/a"), "small");
        put(&yuzu.join(ZERO_USER).join("0100A3D008C5C000/a"), "device");
        let yuzu = d.join("yuzu/nand/user/save");
        let inst = |root: &Path| Install { emu: "x".into(), layout: layout_of(root).unwrap(), root: root.to_path_buf() };
        let y = inst(&yuzu);
        let p = profiles(&y).unwrap();
        assert_eq!(p, vec![(big.to_string(), 2), (small.to_string(), 1)], "most games first, device user left out");

        // Ryujinx knows zelda for user 1 and the device save.
        let ryu = d.join("Ryujinx/bis/user/save");
        let mut idx = b"IMKV".to_vec();
        idx.extend(0u32.to_le_bytes());
        idx.extend(2u32.to_le_bytes());
        idx.extend(imen(0x0100F2C0115B6000, 1, ACCOUNT, 1));
        idx.extend(imen(0x0100A3D008C5C000, 0, DEVICE, 2));
        put(&d.join("Ryujinx/bis/system/save/8000000000000000/0/imkvdb.arc"), "");
        std::fs::write(d.join("Ryujinx/bis/system/save/8000000000000000/0/imkvdb.arc"), &idx).unwrap();
        // Ryujinx makes a save's folder the first time the game starts.
        std::fs::create_dir_all(ryu.join("0000000000000001/0")).unwrap();
        std::fs::create_dir_all(ryu.join("0000000000000002/0")).unwrap();
        let keep = d.join("backups");
        move_saves(&y, &inst(&ryu), &keep, Some("00000000"), None).unwrap();
        assert_eq!(std::fs::read_to_string(ryu.join("0000000000000001/0/a")).unwrap(), "small", "the chosen profile, not the biggest");
        assert_eq!(std::fs::read_to_string(ryu.join("0000000000000002/0/a")).unwrap(), "device");
        assert!(move_saves(&y, &inst(&ryu), &keep, Some("ffff"), None).is_err(), "unknown profile");

        // Back to a fresh Yuzu-style emulator: the device save lands under the zero user.
        let eden = d.join("eden/nand/user/save");
        std::fs::create_dir_all(eden.join("0000000000000000/FFFFFFFFFFFFFFFF0000000000000001")).unwrap();
        move_saves(&inst(&ryu), &inst(&eden), &keep, None, None).unwrap();
        assert!(eden.join("0000000000000000").join(ZERO_USER).join("0100A3D008C5C000/a").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn linked_folders_count_as_one_emulator() {
        let d = std::env::temp_dir().join(format!("sv-emulink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let yuzu = d.join("yuzu/nand/user/save");
        put(&yuzu.join("0000000000000000/A1B2C3D4E5F60718293A4B5C6D7E8F90/0100F2C0115B6000/save.dat"), "zelda");
        std::fs::create_dir_all(d.join("eden/nand/user")).unwrap();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&yuzu, d.join("eden/nand/user/save")).is_ok();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&yuzu, d.join("eden/nand/user/save")).is_ok();
        if linked {
            let inst = |root: PathBuf| Install { emu: "x".into(), layout: Layout::Yuzu, root };
            assert!(move_saves(&inst(yuzu.clone()), &inst(d.join("eden/nand/user/save")), &d.join("b"), None, None).is_err());
            assert!(yuzu.join("0000000000000000/A1B2C3D4E5F60718293A4B5C6D7E8F90/0100F2C0115B6000/save.dat").exists());
        } // else: Windows without Developer Mode can't make links; Linux runs it.
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn merges_once_and_adds_missing() {
        let mut db = Db { games: vec![DbGame { name: "PCSX2".into(), files: vec!["<base>/memcards".into()], registry: vec![], install_dirs: vec![], steam: None }], ..Default::default() };
        add_to(&mut db);
        let n = db.games.len();
        let pcsx2 = db.games[0].files.clone();
        add_to(&mut db);
        assert_eq!((db.games.len(), &db.games[0].files), (n, &pcsx2), "running twice changes nothing");
        assert_eq!(pcsx2.iter().filter(|f| *f == "<base>/memcards").count(), 1);
        assert!(pcsx2.contains(&"<winDocuments>/PCSX2/memcards".to_string()));
        assert_eq!(pcsx2.iter().any(|f| f.starts_with("<xdg")), cfg!(target_os = "linux"));
        let dirs = |n: &str| db.games.iter().find(|g| g.name == n).map(|g| g.install_dirs.clone());
        assert_eq!(dirs("Eden Emulator"), Some(vec!["Eden Emulator".into(), "eden".into()]));
        assert_eq!(dirs("shadPS4"), Some(vec!["shadPS4".into()]));
    }

    #[test]
    fn spots_portable_folder() {
        let d = std::env::temp_dir().join(format!("sv-emu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("dev_hdd0/home")).unwrap();
        assert!(portable(&d).is_none(), "no emulator program, no match");
        std::fs::write(d.join("rpcs3.exe"), b"").unwrap();
        assert_eq!(portable(&d), Some(("RPCS3", d.join("dev_hdd0").join("home"))));
        std::fs::create_dir_all(d.join("r/portable/bis/user/save")).unwrap();
        std::fs::write(d.join("r/Ryujinx.exe"), b"").unwrap();
        assert!(portable(&d.join("r")).is_none(), "Ryujinx's index would be left out");
        let _ = std::fs::remove_dir_all(&d);
    }
}
