//! Что именно мы чистим. Только известные папки с кешами и логами —
//! никаких «поищем мусор по всему диску».

use serde::Serialize;
use std::{env, fs, path::PathBuf};

pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub desc: &'static str,
    pub default_on: bool,
    /// Файлы моложе этого возраста не трогаем: ими может пользоваться программа.
    pub min_age_hours: u64,
    pub paths: Vec<PathBuf>,
}

#[derive(Serialize)]
pub struct CatInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub desc: &'static str,
    pub default_on: bool,
    pub available: bool,
}

impl Category {
    pub fn existing_paths(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for p in &self.paths {
            if p.is_dir() && !out.iter().any(|o| o == p) {
                out.push(p.clone());
            }
        }
        out
    }

    pub fn info(&self) -> CatInfo {
        CatInfo {
            id: self.id,
            name: self.name,
            group: self.group,
            desc: self.desc,
            default_on: self.default_on,
            available: !self.existing_paths().is_empty(),
        }
    }
}

fn ev(key: &str) -> Option<PathBuf> {
    env::var_os(key).map(PathBuf::from)
}

fn under(base: Option<PathBuf>, rels: &[&str]) -> Vec<PathBuf> {
    match base {
        Some(b) => rels.iter().map(|r| b.join(r)).collect(),
        None => Vec::new(),
    }
}

fn sys_drive() -> PathBuf {
    let d = env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    PathBuf::from(format!("{d}\\"))
}

/// Кеши Chromium-браузеров: только Cache / Code Cache / GPUCache в каждом профиле.
/// История, пароли, куки и вкладки не трогаются.
fn chromium(base: Option<PathBuf>) -> Vec<PathBuf> {
    let Some(b) = base else { return Vec::new() };
    let mut profiles = vec![b.clone()];
    if let Ok(rd) = fs::read_dir(&b) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                profiles.push(e.path());
            }
        }
    }
    let mut out = Vec::new();
    for p in profiles {
        for sub in ["Cache", "Code Cache", "GPUCache"] {
            let c = p.join(sub);
            if c.is_dir() {
                out.push(c);
            }
        }
    }
    out
}

fn firefox() -> Vec<PathBuf> {
    let Some(base) = ev("LOCALAPPDATA").map(|l| l.join("Mozilla\\Firefox\\Profiles")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(base) {
        for e in rd.flatten() {
            out.push(e.path().join("cache2"));
        }
    }
    out
}

pub fn all() -> Vec<Category> {
    let local = ev("LOCALAPPDATA");
    let roaming = ev("APPDATA");
    let home = ev("USERPROFILE");
    let progdata = ev("ProgramData");
    let steam = ev("ProgramFiles(x86)").map(|p| p.join("Steam"));
    let sd = sys_drive();

    let mut temp = Vec::new();
    temp.extend(ev("TEMP"));
    temp.extend(ev("SystemRoot").map(|r| r.join("Temp")));

    let mut crash = under(local.clone(), &[
        "CrashDumps",
        "Microsoft\\Windows\\WER\\ReportArchive",
        "Microsoft\\Windows\\WER\\ReportQueue",
    ]);
    crash.extend(under(progdata.clone(), &[
        "Microsoft\\Windows\\WER\\ReportArchive",
        "Microsoft\\Windows\\WER\\ReportQueue",
    ]));

    let mut discord = Vec::new();
    for app in ["discord", "discordptb", "discordcanary"] {
        discord.extend(under(roaming.clone().map(|r| r.join(app)), &["Cache", "Code Cache", "GPUCache"]));
    }

    let mut browsers = Vec::new();
    for b in [
        "Google\\Chrome\\User Data",
        "Microsoft\\Edge\\User Data",
        "Yandex\\YandexBrowser\\User Data",
        "BraveSoftware\\Brave-Browser\\User Data",
        "Opera Software",
    ] {
        browsers.extend(chromium(local.clone().map(|l| l.join(b))));
    }
    browsers.extend(firefox());

    let mut dev = under(local.clone(), &["npm-cache", "pip\\cache", "Yarn\\Cache"]);
    dev.extend(under(home.clone(), &[".gradle\\caches", ".cargo\\registry\\cache"]));

    vec![
        Category {
            id: "temp",
            name: "Временные файлы Windows",
            group: "Система",
            desc: "Папки Temp. Файлы младше суток пропускаем — ими могут пользоваться открытые программы.",
            default_on: true,
            min_age_hours: 24,
            paths: temp,
        },
        Category {
            id: "crash",
            name: "Краш-дампы и отчёты об ошибках",
            group: "Система",
            desc: "Снимки памяти упавших программ и очередь отчётов Windows Error Reporting.",
            default_on: true,
            min_age_hours: 1,
            paths: crash,
        },
        Category {
            id: "drivers",
            name: "Остатки установщиков драйверов",
            group: "Игры и драйверы",
            desc: "Распакованные установщики NVIDIA и AMD в корне системного диска.",
            default_on: true,
            min_age_hours: 24,
            paths: vec![sd.join("NVIDIA"), sd.join("AMD")],
        },
        Category {
            id: "shaders",
            name: "Кеш шейдеров",
            group: "Игры и драйверы",
            desc: "DirectX / NVIDIA / AMD / Intel. Освобождает много места, но первый запуск игр после очистки может подтормаживать.",
            default_on: false,
            min_age_hours: 1,
            paths: under(local.clone(), &[
                "NVIDIA\\DXCache",
                "NVIDIA\\GLCache",
                "NVIDIA Corporation\\NV_Cache",
                "D3DSCache",
                "AMD\\DxCache",
                "AMD\\DxcCache",
                "AMD\\GLCache",
                "Intel\\ShaderCache",
            ]),
        },
        Category {
            id: "steam",
            name: "Логи и веб-кеш Steam",
            group: "Игры и драйверы",
            desc: "Логи клиента, дампы и кеш встроенного браузера. Игры и сохранения не трогаются.",
            default_on: true,
            min_age_hours: 1,
            paths: under(steam, &["logs", "dumps", "appcache\\httpcache"]),
        },
        Category {
            id: "roblox",
            name: "Логи Roblox",
            group: "Игры и драйверы",
            desc: "Логи клиента и Studio. Места (.rbxl) и модели не трогаются.",
            default_on: true,
            min_age_hours: 1,
            paths: under(local.clone(), &["Roblox\\logs"]),
        },
        Category {
            id: "discord",
            name: "Кеш Discord",
            group: "Браузеры и мессенджеры",
            desc: "Кеш картинок и кода. Переписка и настройки не трогаются. Лучше закрыть Discord перед очисткой.",
            default_on: true,
            min_age_hours: 1,
            paths: discord,
        },
        Category {
            id: "browsers",
            name: "Кеш браузеров",
            group: "Браузеры и мессенджеры",
            desc: "Chrome, Edge, Яндекс, Brave, Opera, Firefox. Только кеш — пароли, история и вкладки остаются.",
            default_on: true,
            min_age_hours: 1,
            paths: browsers,
        },
        Category {
            id: "dev",
            name: "Кеши пакетных менеджеров",
            group: "Разработка",
            desc: "npm, pip, Yarn, Gradle, Cargo. Пакеты скачаются заново при следующей сборке.",
            default_on: false,
            min_age_hours: 24,
            paths: dev,
        },
    ]
}
