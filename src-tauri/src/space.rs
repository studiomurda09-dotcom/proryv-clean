//! Вкладка «Место»: что сколько занимает. Только просмотр — здесь ничего не удаляется.
//! По ссылкам не ходим, жёсткие ссылки считаем один раз, размер — реально занятый на диске.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs,
    io::Read,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_NO_MORE_FILES},
    Storage::FileSystem::*,
};

const DIR: u8 = 1;
/// Не смогли прочитать папку (нет прав).
const DENIED: u8 = 2;
/// Вторая и следующие жёсткие ссылки на уже посчитанный файл.
const LINK: u8 = 4;
/// Файл лежит в облаке: читать его нельзя — начнётся скачивание.
const CLOUD: u8 = 8;

struct Node {
    name: Box<str>,
    /// Занято на диске и логический размер.
    alloc: u64,
    size: u64,
    parent: u32,
    first: u32,
    count: u32,
    files: u32,
    mtime: u32,
    flags: u8,
}

pub struct Tree {
    nodes: Vec<Node>,
}

#[derive(Serialize)]
pub struct Drive {
    pub root: String,
    label: String,
    total: u64,
    free: u64,
}

#[derive(Serialize, Clone, Default)]
pub struct Progress {
    files: u64,
    bytes: u64,
    total: u64,
    current: String,
}

#[derive(Serialize)]
pub struct KindSum {
    kind: &'static str,
    bytes: u64,
    files: u64,
}

#[derive(Serialize)]
pub struct Summary {
    root: String,
    bytes: u64,
    files: u32,
    denied: u32,
    kinds: Vec<KindSum>,
}

#[derive(Serialize)]
pub struct Item {
    id: u32,
    name: String,
    dir: bool,
    denied: bool,
    bytes: u64,
    files: u32,
    mtime: u32,
    kind: &'static str,
}

#[derive(Serialize)]
pub struct DirView {
    id: u32,
    path: String,
    bytes: u64,
    /// От корня до этой папки.
    crumbs: Vec<(u32, String)>,
    items: Vec<Item>,
    /// Сколько мелких записей не поместилось и сколько они весят.
    rest: usize,
    rest_bytes: u64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    query: String,
    min_bytes: u64,
    older_days: u32,
    kind: String,
}

#[derive(Serialize)]
pub struct FileRow {
    item: Item,
    path: String,
}

#[derive(Serialize)]
pub struct FileList {
    total: usize,
    bytes: u64,
    rows: Vec<FileRow>,
}

#[derive(Serialize)]
pub struct Tile {
    id: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    name: String,
    bytes: u64,
    dir: bool,
    kind: &'static str,
}

#[derive(Serialize)]
pub struct DupGroup {
    bytes: u64,
    files: Vec<FileRow>,
}

#[derive(Serialize)]
pub struct Dups {
    wasted: u64,
    groups: usize,
    skipped: usize,
    list: Vec<DupGroup>,
}

const MAX_CHILDREN: usize = 300;
const MAX_FILES: usize = 200;
const MAX_GROUPS: usize = 200;

/* ---------------------------------------------------------------- типы файлов */

const KINDS: &[(&str, &[&str])] = &[
    ("video", &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "flv", "ts", "m2ts", "mpg"]),
    ("audio", &["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "wem", "bnk"]),
    ("image", &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "raw", "cr2", "dng", "exr", "hdr", "tga", "dds"]),
    ("project", &[
        "blend", "blend1", "fbx", "obj", "glb", "gltf", "abc", "usd", "usdz", "stl", "max", "ma", "mb", "c4d", "ztl", "zpr", "spp",
        "rbxl", "rbxlx", "rbxm", "rbxmx", "aep", "prproj", "drp", "veg", "flp", "als", "psd", "psb", "kra", "clip", "sai", "xcf", "ai",
    ]),
    ("game", &["pak", "vpk", "ucas", "utoc", "uasset", "bundle", "assets", "ress", "wad", "rpf", "bsa", "ba2", "bdt", "forge", "pck", "cpk", "arc"]),
    ("archive", &["zip", "rar", "7z", "gz", "tar", "xz", "bz2", "zst", "cab"]),
    ("disk", &["iso", "img", "vhd", "vhdx", "vmdk", "vdi", "qcow2", "wim", "esd"]),
    ("doc", &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "txt", "rtf", "epub", "djvu"]),
    ("app", &["exe", "dll", "msi", "msix", "appx", "sys", "node", "pyd", "lib", "rlib", "pdb"]),
];
const OTHER: &str = "other";

