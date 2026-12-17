// Betty's desktop shell. It exposes one entry point, `run`, which forwards
// a named command to the engine. All logic lives in betty-core.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use betty_core::Engine;
use serde_json::Value;
use std::sync::Mutex;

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
        .manage(Mutex::new(Engine::new()))
        .invoke_handler(tauri::generate_handler![run])
        .run(tauri::generate_context!())
        .expect("failed to start Betty");
}
