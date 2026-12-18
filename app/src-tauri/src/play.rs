// Playback for the viewer. The heavy work stays out of the engine lock:
// - `media://` serves the original file in pieces (Range), for what the
//   window plays as is;
// - otherwise a light preview made by Betty's FFmpeg is read piece by
//   piece (`preview_read`), so FFmpeg never runs far ahead of the player;
// - `scrub` makes the frame strip shown when the pointer moves over a tile.

use base64::Engine as _;
use betty_core::Engine;
use betty_play::{Info, Preview};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
pub struct Playback {
    infos: Mutex<HashMap<PathBuf, Info>>,
    previews: Mutex<HashMap<u32, Arc<Mutex<Preview>>>>,
    next: AtomicU32,
}

impl Playback {
    /// Stops every preview (their FFmpeg too) and forgets what was read.
    pub fn clear(&self) {
        if let Ok(mut p) = self.previews.lock() {
            p.clear();
        }
        if let Ok(mut i) = self.infos.lock() {
            i.clear();
        }
    }
}

fn path_of(engine: &Mutex<Engine>, key: &str) -> Result<PathBuf, String> {
    let mut e = engine.lock().map_err(|_| "engine unavailable")?;
    let v = e.run("files.path", json!({ "key": key })).map_err(|e| e.to_string())?;
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// Same, from an async command: the engine may be busy with a slow card,
/// so the wait happens on a blocking thread.
pub async fn path_async(app: &AppHandle, key: &str) -> Result<PathBuf, String> {
    let (app, key) = (app.clone(), key.to_string());
    tauri::async_runtime::spawn_blocking(move || path_of(app.state::<Mutex<Engine>>().inner(), &key))
        .await
        .map_err(|e| e.to_string())?
}

async fn info_of(pb: &Playback, src: &Path) -> Result<Info, String> {
    if let Some(i) = pb.infos.lock().map_err(|_| "busy")?.get(src) {
        return Ok(i.clone());
    }
    let p = src.to_path_buf();
    let info = tauri::async_runtime::spawn_blocking(move || betty_play::probe(&p))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    pb.infos.lock().map_err(|_| "busy")?.insert(src.to_path_buf(), info.clone());
    Ok(info)
}

/// What the viewer needs to play a rush.
#[tauri::command]
pub async fn media_info(app: AppHandle, pb: State<'_, Playback>, key: String) -> Result<Value, String> {
    let src = path_async(&app, &key).await?;
    let i = info_of(&pb, &src).await?;
    Ok(json!({
        "duration": i.duration,
        "direct": betty_play::direct(&i),
        "video": i.video.as_ref().map(|v| json!({ "codec": v.codec, "width": v.width, "height": v.height, "fps": v.fps })),
        "audio": i.audio.as_ref().map(|a| json!({ "codec": a.codec, "rate": a.rate, "channels": a.channels })),
    }))
}

#[tauri::command]
pub async fn preview_open(app: AppHandle, pb: State<'_, Playback>, key: String, start: f64) -> Result<Value, String> {
    let src = path_async(&app, &key).await?;
    let info = info_of(&pb, &src).await?;
    let p = tauri::async_runtime::spawn_blocking(move || Preview::open(&src, &info, start))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let mime = p.mime;
    let id = pb.next.fetch_add(1, Ordering::Relaxed);
    pb.previews.lock().map_err(|_| "busy")?.insert(id, Arc::new(Mutex::new(p)));
    Ok(json!({ "id": id, "mime": mime }))
}

/// Next piece of a preview, as raw bytes (empty: the end).
#[tauri::command]
pub async fn preview_read(pb: State<'_, Playback>, id: u32) -> Result<tauri::ipc::Response, String> {
    let p = pb.previews.lock().map_err(|_| "busy")?.get(&id).cloned().ok_or("preview closed")?;
    let bytes = tauri::async_runtime::spawn_blocking(move || p.lock().map_err(|_| "busy".to_string())?.read(1 << 20).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Stops FFmpeg for that preview.
#[tauri::command]
pub fn preview_close(pb: State<'_, Playback>, id: u32) {
    let p = pb.previews.lock().ok().and_then(|mut m| m.remove(&id));
    // A read may still hold it: the last holder stops FFmpeg.
    drop(p);
}

/// Player trace, kept in the app's log folder (Betty.log) for diagnosis.
#[tauri::command]
pub fn player_log(app: AppHandle, msg: String) {
    use std::io::Write;
    let Ok(dir) = app.path().app_log_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("player.log");
    // Kept small: starts over past 256 KB.
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > 256 << 10) {
        let _ = std::fs::remove_file(&file);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = writeln!(f, "{t} {msg}");
    }
}

/// Frame strip for hover scrubbing, kept in the thumbnail cache.
#[tauri::command]
pub async fn scrub(app: AppHandle, pb: State<'_, Playback>, key: String) -> Result<String, String> {
    use std::hash::{Hash, Hasher};
    let src = path_async(&app, &key).await?;
    let meta = std::fs::metadata(&src).map_err(|e| e.to_string())?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&src, meta.len(), meta.modified().ok(), "strip").hash(&mut h);
    let file = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("thumbs").join(format!("{:016x}-strip.jpg", h.finish()));
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(_) => {
            let info = info_of(&pb, &src).await?;
            let b = tauri::async_runtime::spawn_blocking(move || betty_play::strip(&src, &info, 240))
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&file, &b));
            }
            b
        }
    };
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