fn kind_of(name: &str) -> &'static str {
    let Some((_, ext)) = name.rsplit_once('.') else { return OTHER };
    KINDS.iter().find(|(_, e)| e.iter().any(|x| x.eq_ignore_ascii_case(ext))).map_or(OTHER, |k| k.0)
}

/* ---------------------------------------------------------------- чтение папки */

struct Raw {
    name: Box<str>,
    alloc: u64,
    size: u64,
    mtime: u32,
    flags: u8,
    file_id: u64,
    /// Ссылка на другую папку: показываем, но внутрь не идём.
    stop: bool,
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

fn long_path(p: &Path) -> OsString {
    let mut s = OsString::from(r"\\?\");
    s.push(p);
    s
}

fn unix(filetime: i64) -> u32 {
    (filetime / 10_000_000 - 11_644_473_600).clamp(0, u32::MAX as i64) as u32
}

/// Вся папка одним дескриптором: с реальным размером на диске и номерами файлов,
/// поэтому не нужно открывать каждый файл отдельно.
fn read_dir(path: &Path, buf: &mut [u64], out: &mut Vec<Raw>) -> std::io::Result<()> {
    let dir = fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(long_path(path))?;
    let bytes = std::mem::size_of_val(buf);
    loop {
        // SAFETY: дескриптор открыт, буфер выровнен по 8 и его длина передана честно.
        let ok = unsafe {
            GetFileInformationByHandleEx(dir.as_raw_handle() as _, FileIdBothDirectoryInfo, buf.as_mut_ptr().cast(), bytes as u32)
        };
        if ok == 0 {
            let e = unsafe { GetLastError() };
            return if e == ERROR_NO_MORE_FILES { Ok(()) } else { Err(std::io::Error::from_raw_os_error(e as i32)) };
        }
        let mut off = 0usize;
        loop {
            // SAFETY: система заполнила буфер цепочкой записей; off берём из её же NextEntryOffset.
            let (e, name) = unsafe {
                let p = buf.as_ptr().cast::<u8>().add(off).cast::<FILE_ID_BOTH_DIR_INFO>();
                let name = std::slice::from_raw_parts(std::ptr::addr_of!((*p).FileName).cast::<u16>(), (*p).FileNameLength as usize / 2);
                (&*p, name)
            };
            if name != [b'.' as u16] && name != [b'.' as u16, b'.' as u16] {
                let attr = e.FileAttributes;
                // У точек повторной обработки в EaSize лежит их тег; этот бит — «ссылка на другое место».
                let link = attr & FILE_ATTRIBUTE_REPARSE_POINT != 0 && e.EaSize & 0x2000_0000 != 0;
                let cloud = attr & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN) != 0;
                let is_dir = attr & FILE_ATTRIBUTE_DIRECTORY != 0;
                out.push(Raw {
                    name: OsString::from_wide(name).to_string_lossy().into(),
                    alloc: if is_dir || link { 0 } else { e.AllocationSize.max(0) as u64 },
                    size: if is_dir || link { 0 } else { e.EndOfFile.max(0) as u64 },
                    mtime: unix(e.LastWriteTime),
                    flags: if is_dir { DIR } else { 0 } | if cloud { CLOUD } else { 0 } | if link { LINK } else { 0 },
                    file_id: e.FileId as u64,
                    stop: link || attr & FILE_ATTRIBUTE_RECALL_ON_OPEN != 0,
                });
            }
            if e.NextEntryOffset == 0 {
                break;
            }
            off += e.NextEntryOffset as usize;
        }
    }
}

/* ---------------------------------------------------------------- обход диска */

struct Work {
    nodes: Vec<Node>,
    seen: HashSet<u64>,
    queue: Vec<(u32, PathBuf)>,
    /// Папки, которые ещё в очереди или читаются.
    pending: usize,
    bytes: u64,
    files: u64,
    current: PathBuf,
}

/// `None` — остановили.
fn scan(root: &Path, dedupe: bool, stop: &AtomicBool, progress: impl Fn(Progress) + Sync) -> Option<Tree> {
    let node = Node { name: root.to_string_lossy().into(), alloc: 0, size: 0, parent: 0, first: 0, count: 0, files: 0, mtime: 0, flags: DIR };
    let work = Mutex::new(Work {
        nodes: vec![node],
        seen: HashSet::new(),
        queue: vec![(0, root.to_path_buf())],
        pending: 1,
        bytes: 0,
        files: 0,
        current: root.to_path_buf(),
    });
    let (wake, finished) = (Condvar::new(), AtomicBool::new(false));
    let threads = thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let mut buf = vec![0u64; 8192];
                let mut raw = Vec::new();
                loop {
                    let (id, path) = {
                        let mut w = work.lock().unwrap();
                        loop {
                            if w.pending == 0 || stop.load(Relaxed) {
                                finished.store(true, Relaxed);
                                wake.notify_all();
                                return;
                            }
                            if let Some(job) = w.queue.pop() {
                                break job;
                            }
                            w = wake.wait_timeout(w, Duration::from_millis(100)).unwrap().0;
                        }
                    };
                    raw.clear();
                    let res = read_dir(&path, &mut buf, &mut raw);
                    let mut w = work.lock().unwrap();
                    let w = &mut *w;
                    if res.is_err() {
                        w.nodes[id as usize].flags |= DENIED;
                    }
                    let first = w.nodes.len() as u32;
                    w.nodes[id as usize].first = first;
                    w.nodes[id as usize].count = raw.len() as u32;
                    for (i, r) in raw.drain(..).enumerate() {
                        let mut n = Node { name: r.name, alloc: r.alloc, size: r.size, parent: id, first: 0, count: 0, files: 0, mtime: r.mtime, flags: r.flags };
                        if n.flags & DIR != 0 {
                            if !r.stop {
                                w.queue.push((first + i as u32, path.join(&*n.name)));
                                w.pending += 1;
                            }
                        } else {
                            if dedupe && r.file_id != 0 && !w.seen.insert(r.file_id) {
                                n.flags |= LINK;
                                n.alloc = 0;
                            }
                            w.bytes += n.alloc;
                            w.files += 1;
                        }
                        w.nodes.push(n);
                    }
                    w.current = path;
                    w.pending -= 1;
                    wake.notify_all();
                }
            });
        }
        s.spawn(|| {
            while !finished.load(Relaxed) {
                thread::sleep(Duration::from_millis(120));
                let p = {
                    let w = work.lock().unwrap();
                    Progress { files: w.files, bytes: w.bytes, total: 0, current: w.current.display().to_string() }
                };
                progress(p);
            }
        });
    });
    if stop.load(Relaxed) {
        return None;
    }
    let mut nodes = work.into_inner().unwrap().nodes;
    // Дети всегда правее родителя, поэтому размеры папок набираются одним проходом с конца.
    for i in (1..nodes.len()).rev() {
        let (a, z, p) = (nodes[i].alloc, nodes[i].size, nodes[i].parent as usize);
        let f = if nodes[i].flags & DIR != 0 { nodes[i].files } else { 1 };
        nodes[p].alloc += a;
        nodes[p].size += z;
        nodes[p].files += f;
    }
    Some(Tree { nodes })
}

