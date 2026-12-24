//! Твики Windows: телеметрия, реклама, Copilot и т.п.
//! Каждый твик — набор значений реестра. «Включён» = все значения стоят как в `on`.
//! Перед включением запоминаем, что стояло у человека, и откат возвращает именно это.
//! Для твиков, включённых версиями до 0.6.0, записи нет — им ставим `off` (None — значение удаляется, как в чистой Windows).
//! HKCU пишем сами, HKLM — одним .cmd с правами администратора (один запрос UAC).

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
use winreg::enums::{RegType, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_QWORD, REG_SZ};
use winreg::{RegKey, RegValue};

#[derive(Clone, Copy, PartialEq)]
enum Hive {
    Cu,
    Lm,
}

#[derive(Clone, Copy, PartialEq)]
enum V {
    D(u32),
    S(&'static str),
}

struct Val {
    hive: Hive,
    path: &'static str,
    name: &'static str,
    on: V,
    off: Option<V>,
}

struct Tweak {
    id: &'static str,
    name: &'static str,
    group: &'static str,
    desc: &'static str,
    /// "safe" — ничего не ломает; "caution" — может отключить нужную кому-то функцию.
    risk: &'static str,
    recommended: bool,
    /// Что твик даёт на практике — честно, чтобы было понятно, есть ли смысл.
    impact: &'static str,
    /// Влияет ли на скорость/ресурсы (а не только на приватность или удобство).
    perf: bool,
    vals: &'static [Val],
    /// Службы, которые останавливаем сразу при применении.
    stop: &'static [&'static str],
}

const fn cu(path: &'static str, name: &'static str, on: V, off: Option<V>) -> Val {
    Val { hive: Hive::Cu, path, name, on, off }
}
const fn lm(path: &'static str, name: &'static str, on: V, off: Option<V>) -> Val {
    Val { hive: Hive::Lm, path, name, on, off }
}
use V::{D, S};

const ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

