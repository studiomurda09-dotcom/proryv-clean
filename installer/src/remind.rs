//! Напоминание об очистке: `uninstall.exe --remind`. Запись в автозагрузке добавляет сама программа,
//! когда человек включил напоминание (src-tauri/src/remind.rs). Здесь только смотрим, не пора ли,
//! спрашиваем и открываем программу. Ничего не удаляем и в фоне не остаёмся.

use std::{
    env, fs,
    os::windows::ffi::OsStrExt,
    path::Path,
    thread::sleep,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Globalization::GetUserDefaultUILanguage,
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONINFORMATION, MB_SETFOREGROUND, MB_YESNO, SW_SHOWNORMAL},
    },
};

const DAY: u64 = 24 * 3600 * 1000;

fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Сколько дней прошло, если пора напомнить. Отсчёт — от последней очистки, прошлого
/// напоминания или включения этой настройки: от того, что было позже.
fn due(data: &Path, now: u64) -> Option<u64> {
    let settings: serde_json::Value = serde_json::from_str(&fs::read_to_string(data.join("settings.json")).ok()?).ok()?;
    let every = settings["remind_days"].as_u64().filter(|&d| d > 0)?;
    let reminded = fs::metadata(data.join("reminded")).and_then(|m| m.modified()).map_or(0, ms);
    let days = now.saturating_sub(last_clean(data).max(reminded)) / DAY;
    (days >= every).then_some(days)
}

fn last_clean(data: &Path) -> u64 {
    let text = fs::read_to_string(data.join("history.jsonl")).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|e| e["kind"] == "clean")
        .filter_map(|e| e["at"].as_u64())
        .max()
        .unwrap_or(0)
}

fn russian(data: &Path) -> bool {
    let settings: Option<serde_json::Value> = fs::read_to_string(data.join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    match settings.as_ref().and_then(|s| s["language"].as_str()) {
        Some("ru") => true,
        Some("en") => false,
        // Как в программе: русский, белорусский, украинский, казахский.
        // SAFETY: функция без аргументов.
        _ => matches!(unsafe { GetUserDefaultUILanguage() } & 0x3ff, 0x19 | 0x23 | 0x22 | 0x3f),
    }
}

pub fn run(app: &Path) {
    let Some(data) = env::var_os("LOCALAPPDATA").map(|l| Path::new(&l).join("ProryvClean")) else { return };
    if !app.exists() || due(&data, ms(SystemTime::now())).is_none() {
        return;
    }
    // Не лезем поперёк загрузки рабочего стола.
    sleep(Duration::from_secs(20));
    // Отмечаем до вопроса: даже если окно оставят висеть, завтра не спросим снова.
    if fs::write(data.join("reminded"), "").is_err() {
        return;
    }
    let text = if russian(&data) {
        "Давно не было очистки. Открыть Proryv Clean и посмотреть, сколько места можно освободить?\n\nСамо ничего не удалится. Отключить напоминание можно в настройках программы."
    } else {
        "It's been a while since the last cleanup. Open Proryv Clean and see how much space can be freed?\n\nNothing is deleted on its own. You can turn this reminder off in the app's settings."
    };
    // SAFETY: строки с нулём на конце живут до конца вызовов.
    unsafe {
        let yes = MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("Proryv Clean").as_ptr(), MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND);
        if yes == IDYES {
            // Через оболочку: программе нужны права администратора, Windows сама спросит.
            ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(app).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminds_only_when_asked_and_only_after_the_term() {
        let d = env::temp_dir().join(format!("pc-setup-remind-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let now = 1_800_000_000_000;
        assert_eq!(due(&d, now), None, "настроек нет");
        fs::write(d.join("settings.json"), r#"{"language":"en"}"#).unwrap();
        assert_eq!(due(&d, now), None, "не включали");
        fs::write(d.join("settings.json"), r#"{"language":"en","remind_days":30}"#).unwrap();
        assert!(!russian(&d));
        let clean = |days: u64| format!("\n{{\"at\":{},\"kind\":\"clean\",\"freed\":1,\"files\":1}}\n{{\"at\":{now},\"kind\":\"bin\",\"freed\":0,\"files\":1}}\n{{\"at\":", now - days * DAY);
        fs::write(d.join("history.jsonl"), clean(29)).unwrap();
        assert_eq!(due(&d, now), None);
        fs::write(d.join("history.jsonl"), clean(31)).unwrap();
        assert_eq!(due(&d, now), Some(31));
        // Напомнили недавно — следующий раз через такой же срок.
        let f = fs::File::create(d.join("reminded")).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_millis(now - 2 * DAY)).unwrap();
        drop(f);
        assert_eq!(due(&d, now), None);
        assert_eq!(due(&d, now + 28 * DAY), Some(28 + 2));
        fs::remove_dir_all(&d).unwrap();
    }
}