/* ---------------------------------------------------------------- просмотр */

impl Tree {
    fn get(&self, id: u32) -> Result<&Node, String> {
        self.nodes.get(id as usize).ok_or_else(|| "Нет такой папки — просканируйте диск заново".into())
    }

    pub fn path(&self, id: u32) -> Option<PathBuf> {
        self.nodes.get(id as usize)?;
        Some(self.chain(id).iter().map(|&i| &*self.nodes[i as usize].name).collect())
    }

    fn chain(&self, mut id: u32) -> Vec<u32> {
        let mut v = vec![id];
        while id != 0 {
            id = self.nodes[id as usize].parent;
            v.push(id);
        }
        v.reverse();
        v
    }

    fn children(&self, n: &Node) -> std::ops::Range<u32> {
        n.first..n.first + n.count
    }

    fn item(&self, id: u32) -> Item {
        let n = &self.nodes[id as usize];
        let dir = n.flags & DIR != 0;
        Item {
            id,
            name: n.name.to_string(),
            dir,
            denied: n.flags & DENIED != 0,
            bytes: n.alloc,
            files: n.files,
            mtime: n.mtime,
            kind: if dir { "" } else { kind_of(&n.name) },
        }
    }

    fn row(&self, id: u32) -> FileRow {
        FileRow { item: self.item(id), path: self.path(id).unwrap_or_default().display().to_string() }
    }

