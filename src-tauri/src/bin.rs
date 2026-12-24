//! Удаление в Корзину Windows. Безвозвратно здесь не удаляется ничего: если Корзины на диске нет
//! или файл в неё не помещается, он остаётся на месте, а вызвавший получает причину.

use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
};
use windows::Win32::{
    System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
    UI::Shell::{
        FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
        SHCreateItemFromParsingName, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NO_CONNECTED_ELEMENTS, FOF_NO_UI,
        TSF_DELETE_RECYCLE_IF_POSSIBLE,
    },
};
use windows_core::{implement, Ref, Result as Res, HRESULT, HSTRING, PCWSTR};
use windows_sys::Win32::{
    Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW},
    UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO},
};
use winreg::{
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
    RegKey,
};

pub const NO_BIN: &str = "На этом диске нет Корзины";
pub const NO_ROOM: &str = "Не помещается в Корзину: очистите её или увеличьте размер в её свойствах";
const BUSY: &str = "Занят другой программой или нет прав";

/// Сколько ещё байт примет Корзина диска (`root` — вида `D:\`), ничего не вытесняя.
/// Когда Корзина переполнена, Windows молча стирает из неё самое старое, поэтому лишнего не кладём.
pub fn room(root: &str) -> Result<u64, String> {
    let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
    // SAFETY: строка с нулём на конце, функция только читает.
    if unsafe { GetDriveTypeW(w.as_ptr()) } != 3 {
        return Err(NO_BIN.into()); // Корзина бывает только на обычных дисках, не на флешках и не в сети.
    }
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let off = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .iter()
        .any(|&h| RegKey::predef(h).open_subkey(POLICY).and_then(|k| k.get_value::<u32, _>("NoRecycleFiles")).is_ok_and(|v| v != 0));
    let volume = volume_guid(&w).and_then(|g| {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{g}"))
            .ok()
    });
    let num = |name: &str| volume.as_ref().and_then(|k| k.get_value::<u32, _>(name).ok());
    if off || num("NukeOnDelete").is_some_and(|v| v != 0) {
        return Err(NO_BIN.into());
    }
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: указатели на свои переменные.
    unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) };
    // Настройки у диска появляются после первого удаления; до этого — размер по умолчанию.
    let max = num("MaxCapacity").map_or_else(|| default_capacity(total), |mb| (mb as u64) << 20);
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
    // SAFETY: структура с верным cbSize. Ошибка — Корзины ещё нет, значит, она пуста.
    unsafe { SHQueryRecycleBinW(w.as_ptr(), &mut info) };
    Ok(max.saturating_sub(info.i64Size.max(0) as u64))
}

/// Как считает Windows: 10% от первых 40 ГБ и 5% от остального.
fn default_capacity(total: u64) -> u64 {
    let first = total.min(40 << 30);
    first / 10 + (total - first) / 20
}

/// `{…}` из `\\?\Volume{…}\`
fn volume_guid(root: &[u16]) -> Option<String> {
    let mut buf = [0u16; 64];
    // SAFETY: длина буфера передана верно.
    if unsafe { GetVolumeNameForVolumeMountPointW(root.as_ptr(), buf.as_mut_ptr(), 64) } == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf);
    Some(s[s.find('{')?..=s.find('}')?].to_string())
}

#[derive(Default)]
struct Outcome {
    /// Windows собиралась удалить мимо Корзины — мы запретили.
    refused: Cell<bool>,
    done: Cell<bool>,
    recycled: Cell<bool>,
}

