//! Сканирование и очистка. Удаляем пофайлово, чтобы защищённые и свежие файлы
//! оставались на месте, по ссылкам (symlink / junction) никогда не ходим.

use crate::{categories::Category, protect::Settings, quarantine::Session};
use serde::Serialize;
use std::{
    fs, io,
    path::Path,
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

#[derive(Serialize, Default)]
pub struct CleanReport {
    pub freed: u64,
    pub files: u64,
    pub failed: u64,
    pub quarantined: bool,
}

enum Verdict {
    Take(u64),
    Protected,
    Recent,
    Skip,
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
    let min_age = Duration::from_secs(cat.min_age_hours * 3600);
    if let Ok(m) = meta.modified() {
        if now.duration_since(m).unwrap_or_default() < min_age {
            return Verdict::Recent;
        }
    }
    Verdict::Take(meta.len())
}

fn entries(root: &Path) -> impl Iterator<Item = DirEntry> {
    WalkDir::new(root).follow_links(false).into_iter().filter_map(Result::ok)
}

pub fn scan_category(cat: &Category, s: &Settings) -> ScanResult {
    let now = SystemTime::now();
    let mut r = ScanResult { id: cat.id.into(), ..Default::default() };
    for root in cat.existing_paths() {
        for e in entries(&root) {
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

pub fn clean_category(cat: &Category, s: &Settings, session: &mut Option<Session>, rep: &mut CleanReport) {
    let now = SystemTime::now();
    for root in cat.existing_paths() {
        for e in entries(&root) {
            let Verdict::Take(n) = judge(&e, cat, s, now) else { continue };
            let res = match session {
                Some(q) => q.stash(e.path(), n),
                None => force_remove(e.path()),
            };
            match res {
                Ok(_) => {
                    rep.freed += n;
                    rep.files += 1;
                }
                Err(_) => rep.failed += 1,
            }
        }
        // Убираем опустевшие папки (сам корень категории оставляем).
        for e in WalkDir::new(&root).min_depth(1).contents_first(true).follow_links(false).into_iter().flatten() {
            if e.file_type().is_dir() {
                let _ = fs::remove_dir(e.path());
            }
        }
    }
}
