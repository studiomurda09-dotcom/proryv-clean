//! Сканирование и очистка. Удаляем пофайлово, чтобы защищённые и свежие файлы
//! оставались на месте, по ссылкам (symlink / junction) никогда не ходим.

use crate::{
    categories::{Category, RECYCLE},
    protect::Settings,
    quarantine::Session,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};
use walkdir::{DirEntry, WalkDir};

#[derive(Serialize, Clone)]
pub struct Progress {
    pub id: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Serialize, Default)]
pub struct ScanResult {
    pub id: String,
    pub bytes: u64,
    pub files: u64,
    pub protected: u64,
    pub protected_examples: Vec<String>,
    pub recent: u64,
}

impl ScanResult {
    fn merge(&mut self, o: ScanResult) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.protected += o.protected;
        self.recent += o.recent;
        for e in o.protected_examples {
            if self.protected_examples.len() < 4 {
                self.protected_examples.push(e);
            }
        }
    }
}

#[derive(Serialize, Default)]
pub struct CleanReport {
    /// Реально освобождено на диске.
    pub freed: u64,
    /// Перенесено в карантин: место освободится, когда карантин очистится.
    pub quarantined: u64,
    pub files: u64,
    pub failed: u64,
}

impl CleanReport {
    pub fn merge(&mut self, o: CleanReport) {
        self.freed += o.freed;
        self.quarantined += o.quarantined;
        self.files += o.files;
        self.failed += o.failed;
    }
}

enum Verdict {
    Take(u64),
    Protected,
    Recent,
    Skip,
}

fn too_young(meta: &fs::Metadata, min_age: Duration, now: SystemTime) -> bool {
    meta.modified().is_ok_and(|m| now.duration_since(m).unwrap_or_default() < min_age)
}

fn judge(e: &DirEntry, cat: &Category, s: &Settings, now: SystemTime) -> Verdict {
    // Для ссылок file_type() — symlink, а не file: такие записи пропускаем.
    if !e.file_type().is_file() {
        return Verdict::Skip;
    }
    if s.is_protected(e.path()) {
        return Verdict::Protected;
    }
    let Ok(meta) = e.metadata() else { return Verdict::Skip };
    if too_young(&meta, Duration::from_secs(cat.min_age_hours * 3600), now) {
        return Verdict::Recent;
    }
    Verdict::Take(meta.len())
}

fn entries(root: &Path) -> impl Iterator<Item = DirEntry> {
    WalkDir::new(root).follow_links(false).into_iter().filter_map(Result::ok)
}

