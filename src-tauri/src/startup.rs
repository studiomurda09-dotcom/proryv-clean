//! Автозагрузка текущего пользователя: HKCU\…\Run и папка «Автозагрузка».
//! Саму запись и её команду не меняем никогда. Выключение — только отметка в
//! Explorer\StartupApproved, как у Диспетчера задач: 02… — включено, 03… — выключено.
//! Формат не документирован, поэтому всё остальное считаем незнакомым и не трогаем.
//! HKLM, службы и задачи Планировщика сюда не входят.

use serde::Serialize;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use winreg::{
    enums::{HKEY_CURRENT_USER, REG_BINARY},
    RegKey, RegValue,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Serialize, Clone, Debug)]
pub struct Item {
    /// "run:<имя значения>" или "folder:<имя файла>"
    pub id: String,
    pub name: String,
    /// "run" | "folder"
    pub source: &'static str,
    pub command: String,
    /// "on" | "off" | "unknown"
    pub state: &'static str,
    /// Файла программы точно нет (ставим, только если путь разобран однозначно).
    pub missing: bool,
}

/// Где искать. В тестах — отдельная тестовая ветка реестра и временная папка.
struct Place {
    run: String,
    approved: String,
    folder: Option<PathBuf>,
}

impl Place {
    fn real() -> Self {
        let folder = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\Startup"));
        Place { run: RUN.into(), approved: APPROVED.into(), folder }
    }
}

fn cu() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}

/// Отметки нет — Windows запускает программу. Понимаем только 12 байт вида 02 00 00 00 … и 03 00 00 00 ….
fn state_of(mark: Option<&RegValue>) -> &'static str {
    let Some(v) = mark else { return "on" };
    let b = &v.bytes;
    if v.vtype != REG_BINARY || b.len() != 12 || b[1..4] != [0, 0, 0] {
        return "unknown";
    }
    match b[0] {
        2 => "on",
        3 => "off",
        _ => "unknown",
    }
}

fn mark(on: bool) -> RegValue {
    let mut b = vec![0u8; 12];
    if on {
        b[0] = 2;
    } else {
        b[0] = 3;
        // Как Диспетчер задач: когда выключили (FILETIME).
        let ft = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_nanos() / 100) as u64 + 116_444_736_000_000_000).unwrap_or(0);
        b[4..].copy_from_slice(&ft.to_le_bytes());
    }
    RegValue { bytes: b, vtype: REG_BINARY }
}

fn read_mark(approved: &str, sub: &str, name: &str) -> Option<RegValue> {
    cu().open_subkey(format!(r"{approved}\{sub}")).ok()?.get_raw_value(name).ok()
}

/// Раскрывает %ПЕРЕМЕННЫЕ%. Незнакомая переменная — путь не разобран.
fn expand(s: &str) -> Option<String> {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let j = after.find('%')?;
        out.push_str(&std::env::var(&after[..j]).ok()?);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Путь к программе из команды — только если он однозначен: в кавычках или команда без пробелов,
/// и путь полный. `C:\Program Files\x.exe -a` без кавычек не разбираем.
fn exe_path(cmd: &str) -> Option<PathBuf> {
    let cmd = cmd.trim();
    let raw = match cmd.strip_prefix('"') {
        Some(rest) => &rest[..rest.find('"')?],
        None if !cmd.contains(' ') => cmd,
        None => return None,
    };
    let p = PathBuf::from(expand(raw)?);
    p.is_absolute().then_some(p)
}

fn is_missing(cmd: &str) -> bool {
    exe_path(cmd).is_some_and(|p| matches!(fs::metadata(p), Err(e) if e.kind() == ErrorKind::NotFound))
}

fn list_in(p: &Place) -> Vec<Item> {
    let mut out = Vec::new();
    if let Ok(k) = cu().open_subkey(&p.run) {
        for (name, _) in k.enum_values().flatten() {
            let Ok(cmd) = k.get_value::<String, _>(&name) else { continue };
            if name.is_empty() {
                continue;
            }
            let state = state_of(read_mark(&p.approved, "Run", &name).as_ref());
            out.push(Item { id: format!("run:{name}"), missing: is_missing(&cmd), name, source: "run", command: cmd, state });
        }
    }
    if let Some(Ok(dir)) = p.folder.as_ref().map(fs::read_dir) {
        for e in dir.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if file.eq_ignore_ascii_case("desktop.ini") || !e.path().is_file() {
                continue;
            }
            // Куда ведёт ярлык, без разбора .lnk не знаем — «файл не найден» для них не ставим.
            let name = Path::new(&file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| file.clone());
            let state = state_of(read_mark(&p.approved, "StartupFolder", &file).as_ref());
            out.push(Item { id: format!("folder:{file}"), name, source: "folder", command: e.path().display().to_string(), state, missing: false });
        }
    }
    out.sort_by_key(|i| i.name.to_lowercase());
    out
}

fn set_in(p: &Place, id: &str, on: bool) -> Result<(), String> {
    let item = list_in(p).into_iter().find(|i| i.id == id).ok_or("Этой записи в автозагрузке уже нет")?;
    if item.state == "unknown" {
        return Err("Windows хранит состояние этой записи в незнакомом виде — не трогаем".into());
    }
    let (sub, name) = match id.split_once(':') {
        Some(("run", n)) => ("Run", n),
        Some(("folder", n)) => ("StartupFolder", n),
        _ => return Err("Неизвестная запись".into()),
    };
    let (k, _) = cu().create_subkey(format!(r"{}\{sub}", p.approved)).map_err(|e| e.to_string())?;
    k.set_raw_value(name, &mark(on)).map_err(|e| e.to_string())
}

