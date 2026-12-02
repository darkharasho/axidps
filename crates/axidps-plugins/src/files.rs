//! Per-plugin file storage: a sandboxed folder tree with a size quota, atomic writes and
//! read-only access into `.zip`-style archives (a file in the tree used as a folder).
//! Every path a plugin gives goes through [`safe_rel`]; nothing here trusts it further.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// The most a store holds, `.part` files included.
pub const FILES_QUOTA: u64 = 1 << 30;
/// The most one [`Store::write`] takes.
pub const MAX_WRITE: usize = 8 << 20;
/// The most one archive entry reads back (a corrupt or hostile archive can claim more).
const MAX_ENTRY: u64 = 256 << 20;
/// Most entries an archive may hold.
const MAX_ENTRIES: usize = 200_000;
/// Archives kept open (with their entry index) between reads.
const CACHE_SLOTS: usize = 4;
/// The suffix of an unfinished download or write; hidden and swept on open.
const PART: &str = ".part";

const MAX_SEGMENTS: usize = 8;
const MAX_SEGMENT: usize = 100;
const MAX_PATH: usize = 240;
/// A request path that reaches into an archive: at most this long, with at most
/// `MAX_ENTRY_SEGMENTS` entry segments of `MAX_ENTRY_SEGMENT` bytes (the disk part keeps the
/// strict limits above).
const MAX_ARCHIVE_PATH: usize = 1024;
const MAX_ENTRY_SEGMENTS: usize = 16;
const MAX_ENTRY_SEGMENT: usize = 255;

/// One entry of a listing.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub dir: bool,
    /// Milliseconds since the epoch; 0 inside archives.
    pub modified: u64,
}

fn bad_path() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "bad path")
}

fn not_found() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

fn reserved(seg: &str) -> bool {
    let stem = seg
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p)
                .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        })
}

/// Whether `name` is an unfinished-file name (case-insensitive `.part`).
fn is_part(name: &str) -> bool {
    name.len() >= PART.len()
        && name.as_bytes()[name.len() - PART.len()..].eq_ignore_ascii_case(PART.as_bytes())
}

/// Whether `name` is a file used as a read-only folder of entries.
fn is_archive_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".taco") || l.ends_with(".zip")
}

/// The strict rule for one on-disk segment.
fn disk_seg_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SEGMENT
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" ._-()+".contains(&b))
        && !matches!(s, "." | "..")
        && !s.ends_with(['.', ' '])
        && !reserved(s)
        && !is_part(s)
}

/// The looser rule for a segment naming an entry inside an archive: real packs hold names
/// with quotes, ampersands and non-ASCII letters.
fn entry_seg_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ENTRY_SEGMENT
        && !matches!(s, "." | "..")
        && !s.chars().any(|c| c.is_control() || c == '\\' || c == '/')
}

fn segments(path: &str) -> Option<Vec<&str>> {
    if path.is_empty() || path.len() > MAX_PATH {
        return None;
    }
    let segs: Vec<&str> = path.split('/').collect();
    (segs.len() <= MAX_SEGMENTS && segs.iter().all(|s| disk_seg_ok(s))).then_some(segs)
}

/// The path as a relative [`PathBuf`], or `None` unless it is 1 to 8 `/`-separated segments of
/// `A-Za-z0-9 ._-()+` (each up to 100 chars, not `.`/`..`, not ending in `.` or a space, not a
/// Windows device name) and at most 240 chars in all.
pub fn safe_rel(path: &str) -> Option<PathBuf> {
    segments(path).map(|s| s.iter().collect())
}

/// A path split for use: where it goes in the tree.
enum Target {
    /// A path in the folder tree (it may not exist yet).
    Fs(PathBuf),
    /// A path inside the archive file `file`; `inner` is `/`-separated and may be empty.
    Archive { file: PathBuf, inner: String },
}

struct Entry {
    segs: Vec<String>,
    lower: Vec<String>,
    dir: bool,
    size: u64,
}