    fn sorted(&self, n: &Node) -> Vec<u32> {
        let mut ids: Vec<u32> = self.children(n).collect();
        ids.sort_unstable_by_key(|&i| std::cmp::Reverse(self.nodes[i as usize].alloc));
        ids
    }

    pub fn dir(&self, id: u32) -> Result<DirView, String> {
        let n = self.get(id)?;
        let ids = self.sorted(n);
        let (show, rest) = ids.split_at(ids.len().min(MAX_CHILDREN));
        Ok(DirView {
            id,
            path: self.path(id).unwrap_or_default().display().to_string(),
            bytes: n.alloc,
            crumbs: self.chain(id).into_iter().map(|i| (i, self.nodes[i as usize].name.to_string())).collect(),
            items: show.iter().map(|&i| self.item(i)).collect(),
            rest: rest.len(),
            rest_bytes: rest.iter().map(|&i| self.nodes[i as usize].alloc).sum(),
        })
    }

    pub fn files(&self, f: &Filter) -> FileList {
        let query = f.query.trim().to_lowercase();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let newest = if f.older_days == 0 { u64::MAX } else { now.saturating_sub(f.older_days as u64 * 86400) };
        let mut ids: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|&i| {
                let n = &self.nodes[i as usize];
                n.flags & (DIR | LINK) == 0
                    && n.alloc >= f.min_bytes.max(1)
                    && (n.mtime as u64) <= newest
                    && (f.kind.is_empty() || kind_of(&n.name) == f.kind)
                    && (query.is_empty() || n.name.to_lowercase().contains(&query))
            })
            .collect();
        let (total, bytes) = (ids.len(), ids.iter().map(|&i| self.nodes[i as usize].alloc).sum());
        ids.sort_unstable_by_key(|&i| std::cmp::Reverse(self.nodes[i as usize].alloc));
        ids.truncate(MAX_FILES);
        FileList { total, bytes, rows: ids.into_iter().map(|i| self.row(i)).collect() }
    }

    fn summary(&self) -> Summary {
        let mut kinds: HashMap<&'static str, (u64, u64)> = HashMap::new();
        for n in self.nodes.iter().filter(|n| n.flags & DIR == 0) {
            let k = kinds.entry(kind_of(&n.name)).or_default();
            k.0 += n.alloc;
            k.1 += 1;
        }
        let mut kinds: Vec<KindSum> = kinds.into_iter().map(|(kind, (bytes, files))| KindSum { kind, bytes, files }).collect();
        kinds.sort_by_key(|k| std::cmp::Reverse(k.bytes));
        Summary {
            root: self.nodes[0].name.to_string(),
            bytes: self.nodes[0].alloc,
            files: self.nodes[0].files,
            denied: self.nodes.iter().filter(|n| n.flags & DENIED != 0).count() as u32,
            kinds,
        }
    }

    /// Карта: вложенные прямоугольники, площадь — размер.
    pub fn map(&self, id: u32, w: f32, h: f32) -> Result<Vec<Tile>, String> {
        self.get(id)?;
        let mut out = Vec::new();
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            self.tiles(id, [0.0, 0.0, w.min(8000.0), h.min(8000.0)], &mut out);
        }
        Ok(out)
    }

    fn tiles(&self, id: u32, [x, y, w, h]: [f32; 4], out: &mut Vec<Tile>) {
        let n = &self.nodes[id as usize];
        if n.alloc == 0 || w < 1.0 || h < 1.0 {
            return;
        }
        // Слишком мелкую папку рисуем одним прямоугольником.
        if n.flags & DIR == 0 || w < 6.0 || h < 6.0 || w * h < 90.0 {
            let i = self.item(id);
            out.push(Tile { id, x, y, w, h, name: i.name, bytes: i.bytes, dir: i.dir, kind: if i.dir { OTHER } else { i.kind } });
            return;
        }
        let ids: Vec<u32> = self.sorted(n).into_iter().take_while(|&i| self.nodes[i as usize].alloc > 0).collect();
        let k = (w * h) as f64 / n.alloc as f64;
        let areas: Vec<f64> = ids.iter().map(|&i| self.nodes[i as usize].alloc as f64 * k).collect();
        for (i, r) in ids.iter().zip(squarify(&areas, [x, y, w, h])) {
            self.tiles(*i, r, out);
        }
    }
}