/// Каждую папку категории обходим в своём потоке: у браузеров их десятки.
fn per_root<T: Send>(cat: &Category, f: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let roots = cat.existing_paths();
    std::thread::scope(|sc| {
        let f = &f;
        let hs: Vec<_> = roots.iter().map(|r| sc.spawn(move || f(r))).collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

pub fn scan_category(cat: &Category, s: &Settings) -> ScanResult {
    let mut r = ScanResult { id: cat.id.into(), ..Default::default() };
    if cat.id == RECYCLE {
        let (bytes, files) = recycle::query();
        r.bytes = bytes;
        r.files = files;
        return r;
    }
    let now = SystemTime::now();
    for part in per_root(cat, |root| {
        let mut r = ScanResult::default();
        for e in entries(root) {
            match judge(&e, cat, s, now) {
                Verdict::Take(n) => {
                    r.bytes += n;
                    r.files += 1;
                }
                Verdict::Protected => {
                    r.protected += 1;
                    if r.protected_examples.len() < 4 {
                        r.protected_examples.push(e.file_name().to_string_lossy().into());
                    }
                }
                Verdict::Recent => r.recent += 1,
                Verdict::Skip => {}
            }
        }
        r
    }) {
        r.merge(part);
    }
    r
}

pub fn force_remove(path: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        let mut perm = meta.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(path, perm);
        }
    }
    fs::remove_file(path)
}

pub fn clean_category(cat: &Category, s: &Settings, session: Option<&Mutex<Session>>) -> CleanReport {
    if cat.id == RECYCLE {
        let (bytes, files) = recycle::query();
        return match recycle::empty() {
            true => CleanReport { freed: bytes, files, ..Default::default() },
            false => CleanReport { failed: files.max(1), ..Default::default() },
        };
    }
    let session = session.filter(|_| cat.quarantine);
    let now = SystemTime::now();
    let min_age = Duration::from_secs(cat.min_age_hours * 3600);
    let mut rep = CleanReport::default();
    for part in per_root(cat, |root| {
        let mut rep = CleanReport::default();
        // Папки, которые и до очистки были старыми: только их и убираем, если опустеют.
        // Свежую пустую папку может прямо сейчас использовать установщик.
        let mut old_dirs: HashSet<PathBuf> = HashSet::new();
        for e in entries(root) {
            if e.depth() > 0 && e.file_type().is_dir() {
                if e.metadata().is_ok_and(|m| !too_young(&m, min_age, now)) {
                    old_dirs.insert(e.path().to_path_buf());
                }
                continue;
            }
            let Verdict::Take(n) = judge(&e, cat, s, now) else { continue };
            let res = match session {
                Some(q) => q.lock().unwrap_or_else(|e| e.into_inner()).stash(e.path(), n),
                None => force_remove(e.path()),
            };
            match res {
                Ok(_) if session.is_some() => {
                    rep.quarantined += n;
                    rep.files += 1;
                }
                Ok(_) => {
                    rep.freed += n;
                    rep.files += 1;
                }
                Err(_) => rep.failed += 1,
            }
        }
        // Убираем опустевшие папки (сам корень категории оставляем).
        for e in WalkDir::new(root).min_depth(1).contents_first(true).follow_links(false).into_iter().flatten() {
            if e.file_type().is_dir() && old_dirs.contains(e.path()) {
                let _ = fs::remove_dir(e.path());
            }
        }
        rep
    }) {
        rep.merge(part);
    }
    rep
}

/// Корзина всех дисков через оболочку Windows.
mod recycle {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHQUERYRBINFO,
    };

    /// (байт, объектов)
    pub fn query() -> (u64, u64) {
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
        // SAFETY: пустой путь — все диски; структура с верным cbSize.
        let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
        if hr < 0 {
            return (0, 0);
        }
        (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
    }

    pub fn empty() -> bool {
        if query().1 == 0 {
            return true;
        }
        // SAFETY: без окна, все диски, без вопросов и звука.
        let hr = unsafe {
            SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)
        };
        hr >= 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(root: &Path, min_age_hours: u64) -> Category {
        Category {
            id: "t",
            name: "",
            group: "",
            desc: "",
            default_on: true,
            min_age_hours,
            quarantine: false,
            paths: vec![root.to_path_buf()],
        }
    }

    #[test]
    fn fresh_empty_folders_survive_old_emptied_folders_go() {
        let d = std::env::temp_dir().join(format!("pc-engine-{}", std::process::id()));
        fs::create_dir_all(d.join("busy")).unwrap();
        fs::write(d.join("a.tmp"), b"x").unwrap();
        fs::write(d.join("keep.blend"), b"x").unwrap();
        // Минимальный возраст 0: всё «старое», кроме того, что защищено.
        let rep = clean_category(&cat(&d, 0), &Settings::default(), None);
        assert_eq!(rep.files, 1);
        assert_eq!(rep.freed, 1);
        assert!(d.join("keep.blend").exists());
        assert!(!d.join("busy").exists(), "старая пустая папка убрана");

        // С возрастом в сутки только что созданная папка остаётся.
        fs::create_dir_all(d.join("fresh")).unwrap();
        clean_category(&cat(&d, 24), &Settings::default(), None);
        assert!(d.join("fresh").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