#[implement(IFileOperationProgressSink)]
struct Sink(Rc<Outcome>);

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Res<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
            return Ok(());
        }
        self.0.refused.set(true);
        Err(HRESULT(0x8000_4004_u32 as i32).into()) // E_ABORT
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, hr: HRESULT, new: Ref<IShellItem>) -> Res<()> {
        self.0.done.set(hr.is_ok());
        self.0.recycled.set(new.is_some());
        Ok(())
    }
    fn StartOperations(&self) -> Res<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Res<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Res<()> { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Res<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Res<()> { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Res<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Res<()> { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> Res<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Res<()> { Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<IShellItem>) -> Res<()> { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Res<()> { Ok(()) }
    fn ResetTimer(&self) -> Res<()> { Ok(()) }
    fn PauseTimer(&self) -> Res<()> { Ok(()) }
    fn ResumeTimer(&self) -> Res<()> { Ok(()) }
}

/// Переносит один файл в Корзину.
pub fn send(path: &Path) -> Result<(), String> {
    let path = path.to_path_buf();
    // Свой поток: оболочке нужен COM в однопоточном режиме, а потоки пула общие.
    std::thread::spawn(move || {
        // SAFETY: инициализация и завершение COM в одном потоке, все объекты живут внутри perform.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().map_err(|e| e.to_string())?;
            let r = perform(&path);
            CoUninitialize();
            r
        }
    })
    .join()
    .unwrap_or_else(|_| Err(BUSY.into()))
}

unsafe fn perform(path: &Path) -> Result<(), String> {
    let out = Rc::new(Outcome::default());
    let run = || -> Res<()> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // Без NO_CONNECTED_ELEMENTS вместе с page.html ушла бы и папка page_files.
            op.SetOperationFlags(FOF_NO_UI | FOF_ALLOWUNDO | FOF_NO_CONNECTED_ELEMENTS | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE)?;
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let sink: IFileOperationProgressSink = Sink(out.clone()).into();
            op.DeleteItem(&item, &sink)?;
            op.PerformOperations()
        }
    };
    let res = run();
    match (out.refused.get(), out.done.get(), out.recycled.get()) {
        (true, ..) => Err(NO_ROOM.into()),
        (_, true, true) => Ok(()),
        (_, true, false) => Err("Windows удалила файл мимо Корзины".into()),
        _ => Err(res.err().filter(|e| e.code().0 as u32 == 0x8007_0002).map_or(BUSY, |_| "Файла уже нет").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_size_like_windows() {
        assert_eq!(default_capacity(40 << 30), 4 << 30);
        assert_eq!(default_capacity(240 << 30), 14 << 30);
    }

    #[test]
    fn no_bin_on_missing_drive() {
        let free = (b'A'..=b'Z').map(|c| format!("{}:\\", c as char)).find(|r| !Path::new(r).exists()).unwrap();
        assert_eq!(room(&free), Err(NO_BIN.into()));
    }

    /// Настоящая Корзина: кладёт свой маленький файл и сразу убирает его оттуда.
    /// cargo test live_bin -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_bin() {
        let d = std::env::temp_dir().join(format!("pc-bin-{}", std::process::id()));
        std::fs::create_dir_all(d.join("page_files")).unwrap();
        let mark = format!("proryv-clean-test-{}", std::process::id());
        for n in ["page.html", "busy.txt"] {
            std::fs::write(d.join(n), &mark).unwrap();
        }
        let before = room("C:\\").unwrap();
        assert!(before > 1 << 20, "Корзина почти полна — не рискуем вытеснить чужое");
        println!("свободно в Корзине C: {} МБ", before >> 20);
        send(&d.join("page.html")).unwrap();
        assert!(!d.join("page.html").exists());
        assert!(d.join("page_files").exists(), "связанная папка осталась");
        assert!(room("C:\\").unwrap() < before);
        // Занятый файл остаётся на месте.
        let lock = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0).open(d.join("busy.txt")).unwrap();
        println!("занятый: {:?}", send(&d.join("busy.txt")).unwrap_err());
        drop(lock);
        assert!(d.join("busy.txt").exists());
        println!("нет файла: {:?}", send(&d.join("nope")).unwrap_err());
        // Убираем из Корзины только свой файл — по содержимому.
        let mut found = 0;
        for e in std::fs::read_dir(r"C:\$Recycle.Bin").unwrap().flatten().flat_map(|s| std::fs::read_dir(s.path()).into_iter().flatten().flatten()) {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("$R") && name.ends_with(".html") && std::fs::read_to_string(e.path()).is_ok_and(|t| t == mark) {
                std::fs::remove_file(e.path()).unwrap();
                let _ = std::fs::remove_file(e.path().with_file_name(name.replacen("$R", "$I", 1)));
                found += 1;
            }
        }
        assert_eq!(found, 1, "файл лежал в Корзине");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
