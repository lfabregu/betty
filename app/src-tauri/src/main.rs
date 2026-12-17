// Betty's desktop shell. It exposes `run`, which forwards a named command
// to the engine (all logic lives in betty-core), plus what only the shell
// can do: uninstall itself. Updates come from the updater plugin.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod copy;
mod thumbs;
mod uninstall;

use betty_core::Engine;
use serde_json::Value;
use std::sync::Mutex;
use tauri::Manager;

#[tauri::command]
async fn run(engine: tauri::State<'_, Mutex<Engine>>, name: String, args: Value) -> Result<Value, String> {
    engine
        .lock()
        .map_err(|_| "engine unavailable".to_string())?
        .run(&name, args)
        .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // Presets the user saves live with the settings: they survive
            // quitting, unlike the session itself.
            let dir = app.path().app_config_dir()?.join("presets");
            app.manage(Mutex::new(Engine::with_presets_dir(dir)));
            Ok(())
        })
        .manage(copy::CopyState::default())
        .invoke_handler(tauri::generate_handler![run, copy::copy_start, copy::copy_cancel, thumbs::thumb, uninstall::uninstall])
        .build(tauri::generate_context!())
        .expect("failed to start Betty")
        .run(|app, event| {
            // Quitting leaves nothing behind but settings: thumbnails go.
            // Copy journals live in the destinations, so resume still works.
            if let tauri::RunEvent::Exit = event {
                if let Ok(dir) = app.path().app_cache_dir() {
                    let _ = std::fs::remove_dir_all(dir.join("thumbs"));
                }
            }
        });
}
