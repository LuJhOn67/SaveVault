//! Backups are plain .zip files. Format 2 (current):
//!   files/<n>/...      saves from location n (a folder or one file)
//!   registry/<n>.reg   registry key n
//!   savevault.json     game name, where each location came from, when
//! Format 1 (first version) had a single location under `files/`; it still restores.
//!
//! Format 3 ("snapshot", `.svb`): a small JSON file listing every save file with its hash.
//! The file contents live once in `<game folder>/data/<ab>/<hash>` (gzip), shared by all
//! snapshots of that game, so a file that didn't change takes no extra space and isn't read
//! again. Export turns a snapshot back into a normal format 2 zip.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};
use walkdir::WalkDir;
use zip::{
    read::ZipFile,
    write::{FileOptions, SimpleFileOptions},
    AesMode, CompressionMethod, ZipArchive, ZipWriter,
};

use crate::{config::Config, paths, registry};

pub const MANIFEST: &str = "savevault.json";
pub const SAFETY_NOTE: &str = "before-restore";
pub const SNAP_EXT: &str = "svb";
const DATA_DIR: &str = "data";
const LOCK_FILE: &str = ".lock";

/// The password that locks the second copies (see `mirror_one`). Locked zips are standard
/// AES-256 zips, so 7-Zip or WinRAR open them too with the same password.
static PASSWORD: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);
/// A password is set in the settings (even if it couldn't be read, e.g. a locked keyring).
static LOCK_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_password(pw: Option<String>, wanted: bool) {
    LOCK_WANTED.store(wanted, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut p) = PASSWORD.write() {
        *p = pw.filter(|p| !p.is_empty());
    }
}

fn password() -> Option<String> {
    PASSWORD.read().ok()?.clone()
}

/// Zip options; locked with AES-256 when `pw` is given.
fn zip_opts(pw: Option<&str>) -> FileOptions<'_, ()> {
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    match pw {
        Some(pw) => opts.with_aes_encryption(AesMode::Aes256, pw),
        None => opts,
    }
}

/// Opens zip entry `i`, unlocking it with the password when it's locked.
fn open_entry<R: Read + Seek>(ar: &mut ZipArchive<R>, i: usize) -> Result<ZipFile<'_, R>> {
    let locked = ar.by_index_raw(i)?.encrypted();
    if !locked {
        return Ok(ar.by_index(i)?);
    }
    let pw = password().context("this backup is locked with a password; enter it in Settings > Second copy")?;
    ar.by_index_decrypt(i, pw.as_bytes()).map_err(|e| match e {
        zip::result::ZipError::InvalidPassword => anyhow!("wrong password for this locked backup"),
        e => e.into(),
    })
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Dir,
    File,
}

/// One place a game keeps saves.
#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    /// The game's install folder, when the save lives inside it.
    pub base: Option<PathBuf>,
}

#[derive(Default, Debug)]
pub struct Sources {
    pub items: Vec<Source>,
    pub registry: Vec<String>,
    /// Restoring clears old files first (games added by folder).
    pub clean: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RootEntry {
    /// Tokenized original location.
    pub source: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    pub tool: String,
    pub format: u32,
    pub game: String,
    /// RFC 3339, local time.
    pub created: String,
    pub files: u64,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default)]
    pub roots: Vec<RootEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registry: Vec<String>,
    #[serde(default)]
    pub clean: bool,
    /// Changes when any save file changes; automatic backups skip games whose saves didn't change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Format 3: every file and where its contents are stored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
    /// Format 3: empty folders, as (location, path).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dirs: Vec<(usize, String)>,
    /// Format 3: stored registry exports, same order as `registry`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reg_blobs: Vec<String>,
    /// Format 3: disk space this snapshot added (files that were new or changed).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub new_bytes: u64,
    // format 1
    #[serde(default, skip_serializing)]
    source: Option<String>,
    #[serde(default, skip_serializing)]
    kind: Option<Kind>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// One file in a snapshot.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    /// Index into `roots`.
    pub root: usize,
    /// Path inside the location, `/` separated. Empty when the location is a single file.
    pub path: String,
    pub hash: String,
    pub size: u64,
    /// Modified time in ns since 1970, to skip re-reading unchanged files.
    pub mtime: u64,
}

pub struct BackupInfo {
    pub path: PathBuf,
    pub manifest: Manifest,
    pub size: u64,
}

pub struct RestoreReport {
    pub targets: Vec<PathBuf>,
    pub files: u64,
    pub registry: usize,
    pub safety: Option<BackupInfo>,
    pub warnings: Vec<String>,
}

pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let t = t.trim().trim_end_matches('.').trim().to_string();
    if t.is_empty() { "game".into() } else { t }
}

pub fn game_dir(root: &Path, game: &str) -> PathBuf {
    root.join(safe_name(game))
}

fn has_content(p: &Path) -> bool {
    match fs::metadata(p) {
        Ok(m) if m.is_dir() => fs::read_dir(p).map(|mut r| r.next().is_some()).unwrap_or(false),
        Ok(_) => true,
        Err(_) => false,
    }
}

// ---------------------------------------------------------------- backup

/// Is this file a backup (a zip or a snapshot)?
pub fn is_backup_file(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip") || x.eq_ignore_ascii_case(SNAP_EXT))
}

pub fn is_snapshot(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case(SNAP_EXT))
}

/// Only one program at a time may write to or clean up a game's backups (the window, the
/// scheduled backup and the game watcher can all run at once). Unlocks when dropped.
pub struct GameLock(#[allow(dead_code)] fs::File);

pub fn lock_game(root: &Path, game: &str) -> Result<GameLock> {
    let dir = game_dir(root, game);
    fs::create_dir_all(&dir).with_context(|| format!("can't create {}", dir.display()))?;
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))
        .with_context(|| format!("can't open the lock file in {}", dir.display()))?;
    f.lock()?;
    Ok(GameLock(f))
}

