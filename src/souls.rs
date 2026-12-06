//! Souls games (Elden Ring, Nightreign, Dark Souls, Sekiro, Armored Core 6) keep saves in a folder
//! named after the Steam account, and some also write the Steam ID inside the save. This lists the
//! accounts and save folders, copies a save to another account's folder, and changes the ID inside
//! the save for Elden Ring, Nightreign, Dark Souls III and Sekiro.
//!
//! Before changing a file, its own checksums must match; if they don't, nothing is written.
//! Formats: Dark Souls III from github.com/txmx/DS3SaveUnpacker, Sekiro from
//! github.com/uberhalit/simplesekirosavegamehelper. Elden Ring / Nightreign: same as the earlier
//! tools/souls_steamid.py (outputs identical); the open-source tool that one came from wasn't recorded.

use std::path::{Path, PathBuf};

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, BlockEncrypt, KeyInit};
use anyhow::{bail, Context, Result};
use md5::{Digest, Md5};

use crate::{paths, say};

pub const STEAM64_BASE: u64 = 76561197960265728;
const STEAM64_MAX: u64 = 76561202255233023;

/// Save folder (under AppData\Roaming) -> name shown.
const GAMES: &[(&str, &str)] = &[
    ("EldenRing", "Elden Ring"),
    ("Nightreign", "Elden Ring Nightreign"),
    ("DarkSoulsIII", "Dark Souls III"),
    ("DarkSoulsII", "Dark Souls II: Scholar of the First Sin"),
    ("Sekiro", "Sekiro"),
    ("ArmoredCore6", "Armored Core VI"),
];

/// Account id (small number) or SteamID64 -> SteamID64.
pub fn to64(n: u64) -> u64 {
    if n >= STEAM64_BASE { n } else { n + STEAM64_BASE }
}

fn steam_range(n: u64) -> bool {
    (STEAM64_BASE..=STEAM64_MAX).contains(&n)
}

// ------------------------------------------------------------------ accounts and folders

pub struct Account {
    pub id: u64,
    pub login: String,
    pub name: String,
    pub recent: bool,
}

/// Steam accounts that signed in on this PC (Steam's config/loginusers.vdf).
pub fn accounts() -> Vec<Account> {
    let Some(text) = crate::registry::steam_dir().and_then(|d| std::fs::read_to_string(d.join("config").join("loginusers.vdf")).ok()) else {
        return Vec::new();
    };
    parse_loginusers(&text)
}

/// VDF is `"key" "value"` pairs and `"key" { ... }` blocks; accounts are the blocks named by a SteamID64.
fn parse_loginusers(text: &str) -> Vec<Account> {
    let mut tokens = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => tokens.push(chars.by_ref().take_while(|&c| c != '"').collect::<String>()),
            '{' | '}' => tokens.push(c.to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        let is_id = tokens[i].len() == 17 && tokens[i].bytes().all(|b| b.is_ascii_digit());
        if is_id && tokens[i + 1] == "{" {
            let mut a = Account { id: tokens[i].parse().unwrap_or(0), login: String::new(), name: String::new(), recent: false };
            i += 2;
            while i + 1 < tokens.len() && tokens[i] != "}" {
                let v = tokens[i + 1].clone();
                match tokens[i].to_lowercase().as_str() {
                    "accountname" => a.login = v,
                    "personaname" => a.name = v,
                    "mostrecent" => a.recent = v == "1",
                    _ => {}
                }
                i += 2;
            }
            out.push(a);
        }
        i += 1;
    }
    out
}

/// The account signed in to Steam now (or last time).
pub fn active_account() -> Option<u64> {
    #[cfg(windows)]
    {
        let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam\ActiveProcess");
        if let Ok(n) = k.and_then(|k| k.get_value::<u32, _>("ActiveUser")) {
            if n != 0 {
                return Some(to64(n.into()));
            }
        }
    }
    accounts().into_iter().find(|a| a.recent).map(|a| a.id)
}

