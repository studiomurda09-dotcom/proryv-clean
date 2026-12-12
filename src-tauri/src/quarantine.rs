//! Карантин: файлы не удаляются, а переносятся (мгновенно, в пределах того же диска).
//! Срок задаётся в настройках; до его конца всё можно вернуть.

use crate::{engine::force_remove, protect::data_dir};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize)]
struct Entry {
    orig: PathBuf,
    stored: PathBuf,
    size: u64,
}

/// Идущая очистка. Запись о файле попадает в журнал ДО переноса:
/// если программа упадёт на полпути, уже перенесённое всё равно можно вернуть.
pub struct Session {
    id: u64,
    dir: PathBuf,
    log: Option<fs::File>,
}

/// Прошлая очистка, прочитанная с диска.
#[derive(Deserialize)]
struct Saved {
    id: u64,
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
        Self { id: now_ms(), dir: sessions_dir(), log: None }
    }

    pub fn stash(&mut self, path: &Path, size: u64) -> io::Result<()> {
        let root = root_for(path).ok_or_else(|| io::Error::other("no drive"))?.join(self.id.to_string());
        let rel: PathBuf = path.components().filter(|c| matches!(c, Component::Normal(_))).collect();
        let stored = root.join(rel);
        if let Some(parent) = stored.parent() {
            fs::create_dir_all(parent)?;
        }
        self.record(&root, &Entry { orig: path.to_path_buf(), stored: stored.clone(), size })?;
        fs::rename(path, &stored)
    }

    fn record(&mut self, root: &Path, e: &Entry) -> io::Result<()> {
        let mut line = serde_json::to_string(&(root, e)).map_err(io::Error::other)?;
        line.push('\n');
        if self.log.is_none() {
            fs::create_dir_all(&self.dir)?;
            self.log = Some(fs::File::create(self.dir.join(format!("{}.jsonl", self.id)))?);
        }
        self.log.as_mut().unwrap().write_all(line.as_bytes())
    }
}

impl Saved {
    fn load(dir: &Path, id: u64) -> Option<Self> {
        let mut s = match fs::read(dir.join(format!("{id}.jsonl"))) {
            Ok(bytes) => {
                let mut s = Saved { id, roots: Vec::new(), entries: Vec::new() };
                let text = String::from_utf8_lossy(&bytes);
                for (root, e) in text.lines().filter_map(|l| serde_json::from_str::<(PathBuf, Entry)>(l).ok()) {
                    if !s.roots.contains(&root) {
                        s.roots.push(root);
                    }
                    s.entries.push(e);
                }
                s
            }
            // Формат версий до 0.3.0.
            Err(_) => serde_json::from_str(&fs::read_to_string(dir.join(format!("{id}.json"))).ok()?).ok()?,
        };
        // Чего нет в карантине, то не перенеслось или уже возвращено.
        s.entries.retain(|e| e.stored.exists());
        Some(s)
    }

    fn forget(&self, dir: &Path) {
        for r in &self.roots {
            let _ = fs::remove_dir_all(r);
        }
        for ext in ["json", "jsonl"] {
            let _ = fs::remove_file(dir.join(format!("{}.{ext}", self.id)));
        }
    }
}

pub fn list() -> Vec<SessionInfo> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(sessions_dir()) {
        for e in rd.flatten() {
            let id = e.path().file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse().ok());
            if let Some(s) = id.and_then(|id| Saved::load(&sessions_dir(), id)).filter(|s| !s.entries.is_empty()) {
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
    restore_in(&sessions_dir(), id)
}

fn restore_in(dir: &Path, id: u64) -> Result<(usize, usize), String> {
    let s = Saved::load(dir, id).ok_or("Сессия не найдена")?;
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
        s.forget(dir);
    }
    Ok((ok, failed))
}

pub fn purge(id: u64) -> Result<(), String> {
    let s = Saved::load(&sessions_dir(), id).ok_or("Сессия не найдена")?;
    for e in &s.entries {
        let _ = force_remove(&e.stored);
    }
    s.forget(&sessions_dir());
    Ok(())
}

/// Все сессии с диска, в том числе опустевшие: `list()` их не показывает, но журналы надо убирать.
fn all_ids() -> Vec<u64> {
    let mut ids: Vec<u64> = fs::read_dir(sessions_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.path().file_stem()?.to_str()?.parse().ok())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

pub fn purge_older_than_days(days: u64) {
    let limit = now_ms().saturating_sub(days * 24 * 3600 * 1000);
    for id in all_ids().into_iter().filter(|&id| id < limit) {
        let _ = purge(id);
    }
}

/// «Освободить сейчас»: стереть весь карантин. Возвращает освобождённые байты.
pub fn purge_all() -> u64 {
    let freed = list().iter().map(|s| s.bytes).sum();
    for id in all_ids() {
        let _ = purge(id);
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Очистка, которая оборвалась: журнал есть — файлы вернуть можно.
    #[test]
    fn interrupted_session_restores_and_retry_works() {
        let base = env::temp_dir().join(format!("pc-quarantine-{}", std::process::id()));
        let (dir, root, src) = (base.join("sessions"), base.join("q"), base.join("src"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&src).unwrap();
        let mut s = Session { id: 42, dir: dir.clone(), log: None };
        for n in ["a", "b", "never-moved"] {
            let e = Entry { orig: src.join(n), stored: root.join(n), size: 1 };
            s.record(&root, &e).unwrap();
            if n != "never-moved" {
                fs::write(&e.stored, n).unwrap();
            }
        }
        drop(s);
        // Обрыв посреди записи последней строки.
        let mut log = fs::OpenOptions::new().append(true).open(dir.join("42.jsonl")).unwrap();
        log.write_all(b"[\"C:").unwrap();
        drop(log);

        // Место «b» занято новым файлом: возвращается только «a».
        fs::write(src.join("b"), "new").unwrap();
        assert_eq!(restore_in(&dir, 42).unwrap(), (1, 1));
        // Повтор не считает возвращённый «a» ошибкой.
        fs::remove_file(src.join("b")).unwrap();
        assert_eq!(restore_in(&dir, 42).unwrap(), (1, 0));
        assert_eq!(fs::read_to_string(src.join("b")).unwrap(), "b");
        assert!(!dir.join("42.jsonl").exists());
        fs::remove_dir_all(&base).unwrap();
    }
}