/// `plain`: a normal zip with everything inside. Otherwise a snapshot that only stores
/// files that are new or changed since earlier snapshots.
pub fn backup(game: &str, src: &Sources, root: &Path, note: Option<&str>, plain: bool) -> Result<BackupInfo> {
    if src.items.is_empty() && src.registry.is_empty() {
        bail!("nothing to back up for {game}");
    }
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    let dir = game_dir(root, game);
    let _lock = lock_game(root, game)?;
    let now = chrono::Local::now();
    let mut base = format!("{}_{}", safe_name(game), now.format("%Y-%m-%d_%H-%M-%S"));
    if let Some(n) = note {
        base.push('_');
        base.push_str(&safe_name(n));
    }
    let ext = if plain { "zip" } else { SNAP_EXT };
    let mut out = dir.join(format!("{base}.{ext}"));
    let mut i = 2;
    while out.exists() {
        out = dir.join(format!("{base}_{i}.{ext}"));
        i += 1;
    }
    // Write to .part and rename at the end, so a crash never leaves a half backup that looks whole.
    let part = out.with_extension(format!("{ext}.part"));
    let manifest = Manifest {
        tool: "SaveVault".into(),
        format: if plain { 2 } else { 3 },
        game: game.to_string(),
        created: now.to_rfc3339(),
        files: 0,
        bytes: 0,
        note: note.map(str::to_string),
        roots: vec![],
        registry: vec![],
        clean: src.clean,
        fingerprint: Some(fingerprint(src)?),
        entries: vec![],
        dirs: vec![],
        reg_blobs: vec![],
        new_bytes: 0,
        source: None,
        kind: None,
    };
    let written = if plain { write_zip(src, &part, manifest) } else { write_snapshot(src, &dir, &part, manifest) };
    match written {
        Ok(manifest) => {
            fs::rename(&part, &out)?;
            let size = backup_size(&out, &manifest);
            Ok(BackupInfo { path: out, manifest, size })
        }
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

/// Disk space a backup takes: the zip, or what a snapshot added.
fn backup_size(path: &Path, m: &Manifest) -> u64 {
    let own = fs::metadata(path).map(|x| x.len()).unwrap_or(0);
    if is_snapshot(path) { own + m.new_bytes } else { own }
}

fn mtime_ns(m: &fs::Metadata) -> u64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

fn blob_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join(DATA_DIR).join(&hash[..2]).join(hash)
}

/// Hashes and stores one file (gzip). Returns (hash, bytes added to the disk; 0 if it was already stored).
fn store_blob(dir: &Path, reader: &mut dyn Read) -> Result<(String, u64)> {
    let data = dir.join(DATA_DIR);
    fs::create_dir_all(&data)?;
    let tmp = data.join(format!("incoming-{}-{:?}.part", std::process::id(), std::thread::current().id()));
    let mut hasher = blake3::Hasher::new();
    {
        let f = fs::File::create(&tmp).with_context(|| format!("can't write {}", tmp.display()))?;
        let mut gz = flate2::write::GzEncoder::new(io::BufWriter::new(f), flate2::Compression::default());
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    drop(gz);
                    let _ = fs::remove_file(&tmp);
                    return Err(e.into());
                }
            };
            hasher.update(&buf[..n]);
            gz.write_all(&buf[..n])?;
        }
        gz.finish()?.flush()?;
    }
    let hash = hasher.finalize().to_hex().to_string();
    let dest = blob_path(dir, &hash);
    if dest.exists() {
        fs::remove_file(&tmp)?;
        return Ok((hash, 0));
    }
    fs::create_dir_all(dest.parent().unwrap())?;
    let len = fs::metadata(&tmp)?.len();
    fs::rename(&tmp, &dest)?;
    Ok((hash, len))
}

fn open_blob(dir: &Path, hash: &str) -> Result<impl Read> {
    let p = blob_path(dir, hash);
    let f = fs::File::open(&p).with_context(|| format!("stored file {} is missing from {}", hash, dir.join(DATA_DIR).display()))?;
    Ok(flate2::read::GzDecoder::new(io::BufReader::new(f)))
}

/// The newest snapshot's files, to skip re-reading files that didn't change.
fn known_files(dir: &Path) -> std::collections::HashMap<(String, String), (u64, u64, String)> {
    let mut snaps: Vec<(String, Manifest)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_snapshot(p))
        .filter_map(|p| read_manifest(&p).ok().map(|m| (m.created.clone(), m)))
        .collect();
    snaps.sort_by(|a, b| b.0.cmp(&a.0));
    let mut map = std::collections::HashMap::new();
    if let Some((_, m)) = snaps.into_iter().next() {
        for e in &m.entries {
            if let Some(r) = m.roots.get(e.root) {
                map.insert((r.source.to_lowercase(), e.path.to_lowercase()), (e.size, e.mtime, e.hash.clone()));
            }
        }
    }
    map
}

fn write_snapshot(src: &Sources, dir: &Path, out: &Path, mut m: Manifest) -> Result<Manifest> {
    let known = known_files(dir);
    let add = |m: &mut Manifest, root: usize, rel: String, path: &Path, meta: &fs::Metadata| -> Result<()> {
        let (size, mtime) = (meta.len(), mtime_ns(meta));
        let key = (m.roots[root].source.to_lowercase(), rel.to_lowercase());
        let hash = match known.get(&key) {
            Some((s, t, h)) if *s == size && *t == mtime && blob_path(dir, h).exists() => h.clone(),
            _ => {
                let mut f = fs::File::open(path)
                    .with_context(|| format!("can't read {} (is the game holding it open?)", path.display()))?;
                let (h, added) = store_blob(dir, &mut f).with_context(|| format!("failed while reading {}", path.display()))?;
                m.new_bytes += added;
                h
            }
        };
        m.entries.push(Entry { root, path: rel, hash, size, mtime });
        m.files += 1;
        m.bytes += size;
        Ok(())
    };

    for (i, s) in src.items.iter().enumerate() {
        let meta = fs::metadata(&s.path)
            .with_context(|| format!("save location not found: {}", s.path.display()))?;
        let kind = if meta.is_dir() { Kind::Dir } else { Kind::File };
        m.roots.push(RootEntry {
            source: paths::tokenize(&s.path),
            kind,
            base: s.base.as_deref().map(paths::tokenize),
        });
        if kind == Kind::File {
            add(&mut m, i, String::new(), &s.path, &meta)?;
            continue;
        }
        for entry in WalkDir::new(&s.path).min_depth(1).sort_by_file_name() {
            let entry = entry.with_context(|| format!("can't read inside {}", s.path.display()))?;
            let rel = zip_name(entry.path().strip_prefix(&s.path)?);
            if entry.file_type().is_dir() {
                if fs::read_dir(entry.path()).map(|mut r| r.next().is_none()).unwrap_or(false) {
                    m.dirs.push((i, rel));
                }
            } else if entry.file_type().is_file() {
                let meta = entry.metadata()?;
                add(&mut m, i, rel, entry.path(), &meta)?;
            }
        }
    }

    for key in &src.registry {
        let data = registry::export(key)?;
        let (h, added) = store_blob(dir, &mut data.as_slice())?;
        m.new_bytes += added;
        m.reg_blobs.push(h);
        m.registry.push(key.clone());
    }

    let text = serde_json::to_string_pretty(&m)?;
    fs::write(out, text).with_context(|| format!("can't write {}", out.display()))?;
    Ok(m)
}