/// An opened archive and the index of its entries.
struct Archive {
    path: PathBuf,
    key: (SystemTime, u64),
    zip: zip::ZipArchive<File>,
    entries: Vec<Entry>,
    /// Lowercase `/`-joined file name -> entry number.
    files: HashMap<String, usize>,
    /// Lowercase `/`-joined folder names, explicit or implied.
    dirs: HashSet<String>,
}

impl Archive {
    fn open(path: &Path, key: (SystemTime, u64)) -> io::Result<Archive> {
        Self::open_capped(path, key, MAX_ENTRIES)
    }

    fn open_capped(path: &Path, key: (SystemTime, u64), cap: usize) -> io::Result<Archive> {
        let mut zip = zip::ZipArchive::new(File::open(path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        if zip.len() > cap {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "too many entries"));
        }
        let mut entries = Vec::new();
        let mut files = HashMap::new();
        let mut dirs = HashSet::new();
        for i in 0..zip.len() {
            let Ok(f) = zip.by_index_raw(i) else { continue };
            let norm = f.name().replace('\\', "/");
            let segs: Vec<String> = norm
                .split('/')
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if segs.is_empty() {
                continue;
            }
            let lower: Vec<String> = segs.iter().map(|s| s.to_lowercase()).collect();
            let is_dir = f.is_dir() || norm.ends_with('/');
            let upto = if is_dir { lower.len() } else { lower.len() - 1 };
            for n in 1..=upto {
                dirs.insert(lower[..n].join("/"));
            }
            if !is_dir {
                files.entry(lower.join("/")).or_insert(entries.len());
            }
            entries.push(Entry {
                segs,
                lower,
                dir: is_dir,
                size: f.size(),
            });
        }
        Ok(Archive {
            path: path.to_path_buf(),
            key,
            zip,
            entries,
            files,
            dirs,
        })
    }

    fn read(&mut self, inner: &str) -> io::Result<Vec<u8>> {
        let &n = self
            .files
            .get(&inner.to_lowercase())
            .ok_or_else(not_found)?;
        if self.entries[n].size > MAX_ENTRY {
            return Err(io::Error::other("entry too large"));
        }
        let mut f = self
            .zip
            .by_index(n)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        let mut out = Vec::with_capacity(f.size() as usize);
        f.by_ref().take(MAX_ENTRY).read_to_end(&mut out)?;
        Ok(out)
    }

    fn stat(&self, inner: &str) -> io::Result<FileInfo> {
        let l = inner.to_lowercase();
        let name = inner.rsplit('/').next().unwrap_or("").to_string();
        if inner.is_empty() || self.dirs.contains(&l) {
            return Ok(FileInfo {
                name,
                size: 0,
                dir: true,
                modified: 0,
            });
        }
        let &n = self.files.get(&l).ok_or_else(not_found)?;
        Ok(FileInfo {
            name,
            size: self.entries[n].size,
            dir: false,
            modified: 0,
        })
    }

    fn list(&self, inner: &str) -> io::Result<Vec<FileInfo>> {
        let want: Vec<String> = if inner.is_empty() {
            Vec::new()
        } else {
            inner.split('/').map(str::to_lowercase).collect()
        };
        if !want.is_empty() && !self.dirs.contains(&want.join("/")) {
            return Err(if self.files.contains_key(&want.join("/")) {
                io::Error::other("not a folder")
            } else {
                not_found()
            });
        }
        let mut out: BTreeMap<String, FileInfo> = BTreeMap::new();
        for e in &self.entries {
            if e.lower.len() <= want.len() || e.lower[..want.len()] != want[..] {
                continue;
            }
            let dir = e.dir || e.lower.len() > want.len() + 1;
            let name = e.segs[want.len()].clone();
            let size = if dir { 0 } else { e.size };
            let info = FileInfo {
                name,
                size,
                dir,
                modified: 0,
            };
            let slot = out
                .entry(e.lower[want.len()].clone())
                .or_insert_with(|| info.clone());
            if dir && !slot.dir {
                *slot = info;
            }
        }
        Ok(out.into_values().collect())
    }
}

/// A plugin's file store. Cheap to share as `Arc<Store>`.
pub struct Store {
    root: PathBuf,
    quota: u64,
    cache: Mutex<Vec<Archive>>,
}

