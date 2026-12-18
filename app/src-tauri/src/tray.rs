// Betty in the menu bar (the notification area on Windows). The icon turns
// green while an external drive is plugged in; its menu lists the drives
// by name and opens one in Betty. Drives are never opened from here: only
// their names are read, as in the Sources list.

use betty_core::Engine;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

const IDLE: &[u8] = include_bytes!("../icons/tray/idle.png");
const ACTIVE: &[u8] = include_bytes!("../icons/tray/active.png");

/// What the menu shows; rebuilt only when it changes.
#[derive(PartialEq, Clone, Default)]
struct Seen {
    drives: Vec<PathBuf>,
    lang: String,
    login: bool,
}

fn text(lang: &str, key: &str) -> &'static str {
    let fr = lang == "fr";
    match key {
        "none" => if fr { "Aucun support branché" } else { "No drive plugged in" },
        "drives" => if fr { "Ouvrir dans Betty" } else { "Open in Betty" },
        "quick" => if fr { "Menu rapide…" } else { "Quick menu…" },
        "open" => if fr { "Afficher Betty" } else { "Show Betty" },
        "login" => if fr { "Lancer à l'ouverture de session" } else { "Open at login" },
        _ => if fr { "Quitter Betty" } else { "Quit Betty" },
    }
}

fn name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

fn menu(app: &AppHandle, s: &Seen) -> tauri::Result<Menu<tauri::Wry>> {
    let m = Menu::new(app)?;
    m.append(&MenuItem::with_id(app, "quick", text(&s.lang, "quick"), true, None::<&str>)?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    if s.drives.is_empty() {
        m.append(&MenuItem::with_id(app, "none", text(&s.lang, "none"), false, None::<&str>)?)?;
    } else {
        m.append(&MenuItem::with_id(app, "drives", text(&s.lang, "drives"), false, None::<&str>)?)?;
        for d in &s.drives {
            let id = format!("drive:{}", d.to_string_lossy());
            m.append(&MenuItem::with_id(app, id, format!("   {}", name(d)), true, None::<&str>)?)?;
        }
    }
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(app, "open", text(&s.lang, "open"), true, None::<&str>)?)?;
    m.append(&CheckMenuItem::with_id(app, "login", text(&s.lang, "login"), true, s.login, None::<&str>)?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(app, "quit", text(&s.lang, "quit"), true, None::<&str>)?)?;
    Ok(m)
}

/// Set only by a real quit (the icon's menu, uninstall): ⌘Q and closing
/// the window just hide Betty, which stays in the menu bar.
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn quit(app: &AppHandle) {
    QUITTING.store(true, std::sync::atomic::Ordering::SeqCst);
    app.exit(0);
}

pub fn quitting() -> bool {
    QUITTING.load(std::sync::atomic::Ordering::SeqCst)
}

/// ⌘Q: hides the window in front (Betty or the quick menu).
#[cfg(target_os = "macos")]
pub fn hide_front(app: &AppHandle) {
    let front = app.webview_windows().into_values().find(|w| w.is_focused().unwrap_or(false));
    match front {
        Some(w) => {
            let _ = w.hide();
        }
        None => hide_main(app),
    }
}

pub fn hide_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

/// The Mac menu bar of the window: same as the default one, except ⌘Q
/// hides the window instead of quitting.
#[cfg(target_os = "macos")]
pub fn app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    use tauri::menu::Submenu;
    let fr = app.state::<Mutex<Engine>>().lock().map(|e| e.lang() == "fr").unwrap_or(false);
    let betty = Submenu::with_items(
        app,
        "Betty",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "hide-window", if fr { "Fermer la fenêtre" } else { "Close window" }, true, Some("CmdOrCtrl+Q"))?,
            &MenuItem::with_id(app, "quit", if fr { "Quitter Betty" } else { "Quit Betty" }, true, Some("Alt+CmdOrCtrl+Q"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        if fr { "Édition" } else { "Edit" },
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        if fr { "Fenêtre" } else { "Window" },
        true,
        &[&PredefinedMenuItem::minimize(app, None)?, &PredefinedMenuItem::fullscreen(app, None)?],
    )?;
    Menu::with_items(app, &[&betty, &edit, &window])
}