/// `media://localhost/<key>`: the original file, in pieces.
pub fn serve(app: &AppHandle, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let fail = |s: StatusCode| Response::builder().status(s).body(Vec::new()).unwrap_or_default();
    let key = decode(req.uri().path().trim_start_matches('/'));
    let Ok(path) = path_of(app.state::<Mutex<Engine>>().inner(), &key) else { return fail(StatusCode::NOT_FOUND) };
    let Ok(mut file) = std::fs::File::open(&path) else { return fail(StatusCode::NOT_FOUND) };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let (start, end) = range(req.headers().get(header::RANGE).and_then(|v| v.to_str().ok()), len);
    if start >= len {
        return Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{len}"))
            .body(Vec::new())
            .unwrap_or_default();
    }
    let mut buf = vec![0u8; (end - start + 1) as usize];
    if file.seek(SeekFrom::Start(start)).and_then(|_| file.read_exact(&mut buf)).is_err() {
        return fail(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Response::builder()
        .status(StatusCode::PARTIAL_CONTENT)
        .header(header::CONTENT_TYPE, mime(&path))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
        .header(header::CONTENT_LENGTH, buf.len())
        .body(buf)
        .unwrap_or_default()
}

/// At most this much per answer: the player asks for the next piece.
const PIECE: u64 = 4 << 20;

/// "bytes=a-b" → (a, b) clamped to the file and to [`PIECE`].
fn range(h: Option<&str>, len: u64) -> (u64, u64) {
    let (a, b) = h
        .and_then(|h| h.strip_prefix("bytes="))
        .and_then(|r| r.split(',').next())
        .and_then(|r| r.split_once('-'))
        .map(|(a, b)| match (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
            (Ok(a), Ok(b)) => (a, b),
            (Ok(a), Err(_)) => (a, u64::MAX),
            (Err(_), Ok(n)) => (len.saturating_sub(n), u64::MAX), // last n bytes
            _ => (0, u64::MAX),
        })
        .unwrap_or((0, u64::MAX));
    (a, b.min(len.saturating_sub(1)).min(a.saturating_add(PIECE - 1)))
}

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("mov") => "video/quicktime",
        Some("mp4" | "m4v") => "video/mp4",
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("m4a" | "aac") => "audio/mp4",
        _ => "application/octet-stream",
    }
}

/// Percent-decoding of the key in the address.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(range(Some("bytes=0-1"), 100), (0, 1));
        assert_eq!(range(Some("bytes=10-"), 100), (10, 99));
        assert_eq!(range(None, 100), (0, 99));
        assert_eq!(range(Some("bytes=-10"), 100), (90, 99));
        assert_eq!(range(Some("bytes=0-"), 100 << 20), (0, PIECE - 1));
    }

    #[test]
    fn keys() {
        assert_eq!(decode("DCIM/100_PANA/P1000123.MOV"), "DCIM/100_PANA/P1000123.MOV");
        assert_eq!(decode("Caf%C3%A9%20A/b%2Fc"), "Café A/b/c");
        assert_eq!(decode("50%"), "50%");
    }
}
