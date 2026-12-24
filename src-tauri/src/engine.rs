//! Сканирование и очистка. Удаляем пофайлово, чтобы защищённые и свежие файлы
//! оставались на месте, по ссылкам (symlink / junction) никогда не ходим.

use crate::{
    categories::{Category, RECYCLE},
    protect::Settings,
    quarantine::Session,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::{Duration, SystemTime},
};
use walkdir::{DirEntry, WalkDir};

#[derive(Serialize, Clone)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub files: u64,
    pub bytes: u64,
}

/// Идущее сканирование или очистка: счётчики для полосы прогресса и просьба остановиться.
/// Останавливаемся только между файлами — начатый файл всегда доводим до конца.
#[derive(Default)]
pub struct Job {
    stop: AtomicBool,
    files: AtomicU64,
    bytes: AtomicU64,
    done: AtomicUsize,
}

static CURRENT: Mutex<Option<Arc<Job>>> = Mutex::new(None);
pub const STOPPED: &str = "Остановлено";

struct Running;
impl Drop for Running {
    fn drop(&mut self) {
        *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub fn cancel() {
    if let Some(j) = &*CURRENT.lock().unwrap_or_else(|e| e.into_inner()) {
        j.stop.store(true, Relaxed);
    }
}

impl Job {
    fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
    fn count(&self, bytes: u64) {
        self.files.fetch_add(1, Relaxed);
        self.bytes.fetch_add(bytes, Relaxed);
    }
    fn progress(&self, total: usize) -> Progress {
        Progress { done: self.done.load(Relaxed), total, files: self.files.load(Relaxed), bytes: self.bytes.load(Relaxed) }
    }
}

/// Все категории параллельно. Второй результат — остановили ли работу на полпути.
pub fn run<T: Send>(cats: &[Category], progress: impl Fn(Progress) + Sync, f: impl Fn(&Category, &Job) -> T + Sync) -> Result<(Vec<T>, bool), String> {
    let job = Arc::new(Job::default());
    {
        let mut cur = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        if cur.is_some() {
            return Err("Подождите, идёт другая проверка".into());
        }
        *cur = Some(job.clone());
    }
    let _running = Running;
    let finished = AtomicBool::new(false);
    let parts = std::thread::scope(|s| {
        let (job, f) = (&*job, &f);
        let hs: Vec<_> = cats
            .iter()
            .map(|c| {
                s.spawn(move || {
                    let r = f(c, job);
                    job.done.fetch_add(1, Relaxed);
                    r
                })
            })
            .collect();
        s.spawn(|| {
            while !finished.load(Relaxed) {
                progress(job.progress(cats.len()));
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let out = hs.into_iter().filter_map(|h| h.join().ok()).collect();
        finished.store(true, Relaxed);
        out
    });
    progress(job.progress(cats.len()));
    Ok((parts, job.stopped()))
}

#[derive(Serialize, Default)]
pub struct ScanResult {
    pub id: String,
    pub bytes: u64,
    pub files: u64,
    pub protected: u64,
    pub protected_examples: Vec<String>,
    pub recent: u64,
}

impl ScanResult {
    fn merge(&mut self, o: ScanResult) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.protected += o.protected;
        self.recent += o.recent;
        for e in o.protected_examples {
            if self.protected_examples.len() < 4 {
                self.protected_examples.push(e);
            }
        }
    }
}

#[derive(Serialize, Default)]
pub struct CleanReport {
    /// Реально освобождено на диске.
    pub freed: u64,
    /// Перенесено в карантин: место освободится, когда карантин очистится.
    pub quarantined: u64,
    pub files: u64,
    pub failed: u64,
    /// Остановили на полпути: остальные файлы не тронуты.
    pub stopped: bool,
}

impl CleanReport {
    pub fn merge(&mut self, o: CleanReport) {
        self.freed += o.freed;
        self.quarantined += o.quarantined;
        self.files += o.files;
        self.failed += o.failed;
    }
}

enum Verdict {
    Take(u64),
    Protected,
    Recent,
    Skip,
}

fn too_young(meta: &fs::Metadata, min_age: Duration, now: SystemTime) -> bool {
    meta.modified().is_ok_and(|m| now.duration_since(m).unwrap_or_default() < min_age)
}

fn judge(e: &DirEntry, cat: &Category, s: &Settings, now: SystemTime) -> Verdict {
    // Для ссылок file_type() — symlink, а не file: такие записи пропускаем.
    if !e.file_type().is_file() || cat.only.is_some_and(|ok| !ok(e.path())) {
        return Verdict::Skip;
    }
    if s.is_protected(e.path()) {
        return Verdict::Protected;
    }
    let Ok(meta) = e.metadata() else { return Verdict::Skip };
    if too_young(&meta, Duration::from_secs(cat.min_age_hours * 3600), now) {
        return Verdict::Recent;
    }
    Verdict::Take(meta.len())
}

fn entries(root: &Path) -> impl Iterator<Item = DirEntry> {
    WalkDir::new(root).follow_links(false).into_iter().filter_map(Result::ok)
}

/// Каждую папку категории обходим в своём потоке: у браузеров их десятки.
fn per_root<T: Send>(cat: &Category, f: impl Fn(&Path) -> T + Sync) -> Vec<T> {
    let roots = cat.existing_paths();
    std::thread::scope(|sc| {
        let f = &f;
        let hs: Vec<_> = roots.iter().map(|r| sc.spawn(move || f(r))).collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

pub fn scan_category(cat: &Category, s: &Settings, job: &Job) -> ScanResult {
    let mut r = ScanResult { id: cat.id.into(), ..Default::default() };
    if cat.id == RECYCLE {
        let (bytes, files) = recycle::query();
        r.bytes = bytes;
        r.files = files;
        return r;
    }
    let now = SystemTime::now();
    for part in per_root(cat, |root| {
        let mut r = ScanResult::default();
        for e in entries(root).take_while(|_| !job.stopped()) {
            match judge(&e, cat, s, now) {
                Verdict::Take(n) => {
                    job.count(n);
                    r.bytes += n;
                    r.files += 1;
                }
                Verdict::Protected => {
                    r.protected += 1;
                    if r.protected_examples.len() < 4 {
                        r.protected_examples.push(e.file_name().to_string_lossy().into());
                    }
                }
                Verdict::Recent => r.recent += 1,
                Verdict::Skip => {}
            }
        }
        r
    }) {
        r.merge(part);
    }
    r
}

pub fn force_remove(path: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        let mut perm = meta.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(path, perm);
        }
    }
    fs::remove_file(path)
}

/// Удаляет файл, только если его никто не держит: не качается и не запущен. Открываем без общего
/// доступа и удаляем через тот же дескриптор, поэтому между проверкой и удалением никто не вклинится.
fn remove_idle(path: &Path) -> io::Result<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO};
    const READ_WRITE_DELETE: u32 = 0x8000_0000 | 0x4000_0000 | 0x0001_0000;
    let f = fs::OpenOptions::new().access_mode(READ_WRITE_DELETE).share_mode(0).open(path)?;
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: дескриптор открыт с правом DELETE, структура и её размер верные.
    let ok = unsafe {
        SetFileInformationByHandle(f.as_raw_handle() as _, FileDispositionInfo, (&raw const info).cast(), size_of::<FILE_DISPOSITION_INFO>() as u32)
    };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

pub fn clean_category(cat: &Category, s: &Settings, session: Option<&Mutex<Session>>, job: &Job) -> CleanReport {
    if job.stopped() {
        return CleanReport::default();
    }
    if cat.id == RECYCLE {
        let (bytes, files) = recycle::query();
        return match recycle::empty() {
            true => CleanReport { freed: bytes, files, ..Default::default() },
            false => CleanReport { failed: files.max(1), ..Default::default() },
        };
    }
    let session = session.filter(|_| cat.quarantine);
    let now = SystemTime::now();
    let min_age = Duration::from_secs(cat.min_age_hours * 3600);
    let mut rep = CleanReport::default();
    for part in per_root(cat, |root| {
        let mut rep = CleanReport::default();
        // Папки, которые и до очистки были старыми: только их и убираем, если опустеют.
        // Свежую пустую папку может прямо сейчас использовать установщик.
        let mut old_dirs: HashSet<PathBuf> = HashSet::new();
        for e in entries(root).take_while(|_| !job.stopped()) {
            if e.depth() > 0 && e.file_type().is_dir() {
                if e.metadata().is_ok_and(|m| !too_young(&m, min_age, now)) {
                    old_dirs.insert(e.path().to_path_buf());
                }
                continue;
            }
            let Verdict::Take(n) = judge(&e, cat, s, now) else { continue };
            let res = match session {
                Some(q) => q.lock().unwrap_or_else(|e| e.into_inner()).stash(e.path(), n),
                None if cat.only.is_some() => remove_idle(e.path()),
                None => force_remove(e.path()),
            };
            job.count(n);
            match res {
                Ok(_) if session.is_some() => {
                    rep.quarantined += n;
                    rep.files += 1;
                }
                Ok(_) => {
                    rep.freed += n;
                    rep.files += 1;
                }
                Err(_) => rep.failed += 1,
            }
        }
        if job.stopped() || cat.only.is_some() {
            return rep;
        }
        // Убираем опустевшие папки (сам корень категории оставляем).
        for e in WalkDir::new(root).min_depth(1).contents_first(true).follow_links(false).into_iter().flatten() {
            if e.file_type().is_dir() && old_dirs.contains(e.path()) {
                let _ = fs::remove_dir(e.path());
            }
        }
        rep
    }) {
        rep.merge(part);
    }
    rep
}

/// Корзина всех дисков через оболочку Windows.
mod recycle {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHQUERYRBINFO,
    };

    /// (байт, объектов)
    pub fn query() -> (u64, u64) {
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
        // SAFETY: пустой путь — все диски; структура с верным cbSize.
        let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
        if hr < 0 {
            return (0, 0);
        }
        (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
    }

    pub fn empty() -> bool {
        if query().1 == 0 {
            return true;
        }
        // SAFETY: без окна, все диски, без вопросов и звука.
        let hr = unsafe {
            SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)
        };
        hr >= 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(root: &Path, min_age_hours: u64) -> Category {
        Category {
            id: "t",
            name: "",
            group: "",
            desc: "",
            default_on: true,
            min_age_hours,
            quarantine: false,
            only: None,
            paths: vec![root.to_path_buf()],
        }
    }

    #[test]
    fn fresh_empty_folders_survive_old_emptied_folders_go() {
        let d = std::env::temp_dir().join(format!("pc-engine-{}", std::process::id()));
        fs::create_dir_all(d.join("busy")).unwrap();
        fs::write(d.join("a.tmp"), b"x").unwrap();
        fs::write(d.join("keep.blend"), b"x").unwrap();
        // Минимальный возраст 0: всё «старое», кроме того, что защищено.
        let rep = clean_category(&cat(&d, 0), &Settings::default(), None, &Job::default());
        assert_eq!(rep.files, 1);
        assert_eq!(rep.freed, 1);
        assert!(d.join("keep.blend").exists());
        assert!(!d.join("busy").exists(), "старая пустая папка убрана");

        // С возрастом в сутки только что созданная папка остаётся.
        fs::create_dir_all(d.join("fresh")).unwrap();
        clean_category(&cat(&d, 24), &Settings::default(), None, &Job::default());
        assert!(d.join("fresh").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn stop_keeps_remaining_files() {
        let d = std::env::temp_dir().join(format!("pc-stop-{}", std::process::id()));
        fs::create_dir_all(d.join("old")).unwrap();
        for i in 0..50 {
            fs::write(d.join(format!("{i}.tmp")), b"xx").unwrap();
        }
        let left = || fs::read_dir(&d).unwrap().filter(|e| e.as_ref().unwrap().path().is_file()).count();
        let c = [cat(&d, 0)];
        let s = Settings::default();

        // Остановка до начала: не тронуто ничего, даже пустые папки.
        let job = Job { stop: AtomicBool::new(true), ..Default::default() };
        assert_eq!(clean_category(&c[0], &s, None, &job).files, 0);
        assert_eq!(scan_category(&c[0], &s, &job).files, 0);
        assert_eq!(left(), 50);
        assert!(d.join("old").exists());

        // Полный проход через общий запуск: счётчики сходятся, вторая работа параллельно не стартует.
        let last = Mutex::new((0, 0));
        let (parts, stopped) = run(&c, |p| *last.lock().unwrap() = (p.files, p.bytes), |c, j| {
            assert!(run(&[], |_| (), |_, _| ()).is_err());
            clean_category(c, &s, None, j)
        })
        .unwrap();
        assert!(!stopped);
        assert_eq!((parts[0].files, *last.lock().unwrap()), (50, (50, 100)));
        // Просьба остановиться относится только к текущей работе.
        cancel();
        let (_, stopped) = run(&c, |_| (), |_, _| ()).unwrap();
        assert!(!stopped);
        let (_, stopped) = run(&c, |_| (), |_, _| cancel()).unwrap();
        assert!(stopped);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn launcher_installers_in_use_stay() {
        let d = std::env::temp_dir().join(format!("pc-launcher-{}", std::process::id())).join("downloads");
        fs::create_dir_all(d.join("sub")).unwrap();
        let ping = std::env::var("SystemRoot").unwrap() + r"\System32\PING.EXE";
        for n in ["ProryvClean-Setup-0.1.0.exe", "ProryvClean-Setup-0.2.0.exe", "sub/ProryvClean-Setup-0.3.0.exe", "game.exe", "Proryv_0.4.6_x64-setup.zip"] {
            fs::write(d.join(n), b"x").unwrap();
        }
        fs::copy(&ping, d.join("Proryv_0.4.6_x64-setup.exe")).unwrap();
        // Копия сохраняет старую дату оригинала, а нам нужен свежий файл.
        fs::OpenOptions::new().write(true).open(d.join("Proryv_0.4.6_x64-setup.exe")).unwrap().set_modified(SystemTime::now()).unwrap();
        // Один установщик запущен, другой «качается»: файл открыт на запись, как у лаунчера.
        let mut running = std::process::Command::new(d.join("Proryv_0.4.6_x64-setup.exe")).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let loading = fs::OpenOptions::new().write(true).open(d.join("ProryvClean-Setup-0.2.0.exe")).unwrap();

        let c = Category { only: Some(crate::categories::is_launcher_installer), ..cat(&d, 0) };
        let rep = clean_category(&c, &Settings::default(), None, &Job::default());
        let _ = running.kill();
        let _ = running.wait();
        drop(loading);
        assert_eq!((rep.files, rep.failed), (1, 2));
        assert!(!d.join("ProryvClean-Setup-0.1.0.exe").exists());
        for n in ["ProryvClean-Setup-0.2.0.exe", "Proryv_0.4.6_x64-setup.exe", "sub/ProryvClean-Setup-0.3.0.exe", "game.exe", "Proryv_0.4.6_x64-setup.zip"] {
            assert!(d.join(n).exists(), "{n}");
        }
        // Свежескачанный не трогаем вообще.
        assert_eq!(scan_category(&Category { min_age_hours: 24, ..c }, &Settings::default(), &Job::default()).files, 0);
        fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
}