/// Раскладка «почти квадратами». `areas` отсортированы по убыванию, в сумме дают площадь прямоугольника.
fn squarify(areas: &[f64], rect: [f32; 4]) -> Vec<[f32; 4]> {
    let [mut x, mut y, mut w, mut h] = rect.map(f64::from);
    let mut out = Vec::with_capacity(areas.len());
    let mut i = 0;
    while i < areas.len() {
        let side = w.min(h).max(1e-9);
        // Худшая пропорция ряда с суммой sum, самым большим a и самым маленьким b.
        let worst = |sum: f64, a: f64, b: f64| (side * side * a / (sum * sum)).max(sum * sum / (side * side * b));
        let (mut end, mut sum) = (i + 1, areas[i]);
        while end < areas.len() && worst(sum + areas[end], areas[i], areas[end]) <= worst(sum, areas[i], areas[end - 1]) {
            sum += areas[end];
            end += 1;
        }
        let thick = sum / side;
        let mut pos = 0.0;
        for a in &areas[i..end] {
            let len = a / thick;
            let r = if w >= h { [x, y + pos, thick, len] } else { [x + pos, y, len, thick] };
            out.push(r.map(|v| v as f32));
            pos += len;
        }
        if w >= h {
            x += thick;
            w = (w - thick).max(0.0);
        } else {
            y += thick;
            h = (h - thick).max(0.0);
        }
        i = end;
    }
    out
}

/* ---------------------------------------------------------------- дубликаты */

/// Системные папки и внутренности программ: одинаковые файлы там нужны самим программам.
const DUP_SKIP_TOP: &[&str] = &[
    "windows", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "recovery", ".proryv-quarantine",
];
const DUP_SKIP_ANY: &[&str] = &["appdata", "node_modules", ".git"];

/// Хеш начала файла (`limit`) или всего. `None` — не прочитался или изменился.
fn hash(path: &Path, size: u64, limit: u64, stop: &AtomicBool, done: &AtomicU64) -> Option<[u8; 32]> {
    let mut f = fs::File::open(long_path(path)).ok()?;
    if f.metadata().ok()?.len() != size {
        return None;
    }
    let mut h = Sha256::new();
    let mut buf = vec![0u8; limit.min(1 << 20) as usize];
    let mut left = limit.min(size);
    while left > 0 {
        if stop.load(Relaxed) {
            return None;
        }
        let part = left.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..part]).ok()?;
        h.update(&buf[..part]);
        left -= part as u64;
        done.fetch_add(part as u64, Relaxed);
    }
    Some(h.finalize().into())
}