/// The small "copy the whole card" window. One at a time.
pub fn open_quick(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let fr = app.state::<Mutex<Engine>>().lock().map(|e| e.lang() == "fr").unwrap_or(false);
    let builder = tauri::WebviewWindowBuilder::new(app, "quick", tauri::WebviewUrl::App("index.html#quick".into()))
        .title(if fr { "Menu rapide" } else { "Quick menu" })
        .inner_size(420.0, 560.0)
        .min_inner_size(380.0, 480.0)
        .background_color(tauri::window::Color(0x16, 0x16, 0x16, 0xff))
        .disable_drag_drop_handler()
        .center();
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
    if let Ok(w) = builder.build() {
        let _ = w.set_focus();
    }
}

pub fn show_main(app: &AppHandle) {
    open_main(app, None);
}

/// A source to open once the window has started over.
static PENDING: Mutex<Option<String>> = Mutex::new(None);

/// Shows the full Betty. Coming back after ⌘Q or closing it is a new
/// session, as at launch: nothing of the last card or preset is kept
/// (only the language and my presets). Never while a copy runs.
pub fn open_main(app: &AppHandle, source: Option<String>) {
    let Some(w) = app.get_webview_window("main") else { return };
    let hidden = !w.is_visible().unwrap_or(true);
    let copying = app.state::<crate::copy::CopyState>().running();
    if hidden && !copying {
        if let Ok(mut e) = app.state::<Mutex<Engine>>().lock() {
            e.reset();
        }
        app.state::<crate::play::Playback>().clear();
        if let Ok(mut p) = PENDING.lock() {
            *p = source;
        }
        let _ = w.eval("location.reload()");
    } else if let Some(path) = source {
        let _ = app.emit_to("main", "source-open", path);
    }
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// The source chosen while the window was closed (read once).
#[tauri::command]
pub fn pending_source() -> Option<String> {
    PENDING.lock().ok().and_then(|mut p| p.take())
}

fn update(tray: &TrayIcon, app: &AppHandle, s: &Seen) {
    let active = !s.drives.is_empty();
    let icon = Image::from_bytes(if active { ACTIVE } else { IDLE });
    if let Ok(icon) = icon {
        // The idle icon follows the menu bar (black or white); green stays green.
        let _ = if active { tray.set_icon(Some(icon)) } else { tray.set_icon_templated(Some(icon)) };
    }
    if let Ok(m) = menu(app, s) {
        let _ = tray.set_menu(Some(m));
    }
}

fn seen(app: &AppHandle) -> Seen {
    let lang = app.state::<Mutex<Engine>>().lock().map(|e| e.lang().to_string()).unwrap_or_default();
    let drives = betty_detect::mounted().into_iter().filter(|p| !name(p).starts_with("Install ")).collect();
    Seen { drives, lang, login: app.autolaunch().is_enabled().unwrap_or(false) }
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let first = seen(app);
    let tray = TrayIconBuilder::with_id("betty")
        .icon_templated(Image::from_bytes(IDLE)?)
        .tooltip("Betty")
        .menu(&menu(app, &first)?)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                "open" => show_main(app),
                "quick" => open_quick(app),
                "quit" => quit(app),
                "login" => {
                    let auto = app.autolaunch();
                    let _ = if auto.is_enabled().unwrap_or(false) { auto.disable() } else { auto.enable() };
                }
                _ => {
                    if let Some(path) = id.strip_prefix("drive:") {
                        open_main(app, Some(path.to_string()));
                    }
                }
            }
        })
        .build(app)?;
    update(&tray, app, &first);

    // Names of mounted drives only, every two seconds: cheap and silent.
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last = first;
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = seen(&app);
            if now != last {
                last = now.clone();
                let (tray, handle) = (tray.clone(), app.clone());
                let _ = app.run_on_main_thread(move || update(&tray, &handle, &now));
            }
        }
    });
    Ok(())
}

/// From the quick window: open the full Betty, on that source if one is chosen.
#[tauri::command]
pub fn full_betty(app: AppHandle, source: Option<String>) {
    open_main(&app, source);
}

#[tauri::command]
pub fn quick_offload(app: AppHandle) {
    open_quick(&app);
}