macro_rules! pol {
    ($p:literal) => {
        concat!(r"SOFTWARE\Policies\Microsoft\Windows\", $p)
    };
}
macro_rules! cdm {
    ($n:literal) => {
        cu(r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", $n, D(0), Some(D(1)))
    };
}

static TWEAKS: &[Tweak] = &[
    // ---------- Приватность ----------
    Tweak {
        id: "telemetry", name: "Телеметрия Windows", group: "Приватность", risk: "safe", recommended: true,
        impact: "Две службы меньше в фоне и меньше записи на диск", perf: true,
        desc: "Минимальный уровень сбора данных и отключение служб DiagTrack и dmwappushservice.",
        vals: &[
            lm(pol!("DataCollection"), "AllowTelemetry", D(0), None),
            lm(r"SYSTEM\CurrentControlSet\Services\DiagTrack", "Start", D(4), Some(D(2))),
            lm(r"SYSTEM\CurrentControlSet\Services\dmwappushservice", "Start", D(4), Some(D(3))),
        ],
        stop: &["DiagTrack", "dmwappushservice"],
    },
    Tweak {
        id: "adid", name: "Рекламный идентификатор", group: "Приватность", risk: "safe", recommended: true,
        impact: "Только приватность, на скорость не влияет", perf: false,
        desc: "Приложения не смогут показывать рекламу по вашему профилю.",
        vals: &[
            cu(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", D(0), Some(D(1))),
            lm(pol!("AdvertisingInfo"), "DisabledByGroupPolicy", D(1), None),
        ],
        stop: &[],
    },
    Tweak {
        id: "tailored", name: "Персональные советы по данным диагностики", group: "Приватность", risk: "safe", recommended: true,
        impact: "Только приватность, на скорость не влияет", perf: false,
        desc: "Windows не будет подбирать советы и рекламу по собранной диагностике.",
        vals: &[cu(r"Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", D(0), Some(D(1)))],
        stop: &[],
    },
    Tweak {
        id: "activity", name: "Журнал действий", group: "Приватность", risk: "safe", recommended: true,
        impact: "Приватность и чуть меньше фоновой записи", perf: false,
        desc: "Не собирать и не отправлять историю открытых программ и файлов.",
        vals: &[
            lm(pol!("System"), "EnableActivityFeed", D(0), None),
            lm(pol!("System"), "PublishUserActivities", D(0), None),
            lm(pol!("System"), "UploadUserActivities", D(0), None),
        ],
        stop: &[],
    },
    Tweak {
        id: "feedback", name: "Запросы отзывов", group: "Приватность", risk: "safe", recommended: true,
        impact: "Меньше всплывающих окон", perf: false,
        desc: "Убирает всплывающие «Оцените Windows» и уведомления центра отзывов.",
        vals: &[
            cu(r"Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", D(0), None),
            lm(pol!("DataCollection"), "DoNotShowFeedbackNotifications", D(1), None),
        ],
        stop: &[],
    },
    Tweak {
        id: "wer", name: "Отчёты об ошибках", group: "Приватность", risk: "caution", recommended: false,
        impact: "После сбоев Windows не собирает и не отправляет отчёты в фоне", perf: true,
        desc: "Windows перестанет отправлять отчёты о сбоях в Microsoft. Иногда они помогают найти решение проблемы.",
        vals: &[lm(r"SOFTWARE\Microsoft\Windows\Windows Error Reporting", "Disabled", D(1), None)],
        stop: &[],
    },
    // ---------- Реклама и ИИ ----------
    Tweak {
        id: "suggest", name: "Реклама в «Пуске» и настройках", group: "Реклама и ИИ", risk: "safe", recommended: true,
        impact: "Windows не ставит лишние игры — бережёт место", perf: false,
        desc: "Убирает «рекомендуемые» приложения и тихую установку игр вроде Candy Crush.",
        vals: &[
            cdm!("SystemPaneSuggestionsEnabled"),
            cdm!("SilentInstalledAppsEnabled"),
            cdm!("SubscribedContent-338388Enabled"),
            cdm!("SubscribedContent-338389Enabled"),
            cdm!("SubscribedContent-353694Enabled"),
            cdm!("SubscribedContent-353696Enabled"),
        ],
        stop: &[],
    },
    Tweak {
        id: "lockscreen", name: "Советы на экране блокировки", group: "Реклама и ИИ", risk: "safe", recommended: true,
        impact: "Только чистота интерфейса", perf: false,
        desc: "Без «интересных фактов» и рекламы поверх обоев блокировки.",
        vals: &[cdm!("RotatingLockScreenOverlayEnabled"), cdm!("SubscribedContent-338387Enabled")],
        stop: &[],
    },
    Tweak {
        id: "bing", name: "Bing в поиске «Пуска»", group: "Реклама и ИИ", risk: "safe", recommended: true,
        impact: "Поиск в «Пуске» быстрее и работает без интернета", perf: true,
        desc: "Поиск ищет только на компьютере и не отправляет запросы в интернет.",
        vals: &[cu(r"Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", D(1), None)],
        stop: &[],
    },
    Tweak {
        id: "copilot", name: "Copilot", group: "Реклама и ИИ", risk: "safe", recommended: true,
        impact: "Убирает лишний процесс и кнопку", perf: false,
        desc: "Отключает встроенного ассистента и убирает его кнопку с панели задач.",
        vals: &[
            cu(r"Software\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", D(1), None),
            cu(ADV, "ShowCopilotButton", D(0), Some(D(1))),
        ],
        stop: &[],
    },
    Tweak {
        id: "recall", name: "Recall (снимки экрана ИИ)", group: "Реклама и ИИ", risk: "safe", recommended: true,
        impact: "Экономит место на диске и ресурсы на ПК с Copilot+", perf: true,
        desc: "Запрещает Windows периодически сохранять снимки экрана для поиска по истории.",
        vals: &[lm(pol!("WindowsAI"), "DisableAIDataAnalysis", D(1), None)],
        stop: &[],
    },
    Tweak {
        id: "widgets", name: "Виджеты и новости", group: "Реклама и ИИ", risk: "safe", recommended: false,
        impact: "Минус фоновый процесс виджетов, обычно 100–200 МБ памяти", perf: true,
        desc: "Убирает панель новостей и погоды, которая висит в фоне.",
        vals: &[lm(r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", D(0), None)],
        stop: &[],
    },
    // ---------- Удобство и игры ----------
    Tweak {
        id: "gamedvr", name: "Фоновая запись игр (Game DVR)", group: "Удобство и игры", risk: "safe", recommended: true,
        impact: "Меньше нагрузки на видеокарту и диск в играх", perf: true,
        desc: "Xbox Game Bar перестанет писать видео в фоне — меньше нагрузка в играх. Скриншоты Win+Alt+PrtSc пропадут.",
        vals: &[
            cu(r"System\GameConfigStore", "GameDVR_Enabled", D(0), Some(D(1))),
            lm(pol!("GameDVR"), "AllowGameDVR", D(0), None),
        ],
        stop: &[],
    },
    Tweak {
        id: "ext", name: "Показывать расширения файлов", group: "Удобство и игры", risk: "safe", recommended: true,
        impact: "Безопасность: видно подделки вроде «фото.jpg.exe»", perf: false,
        desc: "Видно, где «фото.jpg», а где «фото.jpg.exe».",
        vals: &[cu(ADV, "HideFileExt", D(0), Some(D(1)))],
        stop: &[],
    },
    Tweak {
        id: "endtask", name: "«Завершить задачу» на панели задач", group: "Удобство и игры", risk: "safe", recommended: false,
        impact: "Удобство", perf: false,
        desc: "ПКМ по зависшей программе на панели задач — и она закрыта, без диспетчера задач.",
        vals: &[cu(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings", "TaskbarEndTask", D(1), None)],
        stop: &[],
    },
    Tweak {
        id: "classicmenu", name: "Классическое контекстное меню", group: "Удобство и игры", risk: "safe", recommended: false,
        impact: "Удобство", perf: false,
        desc: "Полное меню по правой кнопке без «Показать дополнительные параметры». Только Windows 11, после перезапуска проводника.",
        vals: &[cu(r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32", "", S(""), None)],
        stop: &[],
    },
];


#[derive(Serialize)]
pub struct TweakInfo {
    id: &'static str,
    name: &'static str,
    group: &'static str,
    desc: &'static str,
    risk: &'static str,
    recommended: bool,
    impact: &'static str,
    perf: bool,
    admin: bool,
    on: bool,
}

/// Что стояло в реестре до включения твика.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum Was {
    /// Значения не было (`key` — был ли сам раздел).
    Absent { key: bool },
    Value { kind: u32, bytes: Vec<u8> },
}

/// Что записать: `on`/`off` из таблицы или запомненное.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Set { kind: u32, bytes: Vec<u8> },
    Remove,
    /// Убрать вместе с разделом, который мы же и создали (классическое меню).
    RemoveKey,
}

impl Target {
    fn of(v: &Val, t: Option<V>) -> Self {
        match t {
            Some(D(n)) => Target::Set { kind: REG_DWORD as u32, bytes: n.to_le_bytes().to_vec() },
            Some(S(s)) => Target::Set { kind: REG_SZ as u32, bytes: s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect() },
            None if v.name.is_empty() => Target::RemoveKey,
            None => Target::Remove,
        }
    }
    fn back(v: &Val, was: &Was) -> Self {
        match was {
            Was::Value { kind, bytes } => Target::Set { kind: *kind, bytes: bytes.clone() },
            Was::Absent { key: false } if v.name.is_empty() => Target::RemoveKey,
            Was::Absent { .. } => Target::Remove,
        }
    }
}

/// Ветки реестра и файл с запомненным. В тестах — своя тестовая ветка и временная папка.
struct Place {
    cu: RegKey,
    lm: RegKey,
    file: std::path::PathBuf,
}

impl Place {
    fn real() -> Self {
        Place {
            cu: RegKey::predef(HKEY_CURRENT_USER),
            lm: RegKey::predef(HKEY_LOCAL_MACHINE),
            file: crate::protect::data_dir().join("tweaks-before.json"),
        }
    }

    fn root(&self, h: Hive) -> &RegKey {
        if h == Hive::Cu { &self.cu } else { &self.lm }
    }

    fn is_set(&self, v: &Val) -> bool {
        let Ok(k) = self.root(v.hive).open_subkey_with_flags(v.path, KEY_READ) else { return false };
        match v.on {
            D(n) => k.get_value::<u32, _>(v.name).map_or(false, |x| x == n),
            S(s) => k.get_value::<String, _>(v.name).map_or(false, |x| x == s),
        }
    }

    fn is_on(&self, t: &Tweak) -> bool {
        t.vals.iter().all(|v| self.is_set(v))
    }

    fn read(&self, v: &Val) -> Result<Was, String> {
        use std::io::ErrorKind::NotFound;
        let k = match self.root(v.hive).open_subkey_with_flags(v.path, KEY_READ) {
            Ok(k) => k,
            Err(e) if e.kind() == NotFound => return Ok(Was::Absent { key: false }),
            Err(e) => return Err(e.to_string()),
        };
        match k.get_raw_value(v.name) {
            Ok(r) => Ok(Was::Value { kind: r.vtype as u32, bytes: r.bytes }),
            Err(e) if e.kind() == NotFound => Ok(Was::Absent { key: true }),
            Err(e) => Err(e.to_string()),
        }
    }

    fn memory(&self) -> Memory {
        fs::read_to_string(&self.file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// Запоминает нынешние значения твиков, которые сейчас включим.
    fn remember(&self, m: &mut Memory, on: &[&Tweak]) -> Result<(), String> {
        for t in on.iter().filter(|t| !self.is_on(t)) {
            for v in t.vals {
                let key = key_of(v);
                // Значение уже наше с прошлой неудачной попытки — запомненное тогда не затираем.
                if m.contains_key(&key) && self.is_set(v) {
                    continue;
                }
                m.insert(key, self.read(v)?);
            }
        }
        save_memory(&self.file, m).map_err(|e| format!("Не удалось запомнить прежние значения, твики не изменены: {e}"))
    }

    /// Что записать, чтобы выключить твик.
    fn undo(m: &Memory, v: &Val) -> Target {
        m.get(&key_of(v)).map_or_else(|| Target::of(v, v.off), |was| Target::back(v, was))
    }
}

type Memory = BTreeMap<String, Was>;

fn key_of(v: &Val) -> String {
    format!(r"{}\{}|{}", if v.hive == Hive::Cu { "HKCU" } else { "HKLM" }, v.path, v.name)
}

fn save_memory(file: &Path, m: &Memory) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(m).map_err(std::io::Error::other)?)?;
    fs::rename(&tmp, file)
}

fn reg_type(kind: u32) -> Option<(RegType, &'static str)> {
    Some(match kind {
        1 => (REG_SZ, "REG_SZ"),
        2 => (REG_EXPAND_SZ, "REG_EXPAND_SZ"),
        3 => (REG_BINARY, "REG_BINARY"),
        4 => (REG_DWORD, "REG_DWORD"),
        7 => (REG_MULTI_SZ, "REG_MULTI_SZ"),
        11 => (REG_QWORD, "REG_QWORD"),
        _ => return None,
    })
}

pub fn list() -> Vec<TweakInfo> {
    let place = Place::real();
    TWEAKS
        .iter()
        .map(|t| TweakInfo {
            id: t.id,
            name: t.name,
            group: t.group,
            desc: t.desc,
            risk: t.risk,
            recommended: t.recommended,
            impact: t.impact,
            perf: t.perf,
            admin: t.vals.iter().any(|v| v.hive == Hive::Lm),
            on: place.is_on(t),
        })
        .collect()
}

fn write_cu(cu: &RegKey, v: &Val, target: &Target) -> std::io::Result<()> {
    let gone = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    };
    match target {
        Target::Set { kind, bytes } => {
            let (vtype, _) = reg_type(*kind).ok_or_else(|| std::io::Error::other("тип значения"))?;
            cu.create_subkey(v.path)?.0.set_raw_value(v.name, &RegValue { bytes: bytes.clone(), vtype })
        }
        Target::RemoveKey => gone(cu.delete_subkey_all(v.path)),
        Target::Remove => match cu.open_subkey_with_flags(v.path, winreg::enums::KEY_SET_VALUE) {
            Ok(k) => gone(k.delete_value(v.name)),
            Err(_) => Ok(()),
        },
    }
}

/// `None` — такое значение через reg add безопасно не записать. Все наши значения HKLM — DWORD,
/// а текст из реестра в командную строку с правами администратора не подставляем.
fn cmd_line(v: &Val, target: &Target) -> Option<String> {
    let Target::Set { kind, bytes } = target else {
        return Some(format!("reg delete \"HKLM\\{}\" /v \"{}\" /f >nul 2>&1", v.path, v.name));
    };
    let (vtype, name) = reg_type(*kind)?;
    let data = match (vtype, &bytes[..]) {
        (REG_DWORD, &[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]).to_string(),
        (REG_QWORD, b) => u64::from_le_bytes(b.try_into().ok()?).to_string(),
        (REG_BINARY, b) if !b.is_empty() => b.iter().map(|x| format!("{x:02x}")).collect(),
        _ => return None,
    };
    Some(format!("reg add \"HKLM\\{}\" /v \"{}\" /t {name} /d {data} /f >nul", v.path, v.name))
}

/// Применяет изменения: `on` — включить твики, `off` — вернуть как было.
pub fn apply(on: &[String], off: &[String], restore_point: bool) -> Result<(), String> {
    let place = Place::real();
    let pick = |ids: &[String]| TWEAKS.iter().filter(|t| ids.iter().any(|i| i == t.id)).collect::<Vec<_>>();
    let (on, off) = (pick(on), pick(off));
    let mut memory = place.memory();
    place.remember(&mut memory, &on)?;

    let mut jobs: Vec<(&Val, Target)> = Vec::new();
    jobs.extend(on.iter().flat_map(|t| t.vals).map(|v| (v, Target::of(v, Some(v.on)))));
    jobs.extend(off.iter().flat_map(|t| t.vals).map(|v| (v, Place::undo(&memory, v))));

    let mut errors = 0;
    let mut lines = Vec::new();
    for (v, target) in jobs.iter().filter(|(v, _)| v.hive == Hive::Lm) {
        match cmd_line(v, target) {
            Some(l) => lines.push(l),
            None => errors += 1,
        }
    }
    lines.extend(on.iter().flat_map(|t| t.stop).map(|s| format!("sc stop {s} >nul 2>&1")));
    // Сначала то, на что нужны права: если в них откажут, твик не применится наполовину.
    if !lines.is_empty() {
        let rp = "powershell -NoProfile -Command \"$n=@(Get-ComputerRestorePoint).Count; Checkpoint-Computer -Description 'Proryv Clean: твики' -RestorePointType MODIFY_SETTINGS; if (@(Get-ComputerRestorePoint).Count -le $n) { exit 1 }\" >nul 2>&1";
        if is_elevated() {
            // Программа уже от администратора: команды запускаем напрямую, без промежуточного файла.
            if restore_point && !run_line(rp) {
                return Err("Точка восстановления не создалась: Windows разрешает одну в сутки, или защита системы выключена. \
                            Снимите галочку, чтобы применить без неё."
                    .into());
            }
            errors += lines.iter().filter(|l| !run_line(l)).count();
        } else {
            if restore_point {
                lines.insert(0, rp.into());
            }
            run_elevated(&lines)?;
        }
    }
    errors += jobs.iter().filter(|(v, target)| v.hive == Hive::Cu && write_cu(&place.cu, v, target).is_err()).count();
    if errors > 0 {
        // Запомненное оставляем: по нему можно повторить откат.
        return Err(format!("Не удалось изменить {errors} значений реестра"));
    }
    off.iter().flat_map(|t| t.vals).for_each(|v| drop(memory.remove(&key_of(v))));
    let _ = save_memory(&place.file, &memory);
    Ok(())
}

pub fn is_elevated() -> bool {
    // SAFETY: функция без аргументов, только читает маркер процесса.
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// Одна строка вида `reg add … >nul` через cmd. `sc stop` для остановленной службы
/// и `reg delete` для отсутствующего значения — не ошибка.
fn run_line(line: &str) -> bool {
    use std::os::windows::process::CommandExt;
    let ok = std::process::Command::new("cmd")
        .raw_arg(format!("/C {line}"))
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .status()
        .is_ok_and(|s| s.success());
    ok || line.starts_with("sc stop") || line.starts_with("reg delete")
}

fn run_elevated(lines: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let path = std::env::temp_dir().join("proryv-clean-tweaks.cmd");
    // chcp 65001 — чтобы русское описание точки восстановления не превратилось в кракозябры.
    let body = format!("@echo off\r\nchcp 65001 >nul\r\n{}\r\n", lines.join("\r\n"));
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    let p = path.display().to_string().replace('\'', "''");
    let ps = format!("Start-Process -FilePath cmd.exe -ArgumentList '/c \"\"{p}\"\"' -Verb RunAs -Wait -WindowStyle Hidden");
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .status()
        .map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&path);
    match status? {
        s if s.success() => Ok(()),
        _ => Err("Нужно разрешение администратора — изменения для всей системы не применены".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Test {
        place: Place,
        base: String,
        dir: std::path::PathBuf,
    }
    impl Test {
        /// Своя ветка в HKCU вместо обеих настоящих; удаляется, даже если тест упал.
        fn new(name: &str) -> Self {
            let base = format!(r"Software\ProryvCleanTest-{name}-{}", std::process::id());
            let key = |sub: &str| RegKey::predef(HKEY_CURRENT_USER).create_subkey(format!(r"{base}\{sub}")).unwrap().0;
            let dir = std::env::temp_dir().join(format!("pc-tweaks-{name}-{}", std::process::id()));
            Test { place: Place { cu: key("cu"), lm: key("lm"), file: dir.join("tweaks-before.json") }, base, dir }
        }
        fn write(&self, v: &Val, t: &Target) {
            write_cu(self.place.root(v.hive), v, t).unwrap();
        }
        fn enable(&self, t: &Tweak) {
            let mut m = self.place.memory();
            self.place.remember(&mut m, &[t]).unwrap();
            t.vals.iter().for_each(|v| self.write(v, &Target::of(v, Some(v.on))));
            assert!(self.place.is_on(t));
        }
        fn disable(&self, t: &Tweak) {
            let m = self.place.memory();
            t.vals.iter().for_each(|v| self.write(v, &Place::undo(&m, v)));
        }
        fn state(&self, t: &Tweak) -> Vec<Was> {
            t.vals.iter().map(|v| self.place.read(v).unwrap()).collect()
        }
    }
    impl Drop for Test {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.base);
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
    fn tweak(id: &str) -> &'static Tweak {
        TWEAKS.iter().find(|t| t.id == id).unwrap()
    }
    fn dword(n: u32) -> Was {
        Was::Value { kind: 4, bytes: n.to_le_bytes().to_vec() }
    }

    #[test]
    fn undo_returns_what_the_user_had() {
        let t = Test::new("undo");
        // Служба была отключена самим человеком иначе, чем в чистой Windows; одно значение уже «наше».
        let tel = tweak("telemetry");
        t.write(&tel.vals[0], &Target::back(&tel.vals[0], &dword(1)));
        t.write(&tel.vals[1], &Target::back(&tel.vals[1], &dword(3)));
        t.write(&tel.vals[2], &Target::back(&tel.vals[2], &dword(4)));
        // Строка вместо числа и полное отсутствие.
        let ad = tweak("adid");
        t.write(&ad.vals[0], &Target::Set { kind: 1, bytes: vec![b'x', 0, 0, 0] });
        for tw in [tel, ad, tweak("ext"), tweak("suggest"), tweak("classicmenu")] {
            let before = t.state(tw);
            t.enable(tw);
            // Повторное включение не портит запомненное.
            t.enable(tw);
            t.disable(tw);
            assert_eq!(t.state(tw).iter().map(clean).collect::<Vec<_>>(), before.iter().map(clean).collect::<Vec<_>>(), "{}", tw.id);
            assert!(!t.place.is_on(tw));
        }
        // Раздел классического меню создали мы — он убран целиком.
        assert_eq!(t.state(tweak("classicmenu")), [Was::Absent { key: false }]);
    }

    /// Пустой раздел после отката безвреден — сравниваем только значения.
    fn clean(w: &Was) -> Was {
        if matches!(w, Was::Absent { .. }) { Was::Absent { key: true } } else { w.clone() }
    }

    #[test]
    fn half_applied_tweak_keeps_the_first_memory() {
        let t = Test::new("half");
        let g = tweak("gamedvr");
        t.write(&g.vals[0], &Target::back(&g.vals[0], &dword(7)));
        let mut m = t.place.memory();
        t.place.remember(&mut m, &[g]).unwrap();
        // Применилась только первая половина.
        t.write(&g.vals[0], &Target::of(&g.vals[0], Some(g.vals[0].on)));
        assert!(!t.place.is_on(g));
        t.enable(g);
        t.disable(g);
        assert_eq!(t.state(g)[0], dword(7));
    }

    #[test]
    fn tweaks_from_old_versions_revert_as_before() {
        let t = Test::new("old");
        let (ext, tel) = (tweak("ext"), tweak("telemetry"));
        for tw in [ext, tel] {
            tw.vals.iter().for_each(|v| t.write(v, &Target::of(v, Some(v.on))));
            // Уже включён: запоминать «наши» значения как прежние нельзя.
            let mut m = t.place.memory();
            t.place.remember(&mut m, &[tw]).unwrap();
            assert!(m.is_empty());
            t.disable(tw);
        }
        assert_eq!(t.state(ext), [dword(1)]);
        assert_eq!(clean(&t.state(tel)[0]), Was::Absent { key: true });
        assert_eq!(t.state(tel)[1..], [dword(2), dword(3)]);
    }

    #[test]
    fn values_are_unique_and_commands_are_safe() {
        let mut keys: Vec<String> = TWEAKS.iter().flat_map(|t| t.vals).map(key_of).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n, "одно значение в двух твиках сломало бы откат");

        let v = &tweak("wer").vals[0];
        assert!(cmd_line(v, &Target::of(v, Some(v.on))).unwrap().contains("/t REG_DWORD /d 1 /f"));
        assert!(cmd_line(v, &Target::Remove).unwrap().starts_with("reg delete"));
        assert!(cmd_line(v, &Target::Set { kind: 3, bytes: vec![0, 255] }).unwrap().contains("/t REG_BINARY /d 00ff /f"));
        assert_eq!(cmd_line(v, &Target::Set { kind: 1, bytes: b"\"\0&\0".to_vec() }), None);
        assert_eq!(cmd_line(v, &Target::Set { kind: 4, bytes: vec![1] }), None);
    }
}