pub struct GameDir {
    pub short: String,
    pub name: String,
    pub path: PathBuf,
}

/// Souls games that have a save folder on this PC.
pub fn game_dirs() -> Vec<GameDir> {
    let mut v = Vec::new();
    if let Some(appdata) = paths::root("APPDATA") {
        for (short, name) in GAMES {
            let p = appdata.join(short);
            if p.is_dir() {
                v.push(GameDir { short: short.to_string(), name: name.to_string(), path: p });
            }
        }
    }
    if let Some(docs) = paths::root("DOCUMENTS") {
        let p = docs.join("NBGI").join("DARK SOULS REMASTERED");
        if p.is_dir() {
            v.push(GameDir { short: "DARK SOULS REMASTERED".into(), name: "Dark Souls Remastered".into(), path: p });
        }
    }
    v
}

/// Sub-folders named with a Steam id: (folder name, SteamID64).
pub fn id_folders(dir: &Path) -> Vec<(String, u64)> {
    let mut v: Vec<(String, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let ok = (5..=20).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit());
            ok.then(|| n.parse().ok().map(|id| (n.clone(), to64(id))))?
        })
        .collect();
    v.sort();
    v
}

/// Accounts and souls save folders, as text lines (the CLI prints them, the window shows them).
pub fn report() -> Vec<String> {
    let (accs, active) = (accounts(), active_account());
    let who = |id: u64| {
        let a = accs.iter().find(|a| a.id == id);
        let label = a.map(|a| format!("{} ({})", a.name, a.login)).unwrap_or_else(|| crate::tr!("not an account on this PC", "مو حساب على هالحاسبة"));
        format!("{label}{}", if Some(id) == active { crate::tr!("  <- signed in now", "  <- داخل هسه") } else { String::new() })
    };
    let mut out = vec![crate::tr!("Steam accounts on this PC:", "حسابات ستيم على هالحاسبة:")];
    if accs.is_empty() {
        out.push(crate::tr!("  none found (is Steam installed?)", "  ماكو (ستيم منصّب؟)"));
    }
    for a in &accs {
        out.push(format!("  {}  {}", a.id, who(a.id)));
    }
    out.push(String::new());
    let games = game_dirs();
    if games.is_empty() {
        out.push(crate::tr!("No souls game saves found.", "ما لكيت سيفات ألعاب سولز."));
    }
    for g in games {
        out.push(format!("{}  [{}]  {}", g.name, g.short, g.path.display()));
        let folders = id_folders(&g.path);
        if folders.is_empty() {
            out.push(crate::tr!("  (no account folders yet: play once to make one)", "  (بعد ماكو مجلد حساب: العب مرة حتى ينسوّى)"));
        }
        for (f, id) in folders {
            let files: Vec<String> = std::fs::read_dir(g.path.join(&f))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.to_lowercase().ends_with(".sl2"))
                .collect();
            out.push(format!("  {f}  {}  {}", who(id), if files.is_empty() { "(no save file)".into() } else { files.join(", ") }));
        }
        out.push(String::new());
    }
    out
}