pub fn list() -> Vec<Item> {
    list_in(&Place::real())
}

pub fn set(id: &str, on: bool) -> Result<(), String> {
    set_in(&Place::real(), id, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin(b: &[u8]) -> RegValue {
        RegValue { bytes: b.to_vec(), vtype: REG_BINARY }
    }

    #[test]
    fn marks() {
        assert_eq!(state_of(None), "on");
        assert_eq!(state_of(Some(&bin(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]))), "on");
        assert_eq!(state_of(Some(&bin(&[3, 0, 0, 0, 0x6f, 0x89, 0xd7, 0xb7, 0x55, 0x39, 0xdc, 1]))), "off");
        assert_eq!(state_of(Some(&bin(&[6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]))), "unknown");
        assert_eq!(state_of(Some(&bin(&[2, 0, 0]))), "unknown");
        assert_eq!(state_of(Some(&bin(&[2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]))), "unknown");
        assert_eq!(state_of(Some(&mark(true))), "on");
        assert_eq!(state_of(Some(&mark(false))), "off");
    }

    #[test]
    fn paths_only_when_unambiguous() {
        assert_eq!(exe_path(r#""C:\Program Files\App\app.exe" --tray"#), Some(PathBuf::from(r"C:\Program Files\App\app.exe")));
        assert_eq!(exe_path(r"C:\Tools\app.exe"), Some(PathBuf::from(r"C:\Tools\app.exe")));
        assert_eq!(exe_path(r"C:\Program Files\App\app.exe --tray"), None);
        assert_eq!(exe_path("app.exe"), None);
        assert_eq!(exe_path(r"%НЕТ_ТАКОЙ_ПЕРЕМЕННОЙ_PROTEST%\app.exe"), None);
        let windir = std::env::var("WINDIR").unwrap();
        assert_eq!(exe_path(r#""%WINDIR%\notepad.exe""#), Some(PathBuf::from(format!(r"{windir}\notepad.exe"))));
        assert!(is_missing(r#""C:\Нет такой папки PROTEST\app.exe" -x"#));
        assert!(!is_missing(r"C:\Нет такой папки PROTEST\app.exe -x"));
    }

    /// Свой подраздел теста удаляется даже если тест упал. Родитель — только если пуст
    /// (delete_subkey без «all» Windows не даст удалить раздел с содержимым).
    struct TestKey(String);
    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = cu().delete_subkey_all(&self.0);
            let _ = cu().delete_subkey(r"Software\ProryvCleanTest");
        }
    }

    #[test]
    fn toggles_only_the_mark_and_restores_it() {
        let base = TestKey(format!(r"Software\ProryvCleanTest\startup-{}", std::process::id()));
        let dir = std::env::temp_dir().join(format!("proryv-clean-startup-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Помощник.lnk"), b"x").unwrap();
        let p = Place { run: format!(r"{}\Run", base.0), approved: format!(r"{}\Approved", base.0), folder: Some(dir.clone()) };

        let (run, _) = cu().create_subkey(&p.run).unwrap();
        let app_cmd = r#""C:\Нет такой папки PROTEST\app.exe" --tray"#;
        run.set_value("App", &app_cmd).unwrap();
        run.set_value("Odd", &"x.exe").unwrap();
        let (ap, _) = cu().create_subkey(format!(r"{}\Run", p.approved)).unwrap();
        let original = vec![2u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        ap.set_raw_value("App", &bin(&original)).unwrap();
        ap.set_raw_value("Odd", &bin(&[9, 9])).unwrap();

        let items = list_in(&p);
        let get = |items: &[Item], id: &str| items.iter().find(|i| i.id == id).cloned().unwrap();
        assert_eq!(get(&items, "run:App").state, "on");
        assert!(get(&items, "run:App").missing);
        assert_eq!(get(&items, "run:Odd").state, "unknown");
        assert!(!get(&items, "run:Odd").missing);
        let lnk = get(&items, "folder:Помощник.lnk");
        assert_eq!((lnk.name.as_str(), lnk.state, lnk.missing), ("Помощник", "on", false));

        // Выключили и включили — отметка как была, команда не тронута.
        set_in(&p, "run:App", false).unwrap();
        assert_eq!(get(&list_in(&p), "run:App").state, "off");
        set_in(&p, "run:App", true).unwrap();
        assert_eq!(ap.get_raw_value("App").unwrap().bytes, original);
        assert_eq!(run.get_value::<String, _>("App").unwrap(), app_cmd);

        // Ярлык: отметки не было; выключили, включили — снова «on», сам файл на месте.
        set_in(&p, "folder:Помощник.lnk", false).unwrap();
        assert_eq!(get(&list_in(&p), "folder:Помощник.lnk").state, "off");
        set_in(&p, "folder:Помощник.lnk", true).unwrap();
        assert_eq!(get(&list_in(&p), "folder:Помощник.lnk").state, "on");
        assert!(dir.join("Помощник.lnk").is_file());

        // Незнакомую отметку не переключаем и не портим.
        assert!(set_in(&p, "run:Odd", false).is_err());
        assert_eq!(ap.get_raw_value("Odd").unwrap().bytes, vec![9, 9]);
        assert!(set_in(&p, "run:Нет", false).is_err());

        let _ = fs::remove_dir_all(dir);
    }
}
