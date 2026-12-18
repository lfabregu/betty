// Runs a copy on its own thread so the engine stays free, and streams
// progress to the interface as `copy-progress` / `copy-done` events.

use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct CopyState {
    cancel: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
}

impl CopyState {
    pub fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

#[tauri::command]
pub fn copy_start(app: AppHandle, window: tauri::Window, copy: State<'_, CopyState>, args: Value) -> Result<Value, String> {
    let label = window.label().to_string();
    let engine = crate::engine_of(&app, &label);
    if copy.running.swap(true, Ordering::SeqCst) {
        return Err("a copy is already running".into());
    }
    let job = engine.lock().map_err(|_| "engine unavailable".to_string()).and_then(|mut e| e.copy_job(args).map_err(|e| e.to_string()));
    let job = match job {
        Ok(j) => j,
        Err(e) => {
            copy.running.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    let files = job.items.len();
    copy.cancel.store(false, Ordering::SeqCst);
    let (cancel, running) = (copy.cancel.clone(), copy.running.clone());
    std::thread::spawn(move || {
        let mut last = Instant::now() - Duration::from_secs(1);
        let result = betty_copy::run(&job, &cancel, |p| {
            if last.elapsed() >= Duration::from_millis(100) || p.work_done == p.work_total {
                last = Instant::now();
                let _ = app.emit_to(&label, "copy-progress", p);
            }
        });
        // A verified copy is done; any other is resumed by the next one.
        if let Ok(mut e) = crate::engine_of(&app, &label).lock() {
            e.copy_finished(result.as_ref().is_ok_and(|r| r.ok()));
        }
        running.store(false, Ordering::SeqCst);
        let _ = match result {
            Ok(r) => app.emit_to(&label, "copy-done", r),
            Err(e) => app.emit_to(&label, "copy-error", e.to_string()),
        };
    });
    Ok(serde_json::json!({ "files": files }))
}

#[tauri::command]
pub fn copy_cancel(copy: State<'_, CopyState>) {
    copy.cancel.store(true, Ordering::SeqCst);
}