/// Copies a game's save from one account's folder to another's. `to = None`: the signed-in
/// account; `from = None`: the only other account folder. With `swap`, the Steam ID inside the
/// copied saves is changed too. The old folder stays; the target's old content is kept aside.
pub fn move_save(game: &str, from: Option<u64>, to: Option<u64>, swap: bool) -> Result<()> {
    let g = game_dirs()
        .into_iter()
        .find(|g| g.short.eq_ignore_ascii_case(game) || g.name.eq_ignore_ascii_case(game))
        .with_context(|| format!("no save folder for {game} (souls list shows the names)"))?;
    let folders = id_folders(&g.path);
    let to = match to {
        Some(t) => to64(t),
        None => active_account().context("couldn't tell which Steam account is signed in; give the target ID")?,
    };
    let from = match from {
        Some(f) => to64(f),
        None => {
            let others: Vec<u64> = folders.iter().map(|f| f.1).filter(|&id| id != to).collect();
            match others[..] {
                [one] => one,
                _ => bail!("{} has {} other account folders; pick one with --from <id>", g.name, others.len()),
            }
        }
    };
    if from == to {
        bail!("the save is already in that account's folder");
    }
    let src = folders.iter().find(|f| f.1 == from).map(|f| g.path.join(&f.0)).with_context(|| format!("no folder for {from} in {}", g.path.display()))?;
    // Same style as the folders already there: SteamID64, or the short account id.
    let name = if folders.first().is_some_and(|f| f.0.len() < 17) { (to - STEAM64_BASE).to_string() } else { to.to_string() };
    let dst = g.path.join(name);
    if dst.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        let keep = PathBuf::from(format!("{}_before-move_{}", dst.display(), chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
        copy_dir(&dst, &keep, |_| true)?;
        say!("The saves that were there are kept in {}", keep.display());
    }
    // steam_autocloud.vdf belongs to the old account's Steam Cloud.
    copy_dir(&src, &dst, |n| !n.eq_ignore_ascii_case("steam_autocloud.vdf"))?;
    say!("Copied the {} save from {from} to {}", g.name, dst.display());
    if !swap {
        return Ok(());
    }
    for e in std::fs::read_dir(&dst)?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.ends_with(".sl2") || n.ends_with(".sl2.bak") {
            // The originals are still in the old folder, so no extra copy is needed here.
            if let Err(err) = swap_file(&e.path(), to, Some(from), None, false) {
                say!("{}: not changed: {err:#}", e.file_name().to_string_lossy());
            }
        }
    }
    say!("Turn off Steam Cloud for the game first if it puts the old save back.");
    Ok(())
}

