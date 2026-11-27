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

impl Settings {
    pub fn load() -> Self {
        let Some(mut s) = fs::read_to_string(settings_path()).ok().and_then(|s| serde_json::from_str::<Self>(&s).ok()) else {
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
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        fs::write(settings_path(), json)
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
            let p = path.to_string_lossy().to_lowercase();
            for f in &self.folders {
                let f = f.trim_end_matches(['\\', '/']).to_lowercase();
                if !f.is_empty() && (p == f || p.starts_with(&format!("{f}\\"))) {
                    return true;
                }
            }
        }
        false
    }
}
