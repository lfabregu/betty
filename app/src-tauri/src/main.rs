// Betty's desktop shell. It exposes `run`, which forwards a named command
// to the engine (all logic lives in betty-core), plus what only the shell
// can do: uninstall itself. Updates come from the updater plugin.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod copy;
mod play;
mod thumbs;
mod tray;
mod uninstall;

use betty_core::Engine;
use serde_json::Value;
use std::sync::Mutex;
use tauri::Manager;

/// The quick dérush window has its own engine: it never touches the
/// structure or the card open in the full window.
pub struct Quick(pub Mutex<Engine>);

/// The engine of the window that calls.
pub fn engine_of<'a>(app: &'a tauri::AppHandle, label: &str) -> &'a Mutex<Engine> {
    if label == "quick" {
        &app.state::<Quick>().inner().0
    } else {
        app.state::<Mutex<Engine>>().inner()
    }
}

#[tauri::command]
async fn run(app: tauri::AppHandle, window: tauri::Window, name: String, args: Value) -> Result<Value, String> {
    // On a blocking thread: a slow or failing card holds this call, never
    // the threads that serve the rest of the window.
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || {
        engine_of(&app, &label).lock().map_err(|_| "engine unavailable".to_string())?.run(&name, args).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        // One Betty at a time: opening it again shows the running one.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| tray::show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .setup(|app| {
            // Presets the user saves live with the settings: they survive
            // quitting, unlike the session itself.
            let dir = app.path().app_config_dir()?.join("presets");
            app.manage(Mutex::new(Engine::with_presets_dir(dir)));
            app.manage(Quick(Mutex::new(Engine::new())));
            #[cfg(debug_assertions)]
            if std::env::var_os("BETTY_OPEN_QUICK").is_some() {
                tray::open_quick(app.handle());
            }
            #[cfg(target_os = "macos")]
            {
                let menu = tray::app_menu(app.handle())?;
                app.set_menu(menu)?;
                app.on_menu_event(|app, e| match e.id().as_ref() {
                    "hide-window" => tray::hide_front(app),
                    "quit" => tray::quit(app),
                    _ => {}
                });
            }
            // Without a menu bar (some Linux desktops) Betty runs without the icon.
            if let Err(e) = tray::start(app.handle()) {
                eprintln!("menu bar icon unavailable: {e}");
            }
            Ok(())
        })
        // Closing the window keeps Betty in the menu bar; Quit is in its menu.
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if w.label() == "main" {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .manage(copy::CopyState::default())
        .manage(play::Playback::default())
        // Rushes play from `media://`: the original file, read in pieces.
        .register_asynchronous_uri_scheme_protocol("media", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(play::serve(&app, &req)));
        })
        .invoke_handler(tauri::generate_handler![run, copy::copy_start, copy::copy_cancel, thumbs::thumb, play::media_info, play::preview_open, play::preview_read, play::preview_close, play::scrub, play::player_log, uninstall::uninstall, tray::full_betty, tray::quick_offload, tray::pending_source])
        .build(tauri::generate_context!())
        .expect("failed to start Betty")
        .run(|app, event| {
            // Quitting leaves nothing behind but settings: thumbnails go.
            // Copy journals live in the destinations, so resume still works.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                tray::show_main(app);
            }
            // ⌘Q, the Dock's Quit: Betty stays in the menu bar. Only the
            // icon's "Quit Betty" (or ⌥⌘Q) really quits; restarts after an
            // update always go through.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                if !tray::quitting() && *code != Some(tauri::RESTART_EXIT_CODE) {
                    api.prevent_exit();
                    tray::hide_main(app);
                }
            }
            if let tauri::RunEvent::Exit = event {
                if let Ok(dir) = app.path().app_cache_dir() {
                    let _ = std::fs::remove_dir_all(dir.join("thumbs"));
                }
            }
        });
}
