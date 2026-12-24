//! Защита пользовательских файлов. Даже если .blend лежит в Temp
//! (туда Blender пишет автосохранения), мы его не тронем.

use serde::{Deserialize, Serialize};
use std::{env, fs, path::Path, path::PathBuf};

/// Базовые защищённые форматы по группам. .blend1, .blend2 … защищены вместе с .blend.
pub const DEFAULT_GROUPS: &[(&str, &[&str])] = &[
    ("Blender и 3D", &[
        "blend", "fbx", "obj", "glb", "gltf", "dae", "abc", "usd", "usdz", "stl", "ply", "3ds", "bvh",
        "max", "ma", "mb", "c4d", "ztl", "zpr", "spp", "sbs", "sbsar",
    ]),
    ("Roblox", &["rbxl", "rbxlx", "rbxm", "rbxmx"]),
    ("Видео и монтаж", &[
        "mp4", "mov", "mkv", "avi", "webm", "wmv", "m4v", "flv",
        "aep", "prproj", "drp", "veg", "kdenlive", "mlt",
    ]),
    ("Музыка и звук", &["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "flp", "als", "aup3"]),
    ("Рисование и дизайн", &[
        "psd", "psb", "kra", "clip", "sai", "xcf", "afphoto", "afdesign", "ai", "aseprite", "ase",
    ]),
    ("Игровые движки", &["uasset", "umap", "uproject", "unitypackage"]),
    ("Документы", &["docx", "xlsx", "pptx", "odt", "pdf"]),
];

/// Увеличиваем, когда добавляем базовые форматы: тогда новые попадут и в уже сохранённые настройки.
const DEFAULTS_REV: u32 = 2;

pub fn default_ext() -> Vec<String> {
    DEFAULT_GROUPS.iter().flat_map(|(_, e)| e.iter().map(|s| s.to_string())).collect()
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// Своё поле-значение по умолчанию (0): у старых файлов настроек его нет.
    #[serde(default)]
    pub defaults_rev: u32,
    pub extensions: Vec<String>,
    pub folders: Vec<String>,
    pub quarantine: bool,
    pub quarantine_days: u64,
    pub scan_on_start: bool,
    /// Напоминать об очистке раз в столько дней; 0 — не напоминать.
    pub remind_days: u64,
    /// "ask" | "on" | "off": без согласия программа в интернет не ходит.
    pub check_updates: String,
    /// "system" | "ru" | "en"
    pub language: String,
    // Внешний вид — как в Proryv
    pub theme: String,
    pub accent: String,
    pub backdrop: String,
    pub bg_image: String,
    pub bg_dim: u32,
    pub animations: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            defaults_rev: DEFAULTS_REV,
            extensions: default_ext(),
            folders: Vec::new(),
            quarantine: true,
            quarantine_days: 7,
            scan_on_start: false,
            remind_days: 0,
            check_updates: "ask".into(),
            language: "system".into(),
            theme: "dark".into(),
            accent: "#ffffff".into(),
            backdrop: "none".into(),
            bg_image: String::new(),
            bg_dim: 60,
            animations: true,
        }
    }
}

pub fn data_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("ProryvClean")
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

fn read_json(path: &Path) -> Option<Settings> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

impl Settings {
    pub fn load() -> Self {
        // Битый файл — берём прошлую копию, иначе молча потеряются защищённые папки.
        let path = settings_path();
        let Some(mut s) = read_json(&path).or_else(|| read_json(&path.with_extension("bak"))) else {
            return Self::default();
        };
        // Новые базовые форматы добавляем к уже сохранённым (удалённые пользователем вручную не возвращаем
        // повторно — это делается только при смене ревизии).
        if s.defaults_rev < DEFAULTS_REV {
            for e in default_ext() {
                if !s.extensions.iter().any(|x| x.eq_ignore_ascii_case(&e)) {
                    s.extensions.push(e);
                }
            }
            s.defaults_rev = DEFAULTS_REV;
            let _ = s.save();
        }
        s
    }

    pub fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(data_dir())?;
        self.save_to(&settings_path())
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Копируем только целый файл, чтобы не затереть хорошую копию битой.
        if read_json(path).is_some() {
            let _ = fs::copy(path, path.with_extension("bak"));
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)
    }

    pub fn is_protected(&self, path: &Path) -> bool {
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let ext = ext.to_ascii_lowercase();
            // .blend1, .blend2 … — резервные копии Blender
            let base = if ext.starts_with("blend") && ext[5..].chars().all(|c| c.is_ascii_digit()) {
                "blend"
            } else {
                ext.as_str()
            };
            if self.extensions.iter().any(|e| e.eq_ignore_ascii_case(base)) {
                return true;
            }
        }
        if !self.folders.is_empty() {
            let p = path.to_string_lossy().replace('/', "\\").to_lowercase();
            for f in &self.folders {
                let f = f.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
                if !f.is_empty() && (p == f || p.starts_with(&format!("{f}\\"))) {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_protect_with_any_slashes() {
        let s = Settings { folders: vec!["D:/Проекты/".into()], ..Default::default() };
        assert!(s.is_protected(Path::new(r"D:\Проекты\a\cache.tmp")));
        assert!(s.is_protected(Path::new(r"d:\проекты\b.log")));
        assert!(!s.is_protected(Path::new(r"D:\Проекты2\b.log")));
    }

    #[test]
    fn blender_backups_are_protected() {
        let s = Settings::default();
        assert!(s.is_protected(Path::new(r"C:\Temp\a.BLEND")));
        assert!(s.is_protected(Path::new(r"C:\Temp\a.blend12")));
        assert!(!s.is_protected(Path::new(r"C:\Temp\a.tmp")));
    }

    #[test]
    fn broken_settings_fall_back_to_copy() {
        let dir = env::temp_dir().join(format!("pc-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let s = Settings { folders: vec![r"D:\A".into()], ..Default::default() };
        s.save_to(&path).unwrap();
        s.save_to(&path).unwrap();
        fs::write(&path, "{").unwrap();
        assert!(read_json(&path).is_none());
        assert_eq!(read_json(&path.with_extension("bak")).unwrap().folders, s.folders);
        // Сохранение поверх битого файла не портит хорошую копию.
        s.save_to(&path).unwrap();
        assert!(read_json(&path.with_extension("bak")).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }
}
