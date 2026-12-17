// Thumbnails, made outside the engine lock so browsing stays smooth.

use base64::Engine as _;
use betty_core::Engine;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn thumb(app: AppHandle, engine: State<'_, Mutex<Engine>>, key: String, size: u16) -> Result<String, String> {
    let src: PathBuf = {
        let mut e = engine.lock().map_err(|_| "engine unavailable")?;
        let v = e.run("files.path", json!({ "key": key })).map_err(|e| e.to_string())?;
        serde_json::from_value(v).map_err(|e| e.to_string())?
    };
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("thumbs");
    let size = size.clamp(64, 2048);
    let t = tauri::async_runtime::spawn_blocking(move || betty_thumbs::cached(&src, size, &cache))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(format!("data:{};base64,{}", t.mime, base64::engine::general_purpose::STANDARD.encode(&t.bytes)))
}
