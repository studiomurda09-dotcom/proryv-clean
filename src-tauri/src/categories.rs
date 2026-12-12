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
    /// Через карантин (если он включён). Кеши, которые программы сами скачают заново, удаляются сразу:
    /// карантин на том же диске места не освобождает.
    pub quarantine: bool,
    pub paths: Vec<PathBuf>,
}

/// Корзина: чистится через оболочку Windows, а не пофайлово.
pub const RECYCLE: &str = "recycle";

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
        // Бывают и отдельные файлы (MEMORY.DMP).
        for p in &self.paths {
            if p.exists() && !out.iter().any(|o| o == p) {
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
            available: self.id == RECYCLE || !self.existing_paths().is_empty(),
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

/// Все библиотеки Steam: основная и перечисленные в libraryfolders.vdf ("path"  "D:\SteamLibrary").
fn steam_libraries(steam: Option<&PathBuf>) -> Vec<PathBuf> {
    let Some(steam) = steam else { return Vec::new() };
    let mut out = vec![steam.clone()];
    if let Ok(text) = fs::read_to_string(steam.join("steamapps\\libraryfolders.vdf")) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split('"').collect();
            // ["\t\t", "path", "\t\t", "D:\\\\SteamLibrary", ""]
            if parts.len() >= 4 && parts[1] == "path" {
                let p = PathBuf::from(parts[3].replace("\\\\", "\\"));
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Корни обычных дисков (C:\, D:\ …) — для остатков обновлений Windows.
fn fixed_drives() -> Vec<PathBuf> {
    crate::space::drives().into_iter().map(|d| PathBuf::from(d.root)).collect()
}

pub fn all() -> Vec<Category> {
    let local = ev("LOCALAPPDATA");
    let roaming = ev("APPDATA");
    let home = ev("USERPROFILE");
    let progdata = ev("ProgramData");
    let steam = ev("ProgramFiles(x86)").map(|p| p.join("Steam"));
    let windir = ev("SystemRoot");
    let sd = sys_drive();

    let mut temp = Vec::new();
    temp.extend(ev("TEMP"));
    temp.extend(windir.clone().map(|r| r.join("Temp")));

    let mut crash = under(local.clone(), &[
        "CrashDumps",
        "Microsoft\\Windows\\WER\\ReportArchive",
        "Microsoft\\Windows\\WER\\ReportQueue",
    ]);
    crash.extend(under(progdata.clone(), &[
        "Microsoft\\Windows\\WER\\ReportArchive",
        "Microsoft\\Windows\\WER\\ReportQueue",
    ]));
    // Системные дампы — нужны права администратора.
    crash.extend(under(windir.clone(), &["Minidump", "LiveKernelReports", "MEMORY.DMP"]));

    // Скачанные обновления Windows и кеш оптимизации доставки: Windows скачает заново, если понадобится.
    let winupdate = under(windir.clone(), &[
        "SoftwareDistribution\\Download",
        "ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache",
    ]);

    let winlogs = under(windir.clone(), &["Logs\\CBS", "Logs\\DISM", "Logs\\MoSetup", "Logs\\WindowsUpdate", "Panther"]);

    // Остатки установки новых версий Windows (на любом диске).
    let mut upgrade = Vec::new();
    for d in fixed_drives() {
        upgrade.extend(["$WINDOWS.~TMP", "$Windows.~BT", "$Windows.~WS"].map(|n| d.join(n)));
    }
    // Папка ESD бывает и пользовательской — берём её только на системном диске.
    upgrade.push(sd.join("ESD\\Windows"));
    upgrade.push(sd.join("ESD\\Download"));

    let mut shaders = under(local.clone(), &[
        "NVIDIA\\DXCache",
        "NVIDIA\\GLCache",
        "NVIDIA Corporation\\NV_Cache",
        "D3DSCache",
        "AMD\\DxCache",
        "AMD\\DxcCache",
        "AMD\\GLCache",
        "AMD\\VkCache",
        "Intel\\ShaderCache",
    ]);
    shaders.extend(under(progdata.clone(), &["NVIDIA Corporation\\NV_Cache"]));
    for lib in steam_libraries(steam.as_ref()) {
        shaders.push(lib.join("steamapps\\shadercache"));
    }

    let mut apps = under(local.clone(), &["Spotify\\Data", "EpicGamesLauncher\\Saved\\webcache", "EpicGamesLauncher\\Saved\\webcache_4147"]);
    apps.extend(under(roaming.clone(), &["Telegram Desktop\\tdata\\user_data", "Battle.net\\Cache"]));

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

    let mut dev = under(local.clone(), &["npm-cache", "pip\\cache", "Yarn\\Cache", "pnpm-cache", "NuGet\\v3-cache", "go-build"]);
    dev.extend(under(home.clone(), &[".gradle\\caches", ".cargo\\registry\\cache", ".cargo\\registry\\src", ".bun\\install\\cache"]));

    vec![
        Category {
            id: "temp",
            name: "Временные файлы Windows",
            group: "Система",
            desc: "Папки Temp. Файлы младше суток пропускаем — ими могут пользоваться открытые программы.",
            default_on: true,
            min_age_hours: 24,
            quarantine: true,
            paths: temp,
        },
        Category {
            id: "winupdate",
            name: "Скачанные обновления Windows",
            group: "Система",
            desc: "Уже установленные пакеты обновлений и кеш оптимизации доставки. Если что-то понадобится, Windows скачает заново.",
            default_on: true,
            min_age_hours: 24,
            quarantine: false,
            paths: winupdate,
        },
        Category {
            id: "upgrade",
            name: "Остатки установки Windows",
            group: "Система",
            desc: "Папки $WINDOWS.~BT, $WINDOWS.~TMP, $Windows.~WS и ESD, которые остаются после обновления Windows до новой версии.",
            default_on: true,
            min_age_hours: 72,
            quarantine: false,
            paths: upgrade,
        },
        Category {
            id: "crash",
            name: "Краш-дампы и отчёты об ошибках",
            group: "Система",
            desc: "Снимки памяти упавших программ и синих экранов, очередь отчётов Windows Error Reporting.",
            default_on: true,
            min_age_hours: 1,
            quarantine: false,
            paths: crash,
        },
        Category {
            id: "winlogs",
            name: "Журналы установки Windows",
            group: "Система",
            desc: "Логи обновлений и обслуживания (CBS, DISM, Panther). Нужны только для разбора старых ошибок установки.",
            default_on: true,
            min_age_hours: 72,
            quarantine: false,
            paths: winlogs,
        },
        Category {
            id: RECYCLE,
            name: "Корзина",
            group: "Система",
            desc: "Всё, что вы удалили в Корзину, на всех дисках. Вернуть после очистки будет нельзя.",
            default_on: false,
            min_age_hours: 0,
            quarantine: false,
            paths: Vec::new(),
        },
        Category {
            id: "drivers",
            name: "Остатки установщиков драйверов",
            group: "Игры и драйверы",
            desc: "Распакованные установщики NVIDIA и AMD в корне системного диска.",
            default_on: true,
            min_age_hours: 24,
            quarantine: true,
            paths: vec![sd.join("NVIDIA"), sd.join("AMD")],
        },
        Category {
            id: "shaders",
            name: "Кеш шейдеров",
            group: "Игры и драйверы",
            desc: "DirectX / NVIDIA / AMD / Intel и шейдеры Steam. Освобождает много места, но первый запуск игр после очистки может подтормаживать.",
            default_on: false,
            min_age_hours: 1,
            quarantine: false,
            paths: shaders,
        },
        Category {
            id: "steam",
            name: "Логи и веб-кеш Steam",
            group: "Игры и драйверы",
            desc: "Логи клиента, дампы и кеш встроенного браузера. Игры и сохранения не трогаются.",
            default_on: true,
            min_age_hours: 1,
            quarantine: false,
            paths: under(steam, &["logs", "dumps", "appcache\\httpcache"]),
        },
        Category {
            id: "roblox",
            name: "Логи Roblox",
            group: "Игры и драйверы",
            desc: "Логи клиента и Studio. Места (.rbxl) и модели не трогаются.",
            default_on: true,
            min_age_hours: 1,
            quarantine: false,
            paths: under(local.clone(), &["Roblox\\logs"]),
        },
        Category {
            id: "discord",
            name: "Кеш Discord",
            group: "Браузеры и мессенджеры",
            desc: "Кеш картинок и кода. Переписка и настройки не трогаются. Лучше закрыть Discord перед очисткой.",
            default_on: true,
            min_age_hours: 1,
            quarantine: false,
            paths: discord,
        },
        Category {
            id: "browsers",
            name: "Кеш браузеров",
            group: "Браузеры и мессенджеры",
            desc: "Chrome, Edge, Яндекс, Brave, Opera, Firefox. Только кеш — пароли, история и вкладки остаются.",
            default_on: true,
            min_age_hours: 1,
            quarantine: false,
            paths: browsers,
        },
        Category {
            id: "apps",
            name: "Кеш Spotify, Telegram и лаунчеров",
            group: "Браузеры и мессенджеры",
            desc: "Кеш музыки Spotify, медиа Telegram, веб-кеш Epic Games и Battle.net. Скачанные треки, чаты и игры не трогаются.",
            default_on: true,
            min_age_hours: 1,
            quarantine: false,
            paths: apps,
        },
        Category {
            id: "dev",
            name: "Кеши пакетных менеджеров",
            group: "Разработка",
            desc: "npm, pnpm, pip, Yarn, Bun, NuGet, Go, Gradle, Cargo. Пакеты скачаются заново при следующей сборке.",
            default_on: false,
            min_age_hours: 24,
            quarantine: false,
            paths: dev,
        },
    ]
}