fn millis(t: io::Result<SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

fn sweep_parts(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            sweep_parts(&e.path());
        } else if is_part(&e.file_name().to_string_lossy()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Bytes under `dir`. Entries that vanish mid-walk (a rename or remove racing this) count 0.
fn dir_size(dir: &Path) -> io::Result<u64> {
    let rd = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        r => r?,
    };
    let mut total = 0;
    for e in rd {
        let e = match e {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            e => e?,
        };
        let t = match e.file_type() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            t => t?,
        };
        if t.is_dir() {
            total += dir_size(&e.path())?;
        } else if t.is_file() {
            match e.metadata() {
                Ok(m) => total += m.len(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(total)
}

impl Store {
    /// Opens (creating) the store at `root` with the standard quota, removing leftover
    /// `.part` files.
    pub fn open(root: PathBuf) -> io::Result<Store> {
        Store::with_quota(root, FILES_QUOTA)
    }

    /// [`Store::open`] with another quota (tests).
    pub fn with_quota(root: PathBuf, quota: u64) -> io::Result<Store> {
        fs::create_dir_all(&root)?;
        sweep_parts(&root);
        Ok(Store {
            root,
            quota,
            cache: Mutex::new(Vec::new()),
        })
    }

    /// The most bytes this store holds.
    pub fn quota(&self) -> u64 {
        self.quota
    }

    /// Bytes under the root, `.part` files included.
    pub fn usage(&self) -> io::Result<u64> {
        dir_size(&self.root)
    }

    /// Splits `path` (`""` is the root when `allow_root`) into where it points.
    fn resolve(&self, path: &str, allow_root: bool) -> io::Result<Target> {
        if path.is_empty() && allow_root {
            return Ok(Target::Fs(self.root.clone()));
        }
        if path.is_empty() || path.len() > MAX_ARCHIVE_PATH {
            return Err(bad_path());
        }
        let segs: Vec<&str> = path.split('/').collect();
        let mut cur = self.root.clone();
        for (i, seg) in segs.iter().enumerate() {
            if !disk_seg_ok(seg) {
                return Err(bad_path());
            }
            cur.push(seg);
            match fs::symlink_metadata(&cur) {
                Ok(m) if m.is_file() && i + 1 < segs.len() => {
                    if !is_archive_name(seg) {
                        return Err(not_found());
                    }
                    let inner = &segs[i + 1..];
                    if inner.len() > MAX_ENTRY_SEGMENTS || !inner.iter().all(|s| entry_seg_ok(s)) {
                        return Err(bad_path());
                    }
                    return Ok(Target::Archive {
                        file: cur,
                        inner: inner.join("/"),
                    });
                }
                Ok(m) if m.file_type().is_symlink() => return Err(bad_path()),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        if segs.len() > MAX_SEGMENTS || path.len() > MAX_PATH {
            return Err(bad_path());
        }
        Ok(Target::Fs(cur))
    }

    fn fs_path(&self, path: &str) -> io::Result<PathBuf> {
        match self.resolve(path, false)? {
            Target::Fs(p) => Ok(p),
            Target::Archive { .. } => Err(bad_path()),
        }
    }

    /// Runs `f` on the opened archive `file`, opening (and caching) it when needed.
    fn with_archive<T>(
        &self,
        file: &Path,
        f: impl FnOnce(&mut Archive) -> io::Result<T>,
    ) -> io::Result<T> {
        let m = fs::metadata(file)?;
        let key = (m.modified()?, m.len());
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let at = match cache.iter().position(|a| a.path == file && a.key == key) {
            Some(i) => i,
            None => {
                cache.retain(|a| a.path != file);
                let a = Archive::open(file, key)?;
                if cache.len() >= CACHE_SLOTS {
                    cache.remove(0);
                }
                cache.push(a);
                cache.len() - 1
            }
        };
        // Most recently used goes last.
        let a = cache.remove(at);
        cache.push(a);
        f(cache.last_mut().expect("just pushed"))
    }

    #[cfg(test)]
    fn cached_archives(&self) -> usize {
        self.cache.lock().unwrap().len()
    }

    /// The entries of the folder `dir` (`""` is the root), or of a folder inside an archive.
    /// `.part` files are hidden.
    pub fn list(&self, dir: &str) -> io::Result<Vec<FileInfo>> {
        // One trailing `/` is fine: "packs/" is "packs".
        let dir = dir.strip_suffix('/').filter(|d| !d.is_empty()).unwrap_or(dir);
        match self.resolve(dir, true)? {
            Target::Archive { file, inner } => self.with_archive(&file, |a| a.list(&inner)),
            // An archive file named as a folder lists its top level.
            Target::Fs(p) if fs::metadata(&p).is_ok_and(|m| m.is_file()) => {
                if p.file_name()
                    .is_some_and(|n| is_archive_name(&n.to_string_lossy()))
                {
                    self.with_archive(&p, |a| a.list(""))
                } else {
                    Err(io::Error::other("not a folder"))
                }
            }
            Target::Fs(p) => {
                let mut out = Vec::new();
                for e in fs::read_dir(&p)? {
                    let e = e?;
                    let name = e.file_name().to_string_lossy().into_owned();
                    let t = e.file_type()?;
                    if is_part(&name) || !(t.is_dir() || t.is_file()) {
                        continue;
                    }
                    let m = e.metadata()?;
                    out.push(FileInfo {
                        name,
                        size: if t.is_dir() { 0 } else { m.len() },
                        dir: t.is_dir(),
                        modified: millis(m.modified()),
                    });
                }
                out.sort_by(|a, b| a.name.cmp(&b.name));
                Ok(out)
            }
        }
    }

    /// What `path` is.
    pub fn stat(&self, path: &str) -> io::Result<FileInfo> {
        match self.resolve(path, false)? {
            Target::Archive { file, inner } => self.with_archive(&file, |a| a.stat(&inner)),
            Target::Fs(p) => {
                let m = fs::metadata(&p)?;
                Ok(FileInfo {
                    name: path.rsplit('/').next().unwrap_or("").to_string(),
                    size: if m.is_dir() { 0 } else { m.len() },
                    dir: m.is_dir(),
                    modified: millis(m.modified()),
                })
            }
        }
    }

    /// The bytes of a file, or of an entry inside an archive.
    pub fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        match self.resolve(path, false)? {
            Target::Archive { file, inner } => self.with_archive(&file, |a| a.read(&inner)),
            Target::Fs(p) => {
                if fs::metadata(&p)?.is_dir() {
                    return Err(io::Error::other("is a folder"));
                }
                fs::read(p)
            }
        }
    }

    /// Writes `data` to `path` (parent folders are created) through a temp file and a rename.
    pub fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let dest = self.fs_path(path)?;
        if data.len() > MAX_WRITE {
            return Err(io::Error::other("too large"));
        }
        let old = fs::metadata(&dest).map_or(0, |m| if m.is_file() { m.len() } else { 0 });
        let after = self.usage()?.saturating_sub(old) + data.len() as u64;
        if after > self.quota {
            return Err(io::Error::other("over quota"));
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        // Not `part_path`'s name: a download to the same path must not be truncated.
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let mut tmp = dest.clone().into_os_string();
        tmp.push(format!(
            ".{}-{}{PART}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp = PathBuf::from(tmp);
        let r = fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, &dest));
        if r.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        r
    }

    /// Removes a file, or a folder with everything in it. Not inside an archive.
    pub fn remove(&self, path: &str) -> io::Result<()> {
        let p = self.fs_path(path)?;
        if fs::symlink_metadata(&p)?.is_dir() {
            fs::remove_dir_all(p)
        } else {
            fs::remove_file(p)
        }
    }

    /// `(final, final + ".part")` for `path`, with its parent folders created: where the
    /// downloader and importer stream a file before renaming it into place.
    pub fn part_path(&self, path: &str) -> io::Result<(PathBuf, PathBuf)> {
        let dest = self.fs_path(path)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut part = dest.clone().into_os_string();
        part.push(PART);
        Ok((dest, PathBuf::from(part)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn store(quota: u64) -> (tempfile::TempDir, Store) {
        let t = tempfile::tempdir().unwrap();
        let s = Store::with_quota(t.path().join("files"), quota).unwrap();
        (t, s)
    }

    fn kind<T: std::fmt::Debug>(r: std::io::Result<T>) -> std::io::ErrorKind {
        r.unwrap_err().kind()
    }

    #[test]
    fn rejects_unsafe_paths() {
        let long = "a".repeat(241);
        for bad in [
            "",
            "/a",
            "../a",
            "a/../b",
            "a//b",
            "C:a",
            "a\\b",
            "a\0b",
            "CON",
            "nul.txt",
            "a.",
            "a /b",
            "./a",
            "a/./b",
            "1/2/3/4/5/6/7/8/9",
        ] {
            assert_eq!(safe_rel(bad), None, "{bad:?}");
        }
        assert_eq!(safe_rel(&long), None);
        assert_eq!(safe_rel(&"a".repeat(101)), None);
        for good in [
            "packs/tekkit.taco",
            "state/behaviors.json",
            "a (1).png",
            "x+y_z-1.txt",
        ] {
            assert!(safe_rel(good).is_some(), "{good:?}");
        }
        assert_eq!(
            safe_rel("packs/tekkit.taco"),
            Some(PathBuf::from("packs").join("tekkit.taco"))
        );
    }

    #[test]
    fn write_read_list_remove_roundtrip() {
        let (_t, s) = store(FILES_QUOTA);
        s.write("state/x.json", b"{\"a\":1}").unwrap();
        assert_eq!(s.read("state/x.json").unwrap(), b"{\"a\":1}");
        let l = s.list("state").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(
            (l[0].name.as_str(), l[0].size, l[0].dir),
            ("x.json", 7, false)
        );
        assert!(l[0].modified > 0);
        let root = s.list("").unwrap();
        assert_eq!((root[0].name.as_str(), root[0].dir), ("state", true));
        assert_eq!(s.stat("state/x.json").unwrap().size, 7);
        s.remove("state").unwrap();
        assert!(s.list("").unwrap().is_empty());
        assert_eq!(kind(s.read("state/x.json")), std::io::ErrorKind::NotFound);
        assert_eq!(kind(s.remove("state")), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn bad_paths_are_invalid_input() {
        let (_t, s) = store(FILES_QUOTA);
        assert_eq!(kind(s.read("../x")), std::io::ErrorKind::InvalidInput);
        assert_eq!(
            kind(s.write("a/../x", b"")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(kind(s.remove("")), std::io::ErrorKind::InvalidInput);
        assert_eq!(
            kind(s.write("a.part", b"")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(s.read("../x").unwrap_err().to_string(), "bad path");
    }

    #[test]
    fn write_refuses_over_max_write() {
        let (_t, s) = store(FILES_QUOTA);
        assert!(s.write("a", &vec![0; MAX_WRITE]).is_ok());
        assert!(s.write("b", &vec![0; MAX_WRITE + 1]).is_err());
    }

    #[test]
    fn write_refuses_over_quota() {
        let (_t, s) = store(10);
        s.write("a", b"123456").unwrap();
        let e = s.write("b", b"12345").unwrap_err();
        assert_eq!(e.to_string(), "over quota");
        // Replacing a file counts only the growth.
        s.write("a", b"1234567890").unwrap();
        assert_eq!(s.usage().unwrap(), 10);
        assert!(s.write("a", b"12345678901").is_err());
        assert_eq!(s.read("a").unwrap(), b"1234567890");
    }

    #[test]
    fn list_hides_part_files() {
        let (_t, s) = store(FILES_QUOTA);
        let (fin, part) = s.part_path("packs/p.taco").unwrap();
        std::fs::write(&part, b"abc").unwrap();
        assert!(s.list("packs").unwrap().is_empty());
        assert_eq!(s.usage().unwrap(), 3);
        std::fs::rename(&part, &fin).unwrap();
        assert_eq!(s.list("packs").unwrap()[0].name, "p.taco");
        assert_eq!(kind(s.part_path("../x")), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn open_cleans_stale_parts() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("files");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/x.part"), b"1").unwrap();
        std::fs::write(root.join("y.part"), b"1").unwrap();
        std::fs::write(root.join("a/keep.txt"), b"1").unwrap();
        let s = Store::open(root.clone()).unwrap();
        assert!(!root.join("a/b/x.part").exists());
        assert!(!root.join("y.part").exists());
        assert!(root.join("a/keep.txt").exists());
        assert_eq!(s.usage().unwrap(), 1);
        assert_eq!(s.quota(), FILES_QUOTA);
    }

    fn make_zip(path: &std::path::Path) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("Data\\Icons\\Foo.PNG", o).unwrap();
        z.write_all(b"png-bytes").unwrap();
        z.start_file("pack.xml", o).unwrap();
        z.write_all(b"<xml/>").unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn zip_entry_lookup_ignores_case_and_backslashes() {
        let (t, s) = store(FILES_QUOTA);
        let (fin, _) = s.part_path("packs/p.taco").unwrap();
        make_zip(&fin);
        assert_eq!(
            s.read("packs/p.taco/data/icons/foo.png").unwrap(),
            b"png-bytes"
        );
        assert_eq!(s.read("packs/p.taco/pack.xml").unwrap(), b"<xml/>");
        let l = s.list("packs/p.taco").unwrap();
        let got: Vec<_> = l
            .iter()
            .map(|f| (f.name.as_str(), f.dir, f.modified))
            .collect();
        assert_eq!(got, [("Data", true, 0), ("pack.xml", false, 0)]);
        let l = s.list("packs/p.taco/data").unwrap();
        assert_eq!((l[0].name.as_str(), l[0].dir), ("Icons", true));
        let st = s.stat("packs/p.taco/Data/Icons/Foo.PNG").unwrap();
        assert_eq!((st.size, st.dir, st.modified), (9, false, 0));
        assert!(s.stat("packs/p.taco/data").unwrap().dir);
        assert_eq!(
            kind(s.read("packs/p.taco/nope")),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            kind(s.list("packs/p.taco/nope")),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            kind(s.remove("packs/p.taco/pack.xml")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(s.write("packs/p.taco/x", b"1")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(s.part_path("packs/p.taco/x")),
            std::io::ErrorKind::InvalidInput
        );
        // The archive itself lists as a plain file, and removes whole.
        assert!(!s.stat("packs/p.taco").unwrap().dir);
        s.remove("packs/p.taco").unwrap();
        assert_eq!(
            kind(s.read("packs/p.taco/pack.xml")),
            std::io::ErrorKind::NotFound
        );
        drop(t);
    }

    #[test]
    fn archive_cache_keeps_four_and_notices_replacement() {
        let (_t, s) = store(FILES_QUOTA);
        for i in 0..6 {
            let (fin, _) = s.part_path(&format!("p{i}.taco")).unwrap();
            make_zip(&fin);
            assert_eq!(s.read(&format!("p{i}.taco/pack.xml")).unwrap(), b"<xml/>");
        }
        assert_eq!(s.cached_archives(), 4);
        // Replace one with different content: the key changes, so the new bytes are read.
        let (fin, _) = s.part_path("p5.taco").unwrap();
        let f = std::fs::File::create(&fin).unwrap();
        let mut z = zip::ZipWriter::new(f);
        z.start_file("pack.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b"<new-and-longer/>").unwrap();
        z.finish().unwrap();
        assert_eq!(s.read("p5.taco/pack.xml").unwrap(), b"<new-and-longer/>");
    }

    #[test]
    fn non_archive_file_is_not_a_folder() {
        let (_t, s) = store(FILES_QUOTA);
        s.write("state/x.json", b"{}").unwrap();
        assert_eq!(kind(s.read("state/x.json/y")), std::io::ErrorKind::NotFound);
        assert_eq!(kind(s.stat("state/x.json/y")), std::io::ErrorKind::NotFound);
        assert!(s.list("state/x.json").is_err());
        assert_eq!(s.cached_archives(), 0);
        // The extension check ignores case.
        let (fin, _) = s.part_path("a.ZIP").unwrap();
        make_zip(&fin);
        assert_eq!(s.read("a.ZIP/pack.xml").unwrap(), b"<xml/>");
    }

    #[test]
    fn usage_ignores_vanished_files_and_folders() {
        let (_t, s) = store(FILES_QUOTA);
        s.write("a/b", b"123").unwrap();
        assert_eq!(dir_size(&s.root.join("a/b")).unwrap_or(0), 0);
        assert_eq!(dir_size(&s.root.join("gone")).unwrap(), 0);
        assert_eq!(s.usage().unwrap(), 3);
    }

    #[test]
    fn part_names_are_refused_in_any_segment_any_case() {
        let (_t, s) = store(FILES_QUOTA);
        assert_eq!(
            kind(s.write("x.part/y", b"1")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(kind(s.read("foo.PART")), std::io::ErrorKind::InvalidInput);
        assert!(safe_rel("a.Part/b").is_none());
        std::fs::write(s.root.join("zz.PART"), b"1").unwrap();
        assert!(s.list("").unwrap().is_empty());
        let t = Store::open(s.root.clone()).unwrap();
        assert_eq!(t.usage().unwrap(), 0);
    }

    #[test]
    fn write_temp_does_not_touch_the_download_part() {
        let (_t, s) = store(FILES_QUOTA);
        let (_fin, part) = s.part_path("p.taco").unwrap();
        std::fs::write(&part, b"download").unwrap();
        s.write("p.taco", b"new").unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), b"download");
        assert_eq!(s.read("p.taco").unwrap(), b"new");
    }

    #[test]
    fn archive_entries_may_have_loose_names() {
        let (_t, s) = store(FILES_QUOTA);
        let (fin, _) = s.part_path("p.taco").unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(&fin).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("Data/H\u{e9}ros' & co.png", o).unwrap();
        z.write_all(b"x").unwrap();
        z.finish().unwrap();
        assert_eq!(s.read("p.taco/data/h\u{e9}ros' & co.png").unwrap(), b"x");
        assert_eq!(
            s.list("p.taco/Data").unwrap()[0].name,
            "H\u{e9}ros' & co.png"
        );
        assert_eq!(
            kind(s.read("p.taco/data/a\\b")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(s.read("p.taco/../x")),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            kind(s.read("p.taco/a\0b")),
            std::io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn list_accepts_one_trailing_slash() {
        let (_t, s) = store(FILES_QUOTA);
        s.write("packs/a.txt", b"x").unwrap();
        let (fin, _) = s.part_path("packs/p.taco").unwrap();
        make_zip(&fin);
        assert_eq!(s.list("packs/").unwrap(), s.list("packs").unwrap());
        assert_eq!(s.list("packs/p.taco/").unwrap(), s.list("packs/p.taco").unwrap());
        assert_eq!(s.list("packs/p.taco/Data/").unwrap(), s.list("packs/p.taco/Data").unwrap());
        for bad in ["/", "packs//", "//"] {
            assert_eq!(s.list(bad).unwrap_err().to_string(), "bad path", "{bad}");
        }
        // Only list takes it.
        assert_eq!(s.stat("packs/").unwrap_err().to_string(), "bad path");
    }

    #[test]
    fn archive_with_too_many_entries_is_refused() {
        let (t, _s) = store(FILES_QUOTA);
        let p = t.path().join("many.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for i in 0..5 {
            z.start_file(format!("f{i}"), o).unwrap();
        }
        z.finish().unwrap();
        let key = (SystemTime::UNIX_EPOCH, 0);
        assert!(Archive::open_capped(&p, key, 5).is_ok());
        let e = Archive::open_capped(&p, key, 4).err().unwrap();
        assert_eq!((e.kind(), e.to_string().as_str()), (io::ErrorKind::InvalidData, "too many entries"));
    }

    #[test]
    fn store_is_send_and_sync() {
        fn is<T: Send + Sync>() {}
        is::<Store>();
    }
}
