//! Что именно мы чистим. Только известные папки с кешами и логами —
//! никаких «поищем мусор по всему диску».

use serde::Serialize;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    RegKey,
};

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
    /// Если задано — берём только эти файлы и только если их сейчас никто не держит.
    pub only: Option<fn(&Path) -> bool>,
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
            if p.exists() && !out.iter().any(|o| same_path(o, p)) {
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

/// Windows не различает регистр: `c:\steam` и `C:\Steam` — одна папка, и считать её надо один раз.
fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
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

/// Папка Steam из реестра. Верим ей, только если там лежит сам steam.exe:
/// внутри чистится папка logs, и ошибочный путь вроде `C:\` задел бы чужие логи.
fn steam_dir() -> Option<PathBuf> {
    let read = |hive, key: &str, name: &str| RegKey::predef(hive).open_subkey(key).and_then(|k| k.get_value::<String, _>(name)).ok();
    let known = [
        read(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        read(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        read(HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    pick_steam(known.into_iter().flatten()).or_else(|| ev("ProgramFiles(x86)").map(|p| p.join("Steam")))
}

/// В реестре путь бывает со слешами Unix: `c:/program files (x86)/steam`.
fn pick_steam(known: impl Iterator<Item = String>) -> Option<PathBuf> {
    known.map(|p| PathBuf::from(p.replace('/', "\\"))).find(|p| p.is_absolute() && p.join("steam.exe").is_file())
}

/// Кеш каждого аккаунта Telegram: `user_data`, `user_data#2`, `user_data#3` …
/// Остальное в tdata — ключи и сама переписка, их не трогаем.
fn telegram_caches(tdata: Option<PathBuf>) -> Vec<PathBuf> {
    let Some(rd) = tdata.and_then(|d| fs::read_dir(d).ok()) else { return Vec::new() };
    rd.flatten()
        .filter(|e| {
            let name = e.file_name();
            let Some(rest) = name.to_str().and_then(|n| n.strip_prefix("user_data")) else { return false };
            let account = rest.is_empty() || rest.strip_prefix('#').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            account && e.file_type().is_ok_and(|t| t.is_dir())
        })
        .map(|e| e.path())
        .collect()
}

/// Установщики, которые скачал Proryv Launcher: `ProryvClean-Setup-0.5.0.exe`, `Proryv_0.4.6_x64-setup.exe`.
pub fn is_launcher_installer(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let here = path.parent().and_then(Path::file_name).is_some_and(|d| d.eq_ignore_ascii_case("downloads"));
    here && name.starts_with("proryv") && name.contains("setup") && name.ends_with(".exe")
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
                if !out.iter().any(|o| same_path(o, &p)) {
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
    let steam = steam_dir();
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
    apps.extend(under(roaming.clone(), &["Battle.net\\Cache"]));
    apps.extend(telegram_caches(roaming.clone().map(|r| r.join("Telegram Desktop\\tdata"))));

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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
            paths: winlogs,
        },
        Category {
            id: "launcher",
            name: "Старые установщики Proryv Launcher",
            group: "Система",
            desc: "Установщики утилит Proryv, которые лаунчер уже скачал и запустил. Сами программы не трогаются, а свежие и открытые файлы пропускаем.",
            default_on: true,
            min_age_hours: 24,
            quarantine: false,
            only: Some(is_launcher_installer),
            paths: under(local.clone(), &["dev.proryv.launcher\\downloads"]),
        },
        Category {
            id: RECYCLE,
            name: "Корзина",
            group: "Система",
            desc: "Всё, что вы удалили в Корзину, на всех дисках. Вернуть после очистки будет нельзя.",
            default_on: false,
            min_age_hours: 0,
            quarantine: false,
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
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
            only: None,
            paths: dev,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("pc-cat-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn steam_comes_from_registry_only_with_steam_exe() {
        let d = temp("steam");
        let unix = d.to_string_lossy().replace('\\', "/").to_lowercase();
        assert_eq!(pick_steam([unix.clone()].into_iter()), None, "без steam.exe пути не верим");
        fs::write(d.join("steam.exe"), b"x").unwrap();
        let got = pick_steam([String::new(), "steam".into(), "C:/".into(), unix].into_iter()).unwrap();
        assert!(same_path(&got, &d));

        // Библиотека с тем же путём в другом регистре не считается второй раз.
        fs::create_dir_all(d.join("steamapps")).unwrap();
        let vdf = format!("\"path\"\t\t\"{}\"\n\"path\"\t\t\"D:\\\\Lib\"\n", d.to_string_lossy().to_uppercase().replace('\\', "\\\\"));
        fs::write(d.join("steamapps\\libraryfolders.vdf"), vdf).unwrap();
        assert_eq!(steam_libraries(Some(&got)), [got.clone(), PathBuf::from("D:\\Lib")]);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn telegram_takes_every_account_and_nothing_else() {
        let d = temp("telegram");
        for n in ["user_data", "user_data#2", "user_data#13", "user_data#", "user_data#x", "user_data_old", "D877F783D5D3EF8C", "temp"] {
            fs::create_dir_all(d.join(n)).unwrap();
        }
        fs::write(d.join("user_data#4"), b"x").unwrap();
        let mut got: Vec<_> = telegram_caches(Some(d.clone())).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        got.sort();
        assert_eq!(got, ["user_data", "user_data#13", "user_data#2"]);
        assert!(telegram_caches(None).is_empty());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn launcher_installer_names() {
        for (p, ok) in [
            (r"C:\x\downloads\ProryvClean-Setup-0.5.0.exe", true),
            (r"C:\x\downloads\Proryv_0.4.6_x64-setup.exe", true),
            (r"C:\x\downloads\ProryvClean-Setup-0.5.0.exe.part", false),
            (r"C:\x\downloads\setup.exe", false),
            (r"C:\x\downloads\sub\ProryvClean-Setup-0.5.0.exe", false),
            (r"C:\x\catalog.json", false),
        ] {
            assert_eq!(is_launcher_installer(Path::new(p)), ok, "{p}");
        }
    }
}