/// Deletes stored files no snapshot uses anymore (after backups were deleted).
/// The caller holds the game's lock. Returns bytes freed.
fn collect_garbage(dir: &Path) -> Result<u64> {
    let data = dir.join(DATA_DIR);
    if !data.is_dir() {
        return Ok(0);
    }
    let mut used = std::collections::HashSet::new();
    for e in fs::read_dir(dir)?.flatten() {
        let p = e.path();
        if is_snapshot(&p) {
            // A snapshot we can't read keeps everything, so nothing it needs gets deleted by mistake.
            let m = read_manifest(&p).with_context(|| format!("{} is unreadable, not cleaning up", p.display()))?;
            used.extend(m.entries.into_iter().map(|e| e.hash));
            used.extend(m.reg_blobs);
        }
    }
    let mut freed = 0;
    for e in WalkDir::new(&data).min_depth(1).into_iter().flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy();
        if !used.contains(name.as_ref()) {
            freed += e.metadata().map(|m| m.len()).unwrap_or(0);
            let _ = fs::remove_file(e.path());
        }
    }
    for e in fs::read_dir(&data)?.flatten() {
        let _ = fs::remove_dir(e.path()); // only if empty
    }
    let _ = fs::remove_dir(&data);
    Ok(freed)
}

/// Deletes one backup (and the stored files only it used).
pub fn delete_backup(root: &Path, path: &Path) -> Result<()> {
    let m = read_manifest(path)?;
    let dir = path.parent().context("bad backup path")?.to_path_buf();
    let _lock = lock_game(root, &m.game)?;
    fs::remove_file(path).with_context(|| format!("can't delete {}", path.display()))?;
    if is_snapshot(path) {
        collect_garbage(&dir)?;
    }
    Ok(())
}

