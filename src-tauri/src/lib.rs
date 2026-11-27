mod categories;
mod engine;
mod protect;
mod quarantine;
mod tweaks;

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
            handles.into_iter().map(|h| h.join().unwrap()).collect()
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
        let mut session = settings.quarantine.then(quarantine::Session::new);
        let mut rep = CleanReport { quarantined: settings.quarantine, ..Default::default() };
        for (i, c) in cats.iter().enumerate() {
            let _ = app.emit("clean-progress", Progress { id: c.id.into(), done: i, total: cats.len() });
            engine::clean_category(c, &settings, &mut session, &mut rep);
        }
        if let Some(s) = &session {
            s.save().map_err(|e| e.to_string())?;
        }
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
fn quarantine_list() -> Vec<quarantine::SessionInfo> {
    quarantine::list()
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
fn tweaks_list() -> Vec<tweaks::TweakInfo> {
    tweaks::list()
}

#[tauri::command]
async fn tweaks_apply(on: Vec<String>, off: Vec<String>, restore_point: bool) -> Result<Vec<tweaks::TweakInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || tweaks::apply(&on, &off, restore_point).map(|_| tweaks::list()))
        .await
        .map_err(|e| e.to_string())?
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
            set_backdrop,
            tweaks_list,
            tweaks_apply,
            open_link
        ])
        .run(tauri::generate_context!())
        .expect("error while running Proryv Clean");
}
