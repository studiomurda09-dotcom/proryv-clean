//! Карантин: файлы не удаляются, а переносятся (мгновенно, в пределах того же диска).
//! Через 7 дней карантин очищается сам; до этого всё можно вернуть.

use crate::{engine::force_remove, protect::data_dir};
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize)]
struct Entry {
    orig: PathBuf,
    stored: PathBuf,
    size: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub id: u64,
    roots: Vec<PathBuf>,
    entries: Vec<Entry>,
}

#[derive(Serialize)]
pub struct SessionInfo {
    pub id: u64,
    pub files: usize,
    pub bytes: u64,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn sessions_dir() -> PathBuf {
    data_dir().join("sessions")
}

/// Корень карантина на том же диске, что и файл, — чтобы перенос был переименованием.
fn root_for(path: &Path) -> Option<PathBuf> {
    let Some(Component::Prefix(p)) = path.components().next() else { return None };
    let drive = p.as_os_str().to_string_lossy().to_string();
    let sys = env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    if drive.eq_ignore_ascii_case(&sys) {
        Some(data_dir().join("quarantine"))
    } else {
        Some(PathBuf::from(format!("{drive}\\.proryv-quarantine")))
    }
}

impl Session {
    pub fn new() -> Self {
        Self { id: now_ms(), roots: Vec::new(), entries: Vec::new() }
    }

    pub fn stash(&mut self, path: &Path, size: u64) -> io::Result<()> {
        let root = root_for(path).ok_or_else(|| io::Error::other("no drive"))?.join(self.id.to_string());
        let rel: PathBuf = path.components().filter(|c| matches!(c, Component::Normal(_))).collect();
        let stored = root.join(rel);
        if let Some(parent) = stored.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(path, &stored)?;
        if !self.roots.contains(&root) {
            self.roots.push(root);
        }
        self.entries.push(Entry { orig: path.to_path_buf(), stored, size });
        Ok(())
    }

    pub fn save(&self) -> io::Result<()> {
        if self.entries.is_empty() {
            return Ok(());
        }
        fs::create_dir_all(sessions_dir())?;
        let json = serde_json::to_string(self).map_err(io::Error::other)?;
        fs::write(sessions_dir().join(format!("{}.json", self.id)), json)
    }

    fn load(id: u64) -> Option<Self> {
        let s = fs::read_to_string(sessions_dir().join(format!("{id}.json"))).ok()?;
        serde_json::from_str(&s).ok()
    }

    fn forget(&self) {
        for r in &self.roots {
            let _ = fs::remove_dir_all(r);
        }
        let _ = fs::remove_file(sessions_dir().join(format!("{}.json", self.id)));
    }
}

pub fn list() -> Vec<SessionInfo> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(sessions_dir()) {
        for e in rd.flatten() {
            let id = e.path().file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse().ok());
            if let Some(s) = id.and_then(Session::load) {
                out.push(SessionInfo {
                    id: s.id,
                    files: s.entries.len(),
                    bytes: s.entries.iter().map(|e| e.size).sum(),
                });
            }
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

/// Возвращает файлы на место. Если на месте уже лежит новый файл с тем же именем — не перезаписываем.
pub fn restore(id: u64) -> Result<(usize, usize), String> {
    let s = Session::load(id).ok_or("Сессия не найдена")?;
    let (mut ok, mut failed) = (0, 0);
    for e in &s.entries {
        if e.orig.exists() {
            failed += 1;
            continue;
        }
        if let Some(parent) = e.orig.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::rename(&e.stored, &e.orig) {
            Ok(_) => ok += 1,
            Err(_) => failed += 1,
        }
    }
    if failed == 0 {
        s.forget();
    }
    Ok((ok, failed))
}

pub fn purge(id: u64) -> Result<(), String> {
    let s = Session::load(id).ok_or("Сессия не найдена")?;
    for e in &s.entries {
        let _ = force_remove(&e.stored);
    }
    s.forget();
    Ok(())
}

pub fn purge_older_than_days(days: u64) {
    let limit = now_ms().saturating_sub(days * 24 * 3600 * 1000);
    for s in list() {
        if s.id < limit {
            let _ = purge(s.id);
        }
    }
}
