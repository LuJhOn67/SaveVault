//! Emulators: where they keep saves, installed or portable, on Windows and Linux.
//! Added on top of the game database, so they survive `db update`.
//! A path that doesn't exist on this PC is simply not found, so extra candidates are harmless.

use crate::db::{Db, DbGame};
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

#[cfg(test)]
mod tests {
    use super::*;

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
