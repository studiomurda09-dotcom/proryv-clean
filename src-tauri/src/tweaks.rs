//! Твики Windows: телеметрия, реклама, Copilot и т.п.
//! Каждый твик — набор значений реестра. «Включён» = все значения стоят как в `on`.
//! Откат возвращает `off` (None — значение удаляется, как в чистой Windows).
//! HKCU пишем сами, HKLM — одним .cmd с правами администратора (один запрос UAC).

use serde::Serialize;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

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

fn root(h: Hive) -> RegKey {
    RegKey::predef(if h == Hive::Cu { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE })
}

fn is_set(v: &Val) -> bool {
    let Ok(k) = root(v.hive).open_subkey_with_flags(v.path, KEY_READ) else { return false };
    match v.on {
        D(n) => k.get_value::<u32, _>(v.name).map_or(false, |x| x == n),
        S(s) => k.get_value::<String, _>(v.name).map_or(false, |x| x == s),
    }
}

pub fn list() -> Vec<TweakInfo> {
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
            on: t.vals.iter().all(is_set),
        })
        .collect()
}

fn write_cu(v: &Val, target: Option<V>) -> std::io::Result<()> {
    let cu = root(Hive::Cu);
    match target {
        Some(D(n)) => cu.create_subkey(v.path)?.0.set_value(v.name, &n),
        Some(S(s)) => cu.create_subkey(v.path)?.0.set_value(v.name, &s),
        // Ключ, созданный ради значения по умолчанию, убираем целиком (классическое меню).
        None if v.name.is_empty() => match cu.delete_subkey_all(v.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        },
        None => match cu.open_subkey_with_flags(v.path, winreg::enums::KEY_SET_VALUE) {
            Ok(k) => match k.delete_value(v.name) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            },
            Err(_) => Ok(()),
        },
    }
}

fn cmd_line(v: &Val, target: Option<V>) -> String {
    match target {
        Some(D(n)) => format!("reg add \"HKLM\\{}\" /v \"{}\" /t REG_DWORD /d {} /f >nul", v.path, v.name, n),
        Some(S(s)) => format!("reg add \"HKLM\\{}\" /v \"{}\" /t REG_SZ /d \"{}\" /f >nul", v.path, v.name, s),
        None => format!("reg delete \"HKLM\\{}\" /v \"{}\" /f >nul 2>&1", v.path, v.name),
    }
}

/// Применяет изменения: `on` — включить твики, `off` — вернуть как было.
pub fn apply(on: &[String], off: &[String], restore_point: bool) -> Result<(), String> {
    let mut lines = Vec::new();
    let mut errors = 0;
    for (ids, enable) in [(on, true), (off, false)] {
        for t in TWEAKS.iter().filter(|t| ids.iter().any(|i| i == t.id)) {
            for v in t.vals {
                let target = if enable { Some(v.on) } else { v.off };
                if v.hive == Hive::Cu {
                    if write_cu(v, target).is_err() {
                        errors += 1;
                    }
                } else {
                    lines.push(cmd_line(v, target));
                }
            }
            if enable {
                lines.extend(t.stop.iter().map(|s| format!("sc stop {s} >nul 2>&1")));
            }
        }
    }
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
    if errors > 0 {
        return Err(format!("Не удалось изменить {errors} значений реестра"));
    }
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
