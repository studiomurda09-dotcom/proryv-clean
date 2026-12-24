//! История очисток: одна строка JSON на событие. Ничего, кроме времени и чисел, не пишем.
//! «Освобождено» — только то, что реально ушло с диска; Корзина и карантин место ещё занимают.

use crate::protect::data_dir;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    /// Миллисекунды с 1970 года.
    pub at: u64,
    /// "clean" — очистка, "quarantine" — стёрт карантин, "bin" — файлы с вкладки «Место» ушли в Корзину.
    pub kind: String,
    pub freed: u64,
    /// Убрано, но место ещё занимает (карантин или Корзина).
    #[serde(default)]
    pub moved: u64,
    pub files: u64,
}

#[derive(Serialize, Default)]
pub struct History {
    pub total: u64,
    /// Когда чистили в последний раз (0 — ни разу).
    pub last_clean: u64,
    pub count: usize,
    pub entries: Vec<Entry>,
}

const SHOW: usize = 100;
static LOCK: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    data_dir().join("history.jsonl")
}

pub fn add(kind: &str, freed: u64, moved: u64, files: u64) {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    // История — не повод считать очистку неудачной.
    let _ = add_to(&path(), &Entry { at, kind: kind.into(), freed, moved, files });
}

fn add_to(path: &Path, e: &Entry) -> io::Result<()> {
    if e.files == 0 && e.freed == 0 {
        return Ok(());
    }
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // Перевод строки и в начале: если прошлая запись оборвалась, новая не склеится с ней.
    let line = format!("\n{}\n", serde_json::to_string(e).map_err(io::Error::other)?);
    fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(line.as_bytes())
}

pub fn load() -> History {
    load_from(&path())
}

fn load_from(path: &Path) -> History {
    let text = fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut entries: Vec<Entry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.at));
    let total = entries.iter().map(|e| e.freed).sum();
    let last_clean = entries.iter().find(|e| e.kind == "clean").map_or(0, |e| e.at);
    let count = entries.len();
    entries.truncate(SHOW);
    History { total, last_clean, count, entries }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_survive_a_broken_line() {
        let d = std::env::temp_dir().join(format!("pc-history-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = d.join("history.jsonl");
        assert_eq!(load_from(&p).total, 0);
        let e = |at, kind: &str, freed| Entry { at, kind: kind.into(), freed, moved: 5, files: 1 };
        add_to(&p, &e(10, "clean", 100)).unwrap();
        // Обрыв записи посреди строки.
        fs::OpenOptions::new().append(true).open(&p).unwrap().write_all(b"{\"at\":11,").unwrap();
        add_to(&p, &e(20, "bin", 0)).unwrap();
        add_to(&p, &e(30, "quarantine", 7)).unwrap();
        // Пустая очистка в историю не попадает.
        add_to(&p, &Entry { files: 0, ..e(40, "clean", 0) }).unwrap();
        let h = load_from(&p);
        assert_eq!((h.total, h.last_clean, h.count), (107, 10, 3));
        assert_eq!(h.entries[0], e(30, "quarantine", 7));
        fs::remove_dir_all(&d).unwrap();
    }
}