/// Делит группы одинакового размера на группы с одинаковым хешем.
fn split(t: &Tree, groups: Vec<Vec<u32>>, limit: u64, stop: &AtomicBool, skipped: &AtomicUsize, progress: &(impl Fn(Progress) + Sync)) -> Vec<Vec<u32>> {
    let jobs: Vec<(usize, u32)> = groups.iter().enumerate().flat_map(|(g, ids)| ids.iter().map(move |&i| (g, i))).collect();
    let total: u64 = jobs.iter().map(|&(_, i)| t.nodes[i as usize].size.min(limit)).sum();
    let (next, done, active) = (AtomicUsize::new(0), AtomicU64::new(0), AtomicUsize::new(4));
    let found: Mutex<HashMap<(usize, [u8; 32]), Vec<u32>>> = Mutex::default();
    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(&(g, i)) = jobs.get(next.fetch_add(1, Relaxed)) {
                    if stop.load(Relaxed) {
                        break;
                    }
                    match hash(&t.path(i).unwrap_or_default(), t.nodes[i as usize].size, limit, stop, &done) {
                        Some(h) => found.lock().unwrap().entry((g, h)).or_default().push(i),
                        None => drop(skipped.fetch_add(1, Relaxed)),
                    }
                }
                active.fetch_sub(1, Relaxed);
            });
        }
        s.spawn(|| {
            let mut last = Instant::now();
            while active.load(Relaxed) > 0 {
                thread::sleep(Duration::from_millis(20));
                if last.elapsed() > Duration::from_millis(150) {
                    last = Instant::now();
                    progress(Progress { files: next.load(Relaxed).min(jobs.len()) as u64, bytes: done.load(Relaxed), total, current: String::new() });
                }
            }
        });
    });
    found.into_inner().unwrap().into_values().filter(|v| v.len() > 1).collect()
}

fn dups(t: &Tree, min_bytes: u64, stop: &AtomicBool, progress: impl Fn(Progress) + Sync) -> Option<Dups> {
    let mut skip = vec![false; t.nodes.len()];
    let mut by_size: HashMap<u64, Vec<u32>> = HashMap::new();
    for (i, n) in t.nodes.iter().enumerate().skip(1) {
        if n.flags & DIR != 0 {
            let is = |list: &[&str]| list.iter().any(|x| x.eq_ignore_ascii_case(&n.name));
            skip[i] = skip[n.parent as usize] || (n.parent == 0 && is(DUP_SKIP_TOP)) || is(DUP_SKIP_ANY);
        } else if !skip[n.parent as usize] && n.flags & (LINK | CLOUD) == 0 && n.size >= min_bytes.max(1) {
            by_size.entry(n.size).or_default().push(i as u32);
        }
    }
    let skipped = AtomicUsize::new(0);
    let groups = by_size.into_values().filter(|v| v.len() > 1).collect();
    // Сначала дешёвая проверка начала файла, полностью читаем только совпавшие.
    let groups = split(t, groups, 64 * 1024, stop, &skipped, &progress);
    let groups = split(t, groups, u64::MAX, stop, &skipped, &progress);
    if stop.load(Relaxed) {
        return None;
    }
    let size = |g: &Vec<u32>| t.nodes[g[0] as usize].size;
    let waste = |g: &Vec<u32>| size(g) * (g.len() as u64 - 1);
    let mut groups = groups;
    groups.sort_by_key(|g| std::cmp::Reverse(waste(g)));
    Some(Dups {
        wasted: groups.iter().map(waste).sum(),
        groups: groups.len(),
        skipped: skipped.into_inner(),
        list: groups.iter().take(MAX_GROUPS).map(|g| DupGroup { bytes: size(g), files: g.iter().map(|&i| t.row(i)).collect() }).collect(),
    })
}

