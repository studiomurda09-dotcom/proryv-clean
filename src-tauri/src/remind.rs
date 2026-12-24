//! Напоминание об очистке. Программа не висит в фоне: при входе в Windows на долю секунды
//! запускается `uninstall.exe --remind` (он без запроса UAC, см. installer/src/remind.rs),
//! смотрит, не пора ли, и закрывается. Сам он ничего не удаляет.

use crate::protect::data_dir;
use std::{fs, path::Path};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Это же имя знает установщик: он убирает запись при удалении программы.
const NAME: &str = "ProryvCleanReminder";

pub fn set(days: u64) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    set_in(&RegKey::predef(HKEY_CURRENT_USER), RUN, APPROVED, &exe.with_file_name("uninstall.exe"), &data_dir(), days)
}

fn set_in(cu: &RegKey, run: &str, approved: &str, helper: &Path, data: &Path, days: u64) -> Result<(), String> {
    let err = |e: std::io::Error| e.to_string();
    let gone = |r: std::io::Result<()>| match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    };
    let (key, _) = cu.create_subkey(run).map_err(err)?;
    if days == 0 {
        return gone(key.delete_value(NAME));
    }
    if !helper.is_file() {
        return Err("Напоминание работает только в установленной программе".into());
    }
    // Отсчёт — от включения, а не от последней очистки: иначе напомнило бы сразу.
    fs::create_dir_all(data).map_err(err)?;
    fs::write(data.join("reminded"), "").map_err(err)?;
    key.set_value(NAME, &format!("\"{}\" --remind", helper.display())).map_err(err)?;
    // Раньше запись могли выключить в автозагрузке — включаем вместе с настройкой.
    match cu.open_subkey_with_flags(approved, winreg::enums::KEY_SET_VALUE) {
        Ok(k) => gone(k.delete_value(NAME)),
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_appears_and_goes() {
        let base = format!(r"Software\ProryvCleanTest-remind-{}", std::process::id());
        let cu = RegKey::predef(HKEY_CURRENT_USER);
        let (run, ap) = (format!(r"{base}\Run"), format!(r"{base}\Approved"));
        let d = std::env::temp_dir().join(format!("pc-remind-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let helper = d.join("uninstall.exe");
        let value = || cu.open_subkey(&run).unwrap().get_value::<String, _>(NAME).ok();

        assert!(set_in(&cu, &run, &ap, &helper, &d, 30).is_err(), "без установленной программы некому напоминать");
        assert_eq!(value(), None);
        fs::write(&helper, b"x").unwrap();
        cu.create_subkey(&ap).unwrap().0.set_value(NAME, &3u32).unwrap();
        set_in(&cu, &run, &ap, &helper, &d, 30).unwrap();
        assert_eq!(value().unwrap(), format!("\"{}\" --remind", helper.display()));
        assert!(cu.open_subkey(&ap).unwrap().get_raw_value(NAME).is_err());
        assert!(d.join("reminded").exists());
        set_in(&cu, &run, &ap, &helper, &d, 0).unwrap();
        set_in(&cu, &run, &ap, &helper, &d, 0).unwrap();
        assert_eq!(value(), None);

        cu.delete_subkey_all(&base).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }
}
