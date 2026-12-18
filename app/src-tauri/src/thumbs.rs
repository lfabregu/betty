// Thumbnails, made outside the engine lock so browsing stays smooth.

use base64::Engine as _;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn thumb(app: AppHandle, key: String, size: u16) -> Result<String, String> {
    let src = crate::play::path_async(&app, &key).await?;
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("thumbs");
    let size = size.clamp(64, 2048);
    let t = tauri::async_runtime::spawn_blocking(move || betty_thumbs::cached(&src, size, &cache))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(format!("data:{};base64,{}", t.mime, base64::engine::general_purpose::STANDARD.encode(&t.bytes)))
}