/* ---------------------------------------------------------------- состояние */

static TREE: Mutex<Option<Arc<Tree>>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

struct Busy;
impl Busy {
    fn take() -> Result<Self, String> {
        if BUSY.swap(true, Relaxed) {
            return Err("Подождите, идёт другая проверка".into());
        }
        STOP.store(false, Relaxed);
        Ok(Busy)
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Relaxed);
    }
}

pub const STOPPED: &str = "Остановлено";

pub fn cancel() {
    STOP.store(true, Relaxed);
}

pub fn tree() -> Result<Arc<Tree>, String> {
    TREE.lock().unwrap().clone().ok_or_else(|| "Сначала просканируйте диск".into())
}

pub fn scan_drive(root: &str, progress: impl Fn(Progress) + Send + Sync) -> Result<Summary, String> {
    let drive = drives().into_iter().find(|d| d.root == root).ok_or("Диск не найден")?;
    let _busy = Busy::take()?;
    // Старое дерево освобождаем заранее, чтобы не держать в памяти два.
    *TREE.lock().unwrap() = None;
    let t = scan(Path::new(root), volume(root).1 == "NTFS", &STOP, |p| progress(Progress { total: drive.total - drive.free, ..p })).ok_or(STOPPED)?;
    let s = t.summary();
    *TREE.lock().unwrap() = Some(Arc::new(t));
    Ok(s)
}

pub fn find_dups(min_bytes: u64, progress: impl Fn(Progress) + Send + Sync) -> Result<Dups, String> {
    let t = tree()?;
    let _busy = Busy::take()?;
    dups(&t, min_bytes, &STOP, progress).ok_or_else(|| STOPPED.into())
}

/// Метка и файловая система.
fn volume(root: &str) -> (String, String) {
    let (mut label, mut fs) = ([0u16; 64], [0u16; 64]);
    let null = std::ptr::null_mut();
    // SAFETY: строка с нулём на конце, размеры буферов переданы верно.
    unsafe { GetVolumeInformationW(wide(OsStr::new(root)).as_ptr(), label.as_mut_ptr(), 64, null, null, null, fs.as_mut_ptr(), 64) };
    let text = |b: &[u16]| String::from_utf16_lossy(b.split(|&c| c == 0).next().unwrap_or_default());
    (text(&label), text(&fs))
}