/// Disk space all of a game's backups take.
pub fn game_disk_usage(root: &Path, game: &str) -> u64 {
    WalkDir::new(game_dir(root, game))
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// FNV-1a, so fingerprints stay the same across program versions.
struct Fnv(u64);

impl Fnv {
    fn bytes(&mut self, b: &[u8]) {
        for x in b {
            self.0 ^= *x as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    fn file(&mut self, rel: &str, m: &fs::Metadata) {
        self.bytes(rel.to_lowercase().as_bytes());
        self.bytes(&m.len().to_le_bytes());
        let t = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        self.bytes(&t.to_le_bytes());
    }
}

/// A short code that changes whenever any save file (name, size, time) or registry key changes.
pub fn fingerprint(src: &Sources) -> Result<String> {
    let mut h = Fnv(0xcbf29ce484222325);
    for s in &src.items {
        h.bytes(paths::tokenize(&s.path).to_lowercase().as_bytes());
        h.bytes(b"\0");
        let meta = fs::metadata(&s.path)
            .with_context(|| format!("save location not found: {}", s.path.display()))?;
        if meta.is_file() {
            h.file("", &meta);
            continue;
        }
        for e in WalkDir::new(&s.path).min_depth(1).sort_by_file_name().into_iter().flatten() {
            if e.file_type().is_file() {
                if let Ok(m) = e.metadata() {
                    h.file(&zip_name(e.path().strip_prefix(&s.path)?), &m);
                }
            }
        }
    }
    for k in &src.registry {
        h.bytes(k.to_lowercase().as_bytes());
        h.bytes(&registry::export(k)?);
    }
    Ok(format!("{:016x}", h.0))
}

/// Moves every backup (zips, snapshots and their stored files) from one backups folder to
/// another (e.g. to another drive). Returns how many backups were moved.
pub fn move_backups(from: &Path, to: &Path) -> Result<usize> {
    if !from.is_dir() || fs::canonicalize(from).ok() == fs::canonicalize(to).ok() {
        return Ok(0);
    }
    let mut n = 0;
    for game in fs::read_dir(from)?.flatten().filter(|e| e.path().is_dir()) {
        let src_dir = game.path();
        let has_backups = fs::read_dir(&src_dir)?.flatten().any(|e| is_backup_file(&e.path()));
        if !has_backups {
            continue;
        }
        let dest_dir = to.join(game.file_name());
        // Stored files first, then the backups that point at them.
        let mut files: Vec<PathBuf> = WalkDir::new(&src_dir)
            .min_depth(1)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .filter(|p| p.file_name().is_some_and(|f| f != LOCK_FILE) && !p.extension().is_some_and(|x| x == "part"))
            .collect();
        files.sort_by_key(|p| is_backup_file(p) && p.parent() == Some(src_dir.as_path()));
        for p in files {
            let rel = p.strip_prefix(&src_dir)?;
            let dest = dest_dir.join(rel);
            fs::create_dir_all(dest.parent().unwrap())?;
            let len = fs::metadata(&p)?.len();
            let same = fs::metadata(&dest).map(|m| m.len() == len).unwrap_or(false);
            if !same {
                fs::copy(&p, &dest).with_context(|| format!("can't copy to {}", dest.display()))?;
                if fs::metadata(&dest)?.len() != len {
                    bail!("copy of {} came out wrong, stopped", p.display());
                }
            }
            fs::remove_file(&p).with_context(|| format!("copied but couldn't delete {}", p.display()))?;
            if is_backup_file(&p) && p.parent() == Some(src_dir.as_path()) {
                n += 1;
            }
        }
        let _ = fs::remove_file(src_dir.join(LOCK_FILE));
        // Remove the emptied folders, deepest first.
        let mut dirs: Vec<PathBuf> = WalkDir::new(&src_dir).into_iter().flatten().filter(|e| e.file_type().is_dir()).map(|e| e.into_path()).collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
        for d in dirs {
            let _ = fs::remove_dir(d); // only if empty
        }
    }
    Ok(n)
}

fn zip_name(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

fn write_zip(src: &Sources, out: &Path, mut m: Manifest) -> Result<Manifest> {
    let f = fs::File::create(out).with_context(|| format!("can't create {}", out.display()))?;
    let mut zw = ZipWriter::new(io::BufWriter::new(f));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for (i, s) in src.items.iter().enumerate() {
        let meta = fs::metadata(&s.path)
            .with_context(|| format!("save location not found: {}", s.path.display()))?;
        let kind = if meta.is_dir() { Kind::Dir } else { Kind::File };
        m.roots.push(RootEntry {
            source: paths::tokenize(&s.path),
            kind,
            base: s.base.as_deref().map(paths::tokenize),
        });
        if kind == Kind::File {
            let name = s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("save".into());
            m.bytes += add_file(&mut zw, &s.path, &format!("files/{i}/{name}"), opts)?;
            m.files += 1;
            continue;
        }
        for entry in WalkDir::new(&s.path).min_depth(1) {
            let entry = entry.with_context(|| format!("can't read inside {}", s.path.display()))?;
            let name = format!("files/{i}/{}", zip_name(entry.path().strip_prefix(&s.path)?));
            if entry.file_type().is_dir() {
                zw.add_directory(name, opts)?;
            } else if entry.file_type().is_file() {
                m.bytes += add_file(&mut zw, entry.path(), &name, opts)?;
                m.files += 1;
            }
        }
    }

    for key in &src.registry {
        let data = registry::export(key)?;
        zw.start_file(format!("registry/{}.reg", m.registry.len()), opts)?;
        zw.write_all(&data)?;
        m.registry.push(key.clone());
    }

    zw.start_file(MANIFEST, opts)?;
    zw.write_all(serde_json::to_string_pretty(&m)?.as_bytes())?;
    zw.finish()?.flush()?;
    Ok(m)
}

fn add_file<W: Write + Seek>(zw: &mut ZipWriter<W>, path: &Path, name: &str, opts: SimpleFileOptions) -> Result<u64> {
    let mut f = fs::File::open(path)
        .with_context(|| format!("can't read {} (is the game holding it open?)", path.display()))?;
    let len = f.metadata()?.len();
    zw.start_file(name, opts.large_file(len >= 0xFFFF_FFFF))?;
    io::copy(&mut f, zw).with_context(|| format!("failed while reading {}", path.display()))
}

// ---------------------------------------------------------------- reading backups

pub fn read_manifest(zip: &Path) -> Result<Manifest> {
    if is_snapshot(zip) {
        let text = fs::read_to_string(zip).with_context(|| format!("can't open {}", zip.display()))?;
        return serde_json::from_str(&text).with_context(|| format!("{} is broken", zip.display()));
    }
    let f = fs::File::open(zip).with_context(|| format!("can't open {}", zip.display()))?;
    let mut ar = ZipArchive::new(f).with_context(|| format!("{} is not a valid zip", zip.display()))?;
    let i = ar
        .index_for_name(MANIFEST)
        .with_context(|| format!("{} is not a SaveVault backup (no {MANIFEST})", zip.display()))?;
    let mut text = String::new();
    open_entry(&mut ar, i)?.read_to_string(&mut text)?;
    let mut m: Manifest = serde_json::from_str(&text)?;
    if m.format < 2 && m.roots.is_empty() {
        if let Some(source) = m.source.take() {
            m.roots.push(RootEntry { source, kind: m.kind.unwrap_or_default(), base: None });
            m.clean = true;
        }
    }
    Ok(m)
}

/// Newest first.
pub fn list_backups(root: &Path, game: &str) -> Vec<BackupInfo> {
    let mut v: Vec<BackupInfo> = fs::read_dir(game_dir(root, game))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| is_backup_file(&e.path()))
        .filter_map(|e| {
            let path = e.path();
            let manifest = read_manifest(&path).ok()?;
            let size = backup_size(&path, &manifest);
            Some(BackupInfo { path, manifest, size })
        })
        .collect();
    v.sort_by(|a, b| {
        let t = |x: &BackupInfo| chrono::DateTime::parse_from_rfc3339(&x.manifest.created).ok();
        t(b).cmp(&t(a))
    });
    v
}

// ---------------------------------------------------------------- restore

/// `{APPDATA}\Konami\SH2` -> `APPDATA\Konami\SH2`, `D:\Games\X` -> `D\Games\X`
fn flatten(source: &str) -> PathBuf {
    PathBuf::from(source.replace(['{', '}', ':'], "").trim_start_matches('\\'))
}

/// Puts a backup back.
/// `to = None`: every location goes back where the game reads it (`home` decides the exact path).
///   The saves there now are backed up first (note "before-restore"). Games added by folder get
///   their folder cleared first unless `merge`.
/// `to = Some(dir)`: just extracts into `dir`, nothing is deleted or imported into the registry.
/// `only`: just these files (`FileSig::key` from `backup_files`); nothing is cleared and no
///   registry is imported.
pub fn restore(
    zip: &Path,
    backup_root: &Path,
    to: Option<&Path>,
    merge: bool,
    plain: bool,
    home: &dyn Fn(&Manifest, &RootEntry) -> PathBuf,
    only: Option<&std::collections::HashSet<String>>,
) -> Result<RestoreReport> {
    let m = read_manifest(zip)?;
    let at_home = to.is_none();
    let targets: Vec<PathBuf> = m
        .roots
        .iter()
        .map(|r| match to {
            None => home(&m, r),
            Some(to) if m.roots.len() == 1 => {
                if r.kind == Kind::File && to.is_dir() {
                    let name = paths::expand(&r.source).file_name().map(|n| n.to_owned());
                    to.join(name.unwrap_or_else(|| "save".into()))
                } else {
                    to.to_path_buf()
                }
            }
            Some(to) => to.join(flatten(&r.source)),
        })
        .collect();

    let mut safety = None;
    if at_home {
        let items: Vec<Source> = targets
            .iter()
            .zip(&m.roots)
            .filter(|(t, _)| has_content(t))
            .map(|(t, r)| Source { path: t.clone(), base: r.base.as_deref().map(paths::expand) })
            .collect();
        let registry: Vec<String> = m.registry.iter().filter(|k| registry::exists(k)).cloned().collect();
        if !items.is_empty() || !registry.is_empty() {
            let now = Sources { items, registry, clean: m.clean };
            safety = Some(
                backup(&m.game, &now, backup_root, Some(SAFETY_NOTE), plain)
                    .context("couldn't back up the current saves first, so nothing was changed")?,
            );
        }
    }

    for (t, r) in targets.iter().zip(&m.roots) {
        match r.kind {
            Kind::Dir => {
                if t.exists() && !t.is_dir() {
                    bail!("{} is a file, but the backup has a folder there", t.display());
                }
                if at_home && m.clean && !merge && only.is_none() && t.is_dir() {
                    clear_dir(t).with_context(|| match &safety {
                        Some(s) => format!(
                            "couldn't clear old saves (close the game?). Your saves are safe in {}",
                            s.path.display()
                        ),
                        None => "couldn't clear old saves (close the game?)".into(),
                    })?;
                }
                fs::create_dir_all(t)?;
            }
            Kind::File => {
                if let Some(parent) = t.parent() {
                    fs::create_dir_all(parent)?;
                }
            }
        }
    }

    let wanted = |root: usize, rel: &str| {
        only.is_none_or(|o| o.contains(&sig_key(m.roots.get(root).map_or("", |r| &r.source), rel)))
    };
    let (files, mut regs) = if is_snapshot(zip) {
        extract_snapshot(zip, &m, &targets, backup_root, &wanted)?
    } else {
        extract_zip(zip, &m, &targets, &wanted)?
    };
    if only.is_some() {
        regs.clear();
    }

    let mut warnings = Vec::new();
    let mut reg_done = 0;
    for (n, data) in regs {
        let label = m.registry.get(n).cloned().unwrap_or_else(|| format!("registry #{n}"));
        match to {
            None => match registry::import(&data) {
                Ok(()) => reg_done += 1,
                Err(e) => warnings.push(format!("{label}: {e:#}")),
            },
            Some(to) => {
                let dir = to.join("registry");
                fs::create_dir_all(&dir)?;
                fs::write(dir.join(format!("{n}.reg")), data)?;
                reg_done += 1;
            }
        }
    }
    Ok(RestoreReport { targets, files, registry: reg_done, safety, warnings })
}

fn write_out(dest: &Path, data: &mut dyn Read) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = fs::File::create(dest)
        .with_context(|| format!("can't write {} (is the game running?)", dest.display()))?;
    io::copy(data, &mut out)?;
    Ok(())
}

type Extracted = (u64, Vec<(usize, Vec<u8>)>);

/// `wanted(root, path)` picks the files to write (path as in `backup_files`).
fn extract_snapshot(
    snap: &Path,
    m: &Manifest,
    targets: &[PathBuf],
    backup_root: &Path,
    wanted: &dyn Fn(usize, &str) -> bool,
) -> Result<Extracted> {
    let dir = snap.parent().context("bad backup path")?;
    // Nothing may clean up the stored files while we read them.
    let _lock = lock_game(backup_root, &m.game).ok();
    for (root, rel) in &m.dirs {
        if let (Some(t), Some(Kind::Dir)) = (targets.get(*root), m.roots.get(*root).map(|r| r.kind)) {
            fs::create_dir_all(t.join(rel))?;
        }
    }
    let mut files = 0;
    for e in &m.entries {
        let (Some(t), Some(r)) = (targets.get(e.root), m.roots.get(e.root)) else { continue };
        if !wanted(e.root, &e.path) {
            continue;
        }
        let dest = match r.kind {
            Kind::Dir => {
                let rel = Path::new(&e.path);
                // Same rule as zips: no `..` or absolute paths.
                if e.path.is_empty() || rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                    continue;
                }
                t.join(rel)
            }
            Kind::File => t.clone(),
        };
        write_out(&dest, &mut open_blob(dir, &e.hash)?)?;
        files += 1;
    }
    let mut regs = Vec::new();
    for (n, h) in m.reg_blobs.iter().enumerate() {
        let mut data = Vec::new();
        open_blob(dir, h)?.read_to_end(&mut data)?;
        regs.push((n, data));
    }
    Ok((files, regs))
}

fn extract_zip(zip: &Path, m: &Manifest, targets: &[PathBuf], wanted: &dyn Fn(usize, &str) -> bool) -> Result<Extracted> {
    let mut ar = ZipArchive::new(fs::File::open(zip)?)?;
    let mut files = 0;
    let mut regs: Vec<(usize, Vec<u8>)> = Vec::new();
    for i in 0..ar.len() {
        let mut e = open_entry(&mut ar, i)?;
        // enclosed_name refuses `..` and absolute paths, so a bad zip can't write outside the target.
        let Some(name) = e.enclosed_name() else { continue };
        let parts: Vec<String> = name.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        match parts.first().map(String::as_str) {
            Some("files") => {
                let (idx, rest) = if m.format < 2 {
                    (0, &parts[1..])
                } else {
                    match parts.get(1).and_then(|s| s.parse::<usize>().ok()) {
                        Some(n) => (n, &parts[2..]),
                        None => continue,
                    }
                };
                let (Some(t), Some(r)) = (targets.get(idx), m.roots.get(idx)) else { continue };
                if rest.is_empty() {
                    continue;
                }
                let dest = match r.kind {
                    Kind::Dir => t.join(rest.iter().collect::<PathBuf>()),
                    Kind::File => t.clone(),
                };
                if e.is_dir() {
                    fs::create_dir_all(&dest)?;
                    continue;
                }
                let rel = if r.kind == Kind::File { String::new() } else { rest.join("/") };
                if !wanted(idx, &rel) {
                    continue;
                }
                write_out(&dest, &mut e)?;
                files += 1;
            }
            Some("registry") if parts.len() == 2 => {
                if let Some(n) = parts[1].strip_suffix(".reg").and_then(|s| s.parse::<usize>().ok()) {
                    let mut data = Vec::new();
                    e.read_to_end(&mut data)?;
                    regs.push((n, data));
                }
            }
            _ => {}
        }
    }
    Ok((files, regs))
}

/// Turns a snapshot into a normal zip (format 2) that works on its own; locked when `pw` is given.
pub fn snapshot_to_zip(snap: &Path, out: &Path, pw: Option<&str>) -> Result<()> {
    let mut m = read_manifest(snap)?;
    let dir = snap.parent().context("bad backup path")?;
    let part = out.with_extension("zip.part");
    let r = (|| -> Result<()> {
        let f = fs::File::create(&part).with_context(|| format!("can't create {}", part.display()))?;
        let mut zw = ZipWriter::new(io::BufWriter::new(f));
        let opts = zip_opts(pw);
        for (root, rel) in &m.dirs {
            zw.add_directory(format!("files/{root}/{rel}"), opts)?;
        }
        for e in &m.entries {
            let name = match m.roots.get(e.root).map(|r| r.kind) {
                Some(Kind::File) => {
                    let file = paths::expand(&m.roots[e.root].source);
                    format!("files/{}/{}", e.root, file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("save".into()))
                }
                _ => format!("files/{}/{}", e.root, e.path),
            };
            zw.start_file(name, opts.large_file(e.size >= 0xFFFF_FFFF))?;
            io::copy(&mut open_blob(dir, &e.hash)?, &mut zw)?;
        }
        for (n, h) in m.reg_blobs.iter().enumerate() {
            zw.start_file(format!("registry/{n}.reg"), opts)?;
            io::copy(&mut open_blob(dir, h)?, &mut zw)?;
        }
        m.format = 2;
        m.entries.clear();
        m.dirs.clear();
        m.reg_blobs.clear();
        m.new_bytes = 0;
        zw.start_file(MANIFEST, opts)?;
        zw.write_all(serde_json::to_string_pretty(&m)?.as_bytes())?;
        zw.finish()?.flush()?;
        Ok(())
    })();
    match r {
        Ok(()) => {
            fs::rename(&part, out)?;
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

fn clear_dir(dir: &Path) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            fs::remove_dir_all(&p)
        } else {
            fs::remove_file(&p)
        }
        .with_context(|| format!("can't remove {}", p.display()))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- import / export / prune

/// Copies a backup zip (from a USB stick, another PC...) into the vault.
/// Returns (copied file, its manifest).
pub fn import(cfg: &Config, zip: &Path) -> Result<(PathBuf, Manifest)> {
    if is_snapshot(zip) {
        bail!("{} is a snapshot that needs its backups folder; use Export in SaveVault to make a .zip", zip.display());
    }
    let m = read_manifest(zip)?;
    let dir = game_dir(&cfg.backup_root(), &m.game);
    fs::create_dir_all(&dir)?;
    let fname = zip.file_name().context("bad file name")?;
    let mut dest = dir.join(fname);
    let src_len = fs::metadata(zip)?.len();
    let same = |p: &Path| fs::metadata(p).map(|x| x.len() == src_len).unwrap_or(false);
    let already = fs::canonicalize(zip).ok() == fs::canonicalize(&dest).ok() || (dest.exists() && same(&dest));
    if !already {
        let stem = dest.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut i = 2;
        while dest.exists() {
            dest = dir.join(format!("{stem}_{i}.zip"));
            i += 1;
        }
        fs::copy(zip, &dest).with_context(|| format!("can't copy to {}", dest.display()))?;
    }
    Ok((dest, m))
}

pub fn export(root: &Path, game: &str, dest: &Path, all: bool) -> Result<Vec<PathBuf>> {
    let list = list_backups(root, game);
    if list.is_empty() {
        bail!("{game} has no backups yet");
    }
    fs::create_dir_all(dest)?;
    let take = if all { list.len() } else { 1 };
    let mut out = Vec::new();
    for b in list.iter().take(take) {
        if is_snapshot(&b.path) {
            let to = dest.join(b.path.with_extension("zip").file_name().unwrap());
            snapshot_to_zip(&b.path, &to, None)?;
            out.push(to);
        } else {
            let to = dest.join(b.path.file_name().unwrap());
            fs::copy(&b.path, &to).with_context(|| format!("can't copy to {}", to.display()))?;
            out.push(to);
        }
    }
    Ok(out)
}

/// Deletes all but the newest `keep` backups of a game. Returns how many were deleted.
pub fn prune(root: &Path, game: &str, keep: usize) -> Result<usize> {
    let list = list_backups(root, game);
    if list.len() <= keep.max(1) {
        return Ok(0);
    }
    let _lock = lock_game(root, game)?;
    let mut n = 0;
    for b in list.iter().skip(keep.max(1)) {
        fs::remove_file(&b.path).with_context(|| format!("can't delete {}", b.path.display()))?;
        n += 1;
    }
    collect_garbage(&game_dir(root, game))?;
    Ok(n)
}

/// Deletes a game's backups older than `days` days, but never the newest one.
/// Returns how many were deleted.
pub fn prune_older(root: &Path, game: &str, days: u32) -> Result<usize> {
    let cutoff = chrono::Local::now() - chrono::Duration::days(days.into());
    let list = list_backups(root, game);
    let old: Vec<&BackupInfo> = list
        .iter()
        .skip(1)
        .filter(|b| chrono::DateTime::parse_from_rfc3339(&b.manifest.created).is_ok_and(|t| t < cutoff))
        .collect();
    if old.is_empty() {
        return Ok(0);
    }
    let _lock = lock_game(root, game)?;
    for b in &old {
        fs::remove_file(&b.path).with_context(|| format!("can't delete {}", b.path.display()))?;
    }
    collect_garbage(&game_dir(root, game))?;
    Ok(old.len())
}

// ---------------------------------------------------------------- second copy

/// A copy of a backup that works on its own (a normal zip), locked when `pw` is given.
pub fn write_portable(backup: &Path, out: &Path, pw: Option<&str>) -> Result<()> {
    if is_snapshot(backup) {
        return snapshot_to_zip(backup, out, pw);
    }
    let part = out.with_extension("zip.part");
    let r = (|| -> Result<()> {
        let mut ar = ZipArchive::new(fs::File::open(backup)?)?;
        let locked = (0..ar.len()).any(|i| ar.by_index_raw(i).map(|e| e.encrypted()).unwrap_or(false));
        if pw.is_none() && !locked {
            fs::copy(backup, &part).with_context(|| format!("can't copy to {}", part.display()))?;
            return Ok(());
        }
        let f = fs::File::create(&part).with_context(|| format!("can't create {}", part.display()))?;
        let mut zw = ZipWriter::new(io::BufWriter::new(f));
        let opts = zip_opts(pw);
        for i in 0..ar.len() {
            let mut e = open_entry(&mut ar, i)?;
            let name = e.name().to_string();
            if e.is_dir() {
                zw.add_directory(name, opts)?;
            } else {
                zw.start_file(name, opts.large_file(e.size() >= 0xFFFF_FFFF))?;
                io::copy(&mut e, &mut zw)?;
            }
        }
        zw.finish()?.flush()?;
        Ok(())
    })();
    match r {
        Ok(()) => {
            fs::rename(&part, out)?;
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

/// Where the second copy of a backup goes: `<mirror>/<game>/<backup name>.zip`.
pub fn mirror_path(mirror: &Path, game: &str, backup: &Path) -> PathBuf {
    let name = backup.with_extension("zip");
    game_dir(mirror, game).join(name.file_name().unwrap_or_default())
}

/// Puts a second copy of one backup in the mirror folder (skipped if it's already there).
/// Returns true if it copied.
pub fn mirror_one(backup: &Path, mirror: &Path, game: &str) -> Result<bool> {
    let to = mirror_path(mirror, game, backup);
    if to.exists() {
        return Ok(false);
    }
    let pw = password();
    if pw.is_none() && LOCK_WANTED.load(std::sync::atomic::Ordering::Relaxed) {
        bail!("couldn't read the second-copy password (keyring locked?), so no unlocked copy was made");
    }
    fs::create_dir_all(to.parent().unwrap())
        .with_context(|| format!("the second copy folder {} isn't reachable (drive unplugged?)", mirror.display()))?;
    write_portable(backup, &to, pw.as_deref())?;
    Ok(true)
}

/// Keeps the newest `keep` second copies of a game. Returns how many were deleted.
pub fn prune_mirror(mirror: &Path, game: &str, keep: usize) -> Result<usize> {
    let mut list: Vec<PathBuf> = fs::read_dir(game_dir(mirror, game))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")))
        .collect();
    // Names are "<game>_<date>_<time>...", so name order is time order.
    list.sort();
    let mut n = 0;
    while list.len() > keep.max(1) {
        let p = list.remove(0);
        fs::remove_file(&p).with_context(|| format!("can't delete {}", p.display()))?;
        n += 1;
    }
    Ok(n)
}

// ---------------------------------------------------------------- check

#[derive(Default)]
pub struct CheckReport {
    pub files: u64,
    /// One line per broken or missing file.
    pub problems: Vec<String>,
}

/// blake3 of everything `r` gives, and how many bytes.
fn hash_reader(r: &mut dyn Read) -> io::Result<(String, u64)> {
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut n = 0u64;
    loop {
        match r.read(&mut buf) {
            Ok(0) => break,
            Ok(k) => {
                h.update(&buf[..k]);
                n += k as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok((h.finalize().to_hex().to_string(), n))
}

fn entry_label(m: &Manifest, root: usize, path: &str) -> String {
    let base = m.roots.get(root).map(|r| paths::expand(&r.source));
    let base_name = base.as_ref().and_then(|b| b.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if path.is_empty() {
        base_name
    } else if m.roots.len() > 1 {
        format!("{base_name}/{path}")
    } else {
        path.to_string()
    }
}

/// Reads every file of a backup and checks it against what was saved, so a broken backup
/// shows up now instead of on the day it's needed. `seen` remembers stored files already
/// checked (snapshots of one game share them).
pub fn check(path: &Path, seen: &mut std::collections::HashSet<String>) -> Result<CheckReport> {
    let m = read_manifest(path)?;
    let mut r = CheckReport::default();
    if is_snapshot(path) {
        let dir = path.parent().context("bad backup path")?;
        for e in &m.entries {
            r.files += 1;
            if seen.contains(&e.hash) {
                continue;
            }
            let label = entry_label(&m, e.root, &e.path);
            match open_blob(dir, &e.hash).and_then(|mut b| Ok(hash_reader(&mut b)?)) {
                Ok((h, n)) if h == e.hash && n == e.size => {
                    seen.insert(e.hash.clone());
                }
                Ok(_) => r.problems.push(format!("{label}: contents don't match")),
                Err(err) => r.problems.push(format!("{label}: {err:#}")),
            }
        }
        for (n, h) in m.reg_blobs.iter().enumerate() {
            if seen.contains(h) {
                continue;
            }
            match open_blob(dir, h).and_then(|mut b| Ok(hash_reader(&mut b)?)) {
                Ok((got, _)) if &got == h => {
                    seen.insert(h.clone());
                }
                Ok(_) => r.problems.push(format!("registry #{n}: contents don't match")),
                Err(err) => r.problems.push(format!("registry #{n}: {err:#}")),
            }
        }
        return Ok(r);
    }
    let mut ar = ZipArchive::new(fs::File::open(path)?).with_context(|| format!("{} is not a valid zip", path.display()))?;
    for i in 0..ar.len() {
        let name = ar.by_index_raw(i).map(|e| e.name().to_string()).unwrap_or_else(|_| format!("#{i}"));
        let mut e = match open_entry(&mut ar, i) {
            Ok(e) => e,
            Err(err) => {
                r.problems.push(format!("{name}: {err:#}"));
                continue;
            }
        };
        if e.is_dir() {
            continue;
        }
        let want = e.size();
        // The zip reader checks each file's CRC when it reaches the end.
        match io::copy(&mut e, &mut io::sink()) {
            Ok(n) if n == want => {}
            Ok(_) => r.problems.push(format!("{name}: wrong size")),
            Err(err) => r.problems.push(format!("{name}: {err}")),
        }
        if name.starts_with("files/") {
            r.files += 1;
        }
    }
    if r.problems.is_empty() && r.files != m.files {
        r.problems.push(format!("expected {} files, found {}", m.files, r.files));
    }
    Ok(r)
}

// ---------------------------------------------------------------- compare

/// One save file: where it is (`key` matches the same file in another backup), and its contents.
pub struct FileSig {
    pub key: String,
    pub label: String,
    pub size: u64,
    pub hash: String,
}

fn sig_key(source: &str, path: &str) -> String {
    format!("{}|{}", source.to_lowercase(), path.to_lowercase())
}

/// Every save file in a backup.
pub fn backup_files(path: &Path) -> Result<Vec<FileSig>> {
    let m = read_manifest(path)?;
    let source = |root: usize| m.roots.get(root).map(|r| r.source.clone()).unwrap_or_default();
    if is_snapshot(path) {
        return Ok(m
            .entries
            .iter()
            .map(|e| FileSig {
                key: sig_key(&source(e.root), &e.path),
                label: entry_label(&m, e.root, &e.path),
                size: e.size,
                hash: e.hash.clone(),
            })
            .collect());
    }
    let mut ar = ZipArchive::new(fs::File::open(path)?)?;
    let mut v = Vec::new();
    for i in 0..ar.len() {
        let mut e = open_entry(&mut ar, i)?;
        if e.is_dir() {
            continue;
        }
        let Some(name) = e.enclosed_name() else { continue };
        let parts: Vec<String> = name.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        if parts.first().map(String::as_str) != Some("files") {
            continue;
        }
        let (root, rest) = if m.format < 2 {
            (0, &parts[1..])
        } else {
            match parts.get(1).and_then(|s| s.parse::<usize>().ok()) {
                Some(n) => (n, &parts[2..]),
                None => continue,
            }
        };
        let rel = match m.roots.get(root).map(|r| r.kind) {
            Some(Kind::File) => String::new(),
            _ => rest.join("/"),
        };
        let (hash, size) = hash_reader(&mut e)?;
        v.push(FileSig { key: sig_key(&source(root), &rel), label: entry_label(&m, root, &rel), size, hash });
    }
    Ok(v)
}

/// Every save file where the game keeps them now.
pub fn current_files(src: &Sources) -> Result<Vec<FileSig>> {
    let roots: Vec<RootEntry> =
        src.items.iter().map(|s| RootEntry { source: paths::tokenize(&s.path), kind: Kind::Dir, base: None }).collect();
    let m = Manifest {
        tool: String::new(),
        format: 3,
        game: String::new(),
        created: String::new(),
        files: 0,
        bytes: 0,
        note: None,
        roots,
        registry: vec![],
        clean: false,
        fingerprint: None,
        entries: vec![],
        dirs: vec![],
        reg_blobs: vec![],
        new_bytes: 0,
        source: None,
        kind: None,
    };
    let mut v = Vec::new();
    for (i, s) in src.items.iter().enumerate() {
        let source = &m.roots[i].source;
        let read = |p: &Path| -> Result<(String, u64)> {
            let mut f = fs::File::open(p).with_context(|| format!("can't read {} (is the game holding it open?)", p.display()))?;
            Ok(hash_reader(&mut f)?)
        };
        if s.path.is_file() {
            let (hash, size) = read(&s.path)?;
            v.push(FileSig { key: sig_key(source, ""), label: entry_label(&m, i, ""), size, hash });
            continue;
        }
        for e in WalkDir::new(&s.path).min_depth(1).sort_by_file_name().into_iter().flatten() {
            if !e.file_type().is_file() {
                continue;
            }
            let rel = zip_name(e.path().strip_prefix(&s.path)?);
            let (hash, size) = read(e.path())?;
            v.push(FileSig { key: sig_key(source, &rel), label: entry_label(&m, i, &rel), size, hash });
        }
    }
    Ok(v)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Added,
    Changed,
    Removed,
}

pub struct Diff {
    /// (what happened, file, size before, size after), sorted by file.
    pub changes: Vec<(Change, String, u64, u64)>,
    pub same: usize,
}

/// What changed from `old` to `new`.
pub fn diff(old: &[FileSig], new: &[FileSig]) -> Diff {
    use std::collections::HashMap;
    let before: HashMap<&str, &FileSig> = old.iter().map(|f| (f.key.as_str(), f)).collect();
    let after: HashMap<&str, &FileSig> = new.iter().map(|f| (f.key.as_str(), f)).collect();
    let mut changes = Vec::new();
    let mut same = 0;
    for f in new {
        match before.get(f.key.as_str()) {
            None => changes.push((Change::Added, f.label.clone(), 0, f.size)),
            Some(o) if o.hash != f.hash => changes.push((Change::Changed, f.label.clone(), o.size, f.size)),
            Some(_) => same += 1,
        }
    }
    for f in old {
        if !after.contains_key(f.key.as_str()) {
            changes.push((Change::Removed, f.label.clone(), f.size, 0));
        }
    }
    changes.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    Diff { changes, same }
}

// ---------------------------------------------------------------- formatting

pub fn fmt_size(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{:.2} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.1} MB", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} KB", b / 1e3)
    } else {
        format!("{b} B")
    }
}

pub fn fmt_created(rfc: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(rfc)
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|_| rfc.to_string())
}
