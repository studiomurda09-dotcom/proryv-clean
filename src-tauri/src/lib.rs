mod categories;
mod engine;
mod protect;
mod quarantine;
mod space;
mod startup;
mod tweaks;
mod updater;

use engine::{CleanReport, Progress, ScanResult};
use protect::Settings;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter};

#[tauri::command]
fn get_categories() -> Vec<categories::CatInfo> {
    categories::all().iter().map(|c| c.info()).collect()
}

#[tauri::command]
async fn scan(app: AppHandle) -> Result<Vec<ScanResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = Settings::load();
        let cats = categories::all();
        let total = cats.len();
        let done = AtomicUsize::new(0);
        // Категории сканируются параллельно.
        std::thread::scope(|s| {
            let handles: Vec<_> = cats
                .iter()
                .map(|c| {
                    let (app, settings, done) = (&app, &settings, &done);
                    s.spawn(move || {
                        let r = engine::scan_category(c, settings);
                        let n = done.fetch_add(1, Ordering::SeqCst) + 1;
                        let _ = app.emit("scan-progress", Progress { id: c.id.into(), done: n, total });
                        r
                    })
                })
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn clean(app: AppHandle, ids: Vec<String>) -> Result<CleanReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = Settings::load();
        let cats: Vec<_> = categories::all().into_iter().filter(|c| ids.iter().any(|i| i == c.id)).collect();
        let session = settings.quarantine.then(|| std::sync::Mutex::new(quarantine::Session::new()));
        let total = cats.len();
        let done = AtomicUsize::new(0);
        // Категории чистятся параллельно, как и сканируются.
        let parts: Vec<CleanReport> = std::thread::scope(|s| {
            let hs: Vec<_> = cats
                .iter()
                .map(|c| {
                    let (app, settings, session, done) = (&app, &settings, session.as_ref(), &done);
                    s.spawn(move || {
                        let r = engine::clean_category(c, settings, session);
                        let n = done.fetch_add(1, Ordering::SeqCst) + 1;
                        let _ = app.emit("clean-progress", Progress { id: c.id.into(), done: n, total });
                        r
                    })
                })
                .collect();
            hs.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let mut rep = CleanReport::default();
        parts.into_iter().for_each(|p| rep.merge(p));
        Ok(rep)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

#[tauri::command]
fn save_settings(settings: Settings) -> Result<(), String> {
    settings.save().map_err(|e| e.to_string())
}

#[tauri::command]
fn default_settings() -> Settings {
    Settings::default()
}

#[tauri::command]
fn default_extensions() -> Vec<String> {
    protect::default_ext()
}

#[tauri::command]
fn protect_groups() -> Vec<(&'static str, Vec<&'static str>)> {
    protect::DEFAULT_GROUPS.iter().map(|(n, e)| (*n, e.to_vec())).collect()
}

#[tauri::command]
async fn quarantine_list() -> Result<Vec<quarantine::SessionInfo>, String> {
    tauri::async_runtime::spawn_blocking(quarantine::list).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn quarantine_restore(id: u64) -> Result<(usize, usize), String> {
    tauri::async_runtime::spawn_blocking(move || quarantine::restore(id)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn quarantine_purge(id: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || quarantine::purge(id)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn quarantine_purge_all() -> Result<u64, String> {
    blocking(quarantine::purge_all).await
}

#[tauri::command]
fn is_admin() -> bool {
    tweaks::is_elevated()
}

#[tauri::command]
fn tweaks_list() -> Vec<tweaks::TweakInfo> {
    tweaks::list()
}

#[tauri::command]
async fn tweaks_apply(on: Vec<String>, off: Vec<String>, restore_point: bool) -> Result<Vec<tweaks::TweakInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || tweaks::apply(&on, &off, restore_point).map(|_| tweaks::list()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn startup_list() -> Vec<startup::Item> {
    startup::list()
}

#[tauri::command]
fn startup_set(id: String, on: bool) -> Result<Vec<startup::Item>, String> {
    startup::set(&id, on)?;
    Ok(startup::list())
}

#[tauri::command]
fn space_drives() -> Vec<space::Drive> {
    space::drives()
}

#[tauri::command]
async fn space_scan(app: AppHandle, root: String) -> Result<space::Summary, String> {
    blocking(move || space::scan_drive(&root, |p| drop(app.emit("space-progress", p)))).await?
}

#[tauri::command]
fn space_cancel() {
    space::cancel();
}

#[tauri::command]
async fn space_dir(id: u32) -> Result<space::DirView, String> {
    blocking(move || space::tree()?.dir(id)).await?
}

#[tauri::command]
async fn space_files(filter: space::Filter) -> Result<space::FileList, String> {
    blocking(move || Ok(space::tree()?.files(&filter))).await?
}

#[tauri::command]
async fn space_map(id: u32, w: f32, h: f32) -> Result<Vec<space::Tile>, String> {
    blocking(move || space::tree()?.map(id, w, h)).await?
}

#[tauri::command]
async fn space_dups(app: AppHandle, min_bytes: u64) -> Result<space::Dups, String> {
    blocking(move || space::find_dups(min_bytes, |p| drop(app.emit("space-progress", p)))).await?
}

#[tauri::command]
fn space_reveal(id: u32) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let path = space::tree()?.path(id).ok_or("нет такого файла")?;
    // Кавычек в именах Windows не бывает, поэтому путь безопасно взять в кавычки целиком.
    std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn update_check() -> Result<Option<updater::Update>, String> {
    blocking(updater::check).await?
}

/// Скачивает, сверяет хеш и запускает установщик; он сам закроет и перезапустит программу.
#[tauri::command]
async fn update_install() -> Result<(), String> {
    blocking(updater::install).await?
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

fn apply_backdrop(window: &tauri::WebviewWindow, backdrop: &str) {
    use tauri::window::{Effect, EffectsBuilder};
    let effect = match backdrop {
        "mica" => Effect::Mica,
        "acrylic" => Effect::Acrylic,
        _ => {
            let _ = window.set_effects(None);
            return;
        }
    };
    let _ = window.set_effects(EffectsBuilder::new().effect(effect).build());
}

#[tauri::command]
fn set_backdrop(window: tauri::WebviewWindow, backdrop: String) {
    apply_backdrop(&window, &backdrop);
}

#[tauri::command]
fn open_link(kind: String) -> Result<(), String> {
    let url = match kind.as_str() {
        "discord" => "https://discord.gg/SzRm7GNyU9",
        _ => return Err("неизвестная ссылка".into()),
    };
    std::process::Command::new("explorer").arg(url).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn run() {
    std::thread::spawn(updater::cleanup);
    std::thread::spawn(|| quarantine::purge_older_than_days(Settings::load().quarantine_days.max(1)));
    tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                apply_backdrop(&w, &Settings::load().backdrop);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_categories,
            scan,
            clean,
            get_settings,
            save_settings,
            default_extensions,
            default_settings,
            protect_groups,
            quarantine_list,
            quarantine_restore,
            quarantine_purge,
            quarantine_purge_all,
            is_admin,
            set_backdrop,
            tweaks_list,
            tweaks_apply,
            startup_list,
            startup_set,
            space_drives,
            space_scan,
            space_cancel,
            space_dir,
            space_files,
            space_map,
            space_dups,
            space_reveal,
            update_check,
            update_install,
            open_link
        ])
        .run(tauri::generate_context!())
        .expect("error while running Proryv Clean");
}