pub fn drives() -> Vec<Drive> {
    // SAFETY: функции только читают сведения о дисках.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = format!("{}:\\", (b'A' + i) as char);
            let w = wide(OsStr::new(&root));
            // 2 — съёмный, 3 — обычный. Сетевые и CD не показываем.
            if !matches!(unsafe { GetDriveTypeW(w.as_ptr()) }, 2 | 3) {
                return None;
            }
            let (mut avail, mut total, mut free) = (0, 0, 0);
            let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
            (ok != 0 && total > 0).then(|| Drive { label: volume(&root).0, root, total, free })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pc-space-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn run(root: &Path) -> Tree {
        scan(root, true, &AtomicBool::new(false), |_| ()).unwrap()
    }

    fn find(t: &Tree, name: &str) -> u32 {
        t.nodes.iter().position(|n| &*n.name == name).unwrap() as u32
    }

    #[test]
    fn sizes_paths_links_and_junctions() {
        let d = temp("scan");
        fs::create_dir_all(d.join("папка/deep")).unwrap();
        fs::write(d.join("папка/deep/big.mp4"), vec![1; 300_000]).unwrap();
        fs::write(d.join("папка/small.txt"), vec![1; 20_000]).unwrap();
        fs::hard_link(d.join("папка/deep/big.mp4"), d.join("папка/again.mp4")).unwrap();
        let j = d.join("loop");
        assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&j).arg(&d).output().unwrap().status.success());

        let t = run(&d);
        let total = t.nodes[0].alloc;
        assert!((320_000..420_000).contains(&total), "жёсткая ссылка и junction не удваивают размер: {total}");
        assert_eq!(t.nodes[0].files, 3);
        assert_eq!(t.nodes[find(&t, "loop") as usize].count, 0);
        assert_eq!(t.path(find(&t, "small.txt")).unwrap(), d.join("папка").join("small.txt"));
        assert_eq!(t.dir(find(&t, "папка")).unwrap().crumbs.len(), 2);
        assert_eq!(t.files(&Filter { kind: "video".into(), ..Default::default() }).total, 1);
        assert_eq!(t.files(&Filter { query: "SMALL".into(), ..Default::default() }).total, 1);
        assert_eq!(t.files(&Filter { older_days: 1, ..Default::default() }).total, 0);
        assert!(t.dir(9999).is_err());
        fs::remove_dir(&j).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn folder_with_many_files_is_read_completely() {
        let d = temp("many");
        for i in 0..3000 {
            fs::write(d.join(format!("file-with-a-rather-long-name-{i:05}.bin")), b"x").unwrap();
        }
        assert_eq!(run(&d).nodes[0].files, 3000);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn stop_returns_nothing() {
        let d = temp("stop");
        assert!(scan(&d, true, &AtomicBool::new(true), |_| ()).is_none());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_real_copies_are_duplicates() {
        let d = temp("dups");
        fs::create_dir_all(d.join("AppData")).unwrap();
        let mut data = vec![7u8; 200_000];
        fs::write(d.join("one.bin"), &data).unwrap();
        fs::write(d.join("two.bin"), &data).unwrap();
        fs::write(d.join("AppData/three.bin"), &data).unwrap();
        fs::hard_link(d.join("one.bin"), d.join("link.bin")).unwrap();
        data[199_999] = 8; // то же начало и размер, другой конец
        fs::write(d.join("other.bin"), &data).unwrap();

        let r = dups(&run(&d), 1000, &AtomicBool::new(false), |_| ()).unwrap();
        assert_eq!((r.groups, r.wasted, r.skipped), (1, 200_000, 0));
        assert_eq!(r.list[0].files.len(), 2);
        assert!(r.list[0].files.iter().all(|f| f.path.ends_with("one.bin") || f.path.ends_with("two.bin") || f.path.ends_with("link.bin")));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn map_fills_the_rectangle_without_overlap() {
        let areas = [4000.0, 3000.0, 1500.0, 1000.0, 400.0, 100.0];
        let r = squarify(&areas, [0.0, 0.0, 100.0, 100.0]);
        for (a, [x, y, w, h]) in areas.iter().zip(&r) {
            assert!((w * h - *a as f32).abs() < 1.0);
            assert!(*x >= -0.01 && *y >= -0.01 && x + w <= 100.1 && y + h <= 100.1);
        }
        for (i, a) in r.iter().enumerate() {
            for b in &r[i + 1..] {
                let ox = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
                let oy = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
                assert!(ox < 0.01 || oy < 0.01);
            }
        }
    }

    /// Настоящий диск C: cargo test live --release -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_drive() {
        let t0 = Instant::now();
        let s = scan_drive("C:\\", |_| ()).unwrap();
        let d = drives().into_iter().find(|d| d.root == "C:\\").unwrap();
        println!("{} файлов, {} ГБ из занятых {} ГБ, нет доступа {}, {:?}", s.files, s.bytes >> 30, (d.total - d.free) >> 30, s.denied, t0.elapsed());
        let t = tree().unwrap();
        let t1 = Instant::now();
        println!("карта: {} плиток, {:?}", t.map(0, 800.0, 250.0).unwrap().len(), t1.elapsed());
        let t2 = Instant::now();
        println!("файлы от 100 МБ: {}, {:?}", t.files(&Filter { min_bytes: 100 << 20, ..Default::default() }).total, t2.elapsed());
        assert!(s.bytes <= d.total);
    }
}