pub(crate) fn copy_dir(from: &Path, to: &Path, keep: impl Fn(&str) -> bool + Copy) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !keep(&n) {
            continue;
        }
        if e.path().is_dir() {
            copy_dir(&e.path(), &to.join(&n), keep)?;
        } else {
            std::fs::copy(e.path(), to.join(&n)).with_context(|| format!("can't copy {}", e.path().display()))?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ the ID inside the save file

const NR_KEY: [u8; 16] = [0x18, 0xF6, 0x32, 0x66, 0x05, 0xBD, 0x17, 0x8A, 0x55, 0x24, 0x52, 0x3A, 0xC0, 0xA0, 0xC6, 0x09];
const DS3_KEY: [u8; 16] = [0xFD, 0x46, 0x4D, 0x69, 0x5E, 0x69, 0xA3, 0x9A, 0x10, 0xE3, 0x19, 0xA7, 0xAC, 0xE8, 0xB7, 0xFA];

fn md5(data: &[u8]) -> [u8; 16] {
    Md5::digest(data).into()
}

fn cbc(key: &[u8; 16], iv: &[u8], data: &[u8], encrypt: bool) -> Vec<u8> {
    let aes = aes::Aes128::new(GenericArray::from_slice(key));
    let mut prev: [u8; 16] = iv.try_into().unwrap();
    let mut out = data.to_vec();
    for block in out.chunks_exact_mut(16) {
        let b = GenericArray::from_mut_slice(block);
        if encrypt {
            b.iter_mut().zip(prev).for_each(|(x, p)| *x ^= p);
            aes.encrypt_block(b);
            prev.copy_from_slice(b);
        } else {
            let this: [u8; 16] = b.as_slice().try_into().unwrap();
            aes.decrypt_block(b);
            b.iter_mut().zip(prev).for_each(|(x, p)| *x ^= p);
            prev = this;
        }
    }
    out
}

fn read_u64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

fn count(hay: &[u8], needle: &[u8]) -> usize {
    hay.windows(needle.len()).filter(|w| *w == needle).count()
}

fn replace(hay: &mut [u8], old: &[u8], new: &[u8]) {
    let mut i = 0;
    while i + old.len() <= hay.len() {
        if &hay[i..i + old.len()] == old {
            hay[i..i + old.len()].copy_from_slice(new);
            i += old.len();
        } else {
            i += 1;
        }
    }
}

/// Not encrypted: blocks of (MD5, data) at fixed places. Elden Ring and Sekiro.
fn swap_plain(raw: &[u8], regions: &[(usize, usize)], new: u64, old: Option<u64>, settings_id: Option<usize>) -> Result<(Vec<u8>, u64, usize)> {
    let end = regions.iter().map(|(c, n)| c + 16 + n).max().unwrap_or(0);
    if !raw.starts_with(b"BND4") || raw.len() < end {
        bail!("this doesn't look like a save of that game");
    }
    let ok: Vec<bool> = regions.iter().map(|&(c, n)| md5(&raw[c + 16..c + 16 + n]) == raw[c..c + 16]).collect();
    if !ok.iter().any(|&o| o) {
        bail!("none of the save's checksums match, so the file isn't what SaveVault expects. Nothing changed.");
    }
    let old = match old.or_else(|| settings_id.and_then(|at| read_u64(raw, at)).filter(|&v| steam_range(v))) {
        Some(o) => o,
        None => {
            // The Steam ID found most often (every 4 bytes, like the game stores it).
            let mut counts = std::collections::HashMap::<u64, usize>::new();
            for &(c, n) in regions {
                let b = &raw[c + 16..c + 16 + n];
                for i in (0..b.len().saturating_sub(7)).step_by(4) {
                    let v = read_u64(b, i).unwrap_or(0);
                    if steam_range(v) {
                        *counts.entry(v).or_default() += 1;
                    }
                }
            }
            counts.into_iter().max_by_key(|(_, k)| *k).map(|(v, _)| v).context("couldn't find a Steam ID inside the save")?
        }
    };
    if old == new {
        bail!("the save already has Steam ID {new}");
    }
    let (ob, nb) = (old.to_le_bytes(), new.to_le_bytes());
    let mut out = raw.to_vec();
    let mut hits = 0;
    for (&(c, n), &good) in regions.iter().zip(&ok) {
        let k = count(&out[c + 16..c + 16 + n], &ob);
        if k == 0 {
            continue;
        }
        if !good {
            bail!("a part of the save that holds the Steam ID has a wrong checksum already. Nothing changed.");
        }
        replace(&mut out[c + 16..c + 16 + n], &ob, &nb);
        let sum = md5(&out[c + 16..c + 16 + n]);
        out[c..c + 16].copy_from_slice(&sum);
        hits += k;
    }
    if hits == 0 {
        bail!("Steam ID {old} isn't inside this save");
    }
    Ok((out, old, hits))
}

/// (index, offset, size) of each entry in a BND4 file (32-byte entry headers after a 64-byte header).
fn bnd4_entries(raw: &[u8]) -> Result<Vec<(usize, usize, usize)>> {
    if !raw.starts_with(b"BND4") {
        bail!("not a BND4 save file");
    }
    let rd = |at: usize| raw.get(at..at + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let n = rd(12).unwrap_or(0);
    if !(1..1000).contains(&n) {
        bail!("the save's entry list looks wrong");
    }
    let mut v = Vec::new();
    for i in 0..n as usize {
        let h = 64 + 32 * i;
        let (Some(size), Some(off)) = (rd(h + 8), rd(h + 16)) else { continue };
        let (size, off) = (size as usize, off as usize);
        if size >= 32 && off > 0 && off + size <= raw.len() && (size - 16) % 16 == 0 {
            v.push((i, off, size));
        }
    }
    Ok(v)
}

/// Encrypted per entry (AES-128-CBC). Nightreign: [IV][data], MD5 of data[4..len-28] at
/// data[len-28..len-12]. Dark Souls III: [MD5 of IV+encrypted][IV][data].
fn swap_encrypted(raw: &[u8], ds3: bool, new: u64, old: Option<u64>) -> Result<(Vec<u8>, u64, usize)> {
    let key = if ds3 { &DS3_KEY } else { &NR_KEY };
    let entries = bnd4_entries(raw)?;
    // (iv start, data start) inside an entry
    let (iv_at, data_at) = if ds3 { (16, 32) } else { (0, 16) };
    let checksum_ok = |entry: &[u8], clean: &[u8]| {
        if ds3 {
            md5(&entry[16..]) == entry[..16]
        } else {
            clean.len() > 32 && md5(&clean[4..clean.len() - 28]) == clean[clean.len() - 28..clean.len() - 12]
        }
    };
    // The part of the clean data that is the game's own (not checksum or padding).
    // (empty for a part too small to have one; its checksum fails anyway)
    let body = |n: usize| if ds3 { 0..n } else { 4..n.saturating_sub(28).max(4) };
    let mut clean = std::collections::HashMap::new();
    let mut ok = std::collections::HashMap::new();
    for &(i, off, size) in &entries {
        let e = &raw[off..off + size];
        let c = cbc(key, &e[iv_at..iv_at + 16], &e[data_at..], false);
        ok.insert(i, checksum_ok(e, &c));
        clean.insert(i, c);
    }
    // The profile part (entry 10) holds the account's ID at offset 8.
    if ok.get(&10) != Some(&true) {
        bail!("couldn't read the save's profile part (wrong checksum), so the file isn't what SaveVault expects. Nothing changed.");
    }
    let found = read_u64(&clean[&10], 8).filter(|&v| steam_range(v)).context("the profile part doesn't hold a Steam ID where expected. Nothing changed.")?;
    let old = old.unwrap_or(found);
    if old == new {
        bail!("the save already has Steam ID {new}");
    }
    let (ob, nb) = (old.to_le_bytes(), new.to_le_bytes());
    let mut out = raw.to_vec();
    let mut hits = 0;
    let mut changed = Vec::new();
    for &(i, off, size) in &entries {
        let mut c = clean[&i].clone();
        let r = body(c.len());
        let k = count(&c[r.clone()], &ob);
        if k == 0 {
            continue;
        }
        if !ok[&i] {
            bail!("entry {i} holds the Steam ID but its checksum is already wrong. Nothing changed.");
        }
        replace(&mut c[r.clone()], &ob, &nb);
        if !ds3 {
            let n = c.len();
            let sum = md5(&c[4..n - 28]);
            c[n - 28..n - 12].copy_from_slice(&sum);
        }
        let iv = raw[off + iv_at..off + iv_at + 16].to_vec();
        out[off + data_at..off + size].copy_from_slice(&cbc(key, &iv, &c, true));
        if ds3 {
            let sum = md5(&out[off + 16..off + size]);
            out[off..off + 16].copy_from_slice(&sum);
        }
        hits += k;
        changed.push((i, off, size));
    }
    if hits == 0 {
        bail!("Steam ID {old} isn't inside this save");
    }
    // Read the result back the way the game would.
    for (_, off, size) in changed {
        let e = &out[off..off + size];
        let c = cbc(key, &e[iv_at..iv_at + 16], &e[data_at..], false);
        if !checksum_ok(e, &c) || count(&c[body(c.len())], &ob) > 0 {
            bail!("checking the new file failed. Nothing changed.");
        }
    }
    Ok((out, old, hits))
}

const ER_SLOT: (usize, usize) = (0x280010, 0x280000); // stride, size
const ER_GENERAL: (usize, usize) = (0x019003A0, 0x1800); // checksum offset, size
const SEKIRO_SLOT: (usize, usize) = (0x100010, 0x100000);
const SEKIRO_SETTINGS: (usize, usize) = (0xA003A0, 0x60000);

/// Changes the Steam ID inside one save file. `old = None`: read it from the file.
/// `out = None`: change the file itself (a copy is kept first when `keep_copy`).
pub fn swap_file(path: &Path, new: u64, old: Option<u64>, out: Option<&Path>, keep_copy: bool) -> Result<u64> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_default();
    let raw = std::fs::read(path).with_context(|| format!("can't read {}", path.display()))?;
    if raw.iter().take(4096).all(|&b| b == 0) {
        bail!("the file is empty (all zeros). It may be broken; try Steam Cloud or a backup.");
    }
    let new = to64(new);
    let old = old.map(to64);
    let slots = |(stride, size): (usize, usize)| (0..10).map(move |n| (0x300 + n * stride, size));
    let (data, old, hits) = if name.starts_with("ER") {
        swap_plain(&raw, &slots(ER_SLOT).chain([ER_GENERAL]).collect::<Vec<_>>(), new, old, None)?
    } else if name.starts_with("NR") {
        swap_encrypted(&raw, false, new, old)?
    } else if name.starts_with("DS3") {
        swap_encrypted(&raw, true, new, old)?
    } else if name.starts_with('S') && name.contains(".SL2") {
        swap_plain(&raw, &slots(SEKIRO_SLOT).chain([SEKIRO_SETTINGS]).collect::<Vec<_>>(), new, old, Some(0xA003D4))?
    } else {
        bail!("changing the ID inside the file works for Elden Ring (ER0000.sl2), Nightreign (NR0000.sl2), Dark Souls III (DS30000.sl2) and Sekiro (S0000.sl2)");
    };
    let target = out.unwrap_or(path);
    if keep_copy && target == path {
        let keep = PathBuf::from(format!("{}.before-id-swap_{}", path.display(), chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
        std::fs::copy(path, &keep)?;
        say!("Kept the original as {}", keep.display());
    }
    let tmp = PathBuf::from(format!("{}.part", target.display()));
    std::fs::write(&tmp, &data).with_context(|| format!("can't write {}", tmp.display()))?;
    std::fs::rename(&tmp, target)?;
    say!("{}: Steam ID {old} -> {new} ({hits} places), checksums updated: {}", path.file_name().unwrap_or_default().to_string_lossy(), target.display());
    Ok(old)
}

#[cfg(test)]
mod tests {
    use super::*;
    const OLD: u64 = 76561198000000001;
    const NEW: u64 = 76561198000000002;

    #[test]
    fn cbc_matches_nist() {
        // NIST SP 800-38A F.2.1, first block
        let key: [u8; 16] = [0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf, 0x4f, 0x3c];
        let iv: Vec<u8> = (0..16).collect();
        let pt = [0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93, 0x17, 0x2a];
        let ct = cbc(&key, &iv, &pt, true);
        assert_eq!(ct, [0x76, 0x49, 0xab, 0xac, 0x81, 0x19, 0xb2, 0x46, 0xce, 0xe9, 0x8e, 0x9b, 0x12, 0xe9, 0x19, 0x7d]);
        assert_eq!(cbc(&key, &iv, &ct, false), pt);
    }

    fn noise(n: usize, seed: u64) -> Vec<u8> {
        let mut x = seed | 1;
        (0..n).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x as u8 }).collect()
    }

    /// A fake BND4 with 12 encrypted entries; entries 0, 3 and 10 hold the old ID (10 at offset 8).
    fn fake_encrypted(ds3: bool, break_entry: Option<usize>) -> Vec<u8> {
        let key = if ds3 { &DS3_KEY } else { &NR_KEY };
        let n = 12;
        let mut hdr = vec![0u8; 64 + 32 * n];
        hdr[..4].copy_from_slice(b"BND4");
        hdr[12..16].copy_from_slice(&(n as i32).to_le_bytes());
        let mut data = Vec::new();
        for i in 0..n {
            let mut c = noise(0x1000, i as u64 + 7);
            if [0, 3, 10].contains(&i) {
                for p in [8, 500, 0x1000 - 200] {
                    c[p..p + 8].copy_from_slice(&OLD.to_le_bytes());
                }
            }
            if !ds3 {
                let sum = md5(&c[4..0x1000 - 28]);
                c[0x1000 - 28..0x1000 - 12].copy_from_slice(&sum);
            }
            if break_entry == Some(i) {
                c[20] ^= 1;
            }
            let iv = noise(16, 99 + i as u64);
            let mut e = Vec::new();
            if ds3 {
                e.extend([0u8; 16]);
            }
            e.extend(&iv);
            e.extend(cbc(key, &iv, &c, true));
            if ds3 && break_entry != Some(i) {
                let sum = md5(&e[16..]);
                e[..16].copy_from_slice(&sum);
            }
            let h = 64 + 32 * i;
            hdr[h..h + 8].copy_from_slice(&[0x40, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
            hdr[h + 8..h + 12].copy_from_slice(&(e.len() as i32).to_le_bytes());
            hdr[h + 16..h + 20].copy_from_slice(&((64 + 32 * n + data.len()) as i32).to_le_bytes());
            data.extend(e);
        }
        hdr.extend(data);
        hdr
    }

    #[test]
    fn encrypted_saves_get_the_new_id_and_valid_checksums() {
        for ds3 in [false, true] {
            let raw = fake_encrypted(ds3, None);
            let (out, old, hits) = swap_encrypted(&raw, ds3, NEW, None).unwrap();
            assert_eq!((old, hits), (OLD, 9));
            // Reading it again finds the new ID and valid checksums (swapping back works).
            let (_, back, _) = swap_encrypted(&out, ds3, OLD, None).unwrap();
            assert_eq!(back, NEW);
            // A tiny entry (32 bytes) must be skipped, not crash.
            let mut tiny = raw.clone();
            tiny[64 + 8..64 + 12].copy_from_slice(&32i32.to_le_bytes());
            let _ = swap_encrypted(&tiny, ds3, NEW, None);
            // A part that holds the ID with a broken checksum: refuse.
            assert!(swap_encrypted(&fake_encrypted(ds3, Some(3)), ds3, NEW, None).is_err());
        }
    }

    #[test]
    fn plain_saves_get_the_new_id_and_valid_checksums() {
        let regions: Vec<(usize, usize)> = (0..3).map(|n| (0x300 + n * 0x1010, 0x1000)).collect();
        let mut raw = vec![0u8; 0x300 + 3 * 0x1010];
        raw[..4].copy_from_slice(b"BND4");
        for (k, &(c, n)) in regions.iter().enumerate() {
            if k != 1 {
                raw[c + 16..c + 16 + n].copy_from_slice(&noise(n, k as u64 + 1));
                raw[c + 16 + 64..c + 16 + 72].copy_from_slice(&OLD.to_le_bytes());
            }
            let sum = md5(&raw[c + 16..c + 16 + n]);
            raw[c..c + 16].copy_from_slice(&sum);
        }
        let (out, old, hits) = swap_plain(&raw, &regions, NEW, None, None).unwrap();
        assert_eq!((old, hits), (OLD, 2));
        assert!(regions.iter().all(|&(c, n)| md5(&out[c + 16..c + 16 + n]) == out[c..c + 16]));
        assert_eq!(count(&out, &OLD.to_le_bytes()), 0);
        // Broken checksum where the ID is: refuse.
        let mut bad = raw.clone();
        bad[0x300 + 16 + 5] ^= 1;
        assert!(swap_plain(&bad, &regions, NEW, None, None).is_err());
    }

    #[test]
    fn steam_accounts_from_loginusers() {
        let vdf = "\"users\"\n{\n\t\"76561198000000002\"\n\t{\n\t\t\"AccountName\"\t\t\"me\"\n\t\t\"PersonaName\"\t\t\"Me\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n";
        let a = parse_loginusers(vdf);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].id, a[0].login.as_str(), a[0].name.as_str(), a[0].recent), (76561198000000002, "me", "Me", true));
    }
}
