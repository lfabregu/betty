//! Full uninstall: Betty's own settings, caches and logs, then the app.
//!
//! Only folders whose name carries Betty's identifier are removed, so a
//! wrong path can never reach the user's media or projects.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

fn ours(path: &Path, id: &str) -> bool {
    path.components().any(|c| c.as_os_str().to_string_lossy().starts_with(id))
}

fn leftovers(app: &AppHandle) -> Vec<PathBuf> {
    let id = &app.config().identifier;
    let p = app.path();
    let mut out: Vec<PathBuf> = [p.app_data_dir(), p.app_config_dir(), p.app_cache_dir(), p.app_log_dir(), p.app_local_data_dir()]
        .into_iter()
        .flatten()
        .collect();
    #[cfg(target_os = "macos")]
    if let Ok(home) = p.home_dir() {
        let lib = home.join("Library");
        out.push(lib.join("WebKit").join(id));
        out.push(lib.join("HTTPStorages").join(id));
        out.push(lib.join("Saved Application State").join(format!("{id}.savedState")));
        out.push(lib.join("Preferences").join(format!("{id}.plist")));
    }
    #[cfg(windows)]
    if let Ok(local) = p.local_data_dir() {
        out.push(local.join(id).join("EBWebView"));
    }
    out.retain(|path| ours(path, id));
    out.sort();
    out.dedup();
    out
}

fn remove(path: &Path) {
    let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
}

#[tauri::command]
pub fn uninstall(app: AppHandle) -> Result<(), String> {
    for path in leftovers(&app) {
        remove(&path);
    }

    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        // .../Betty.app/Contents/MacOS/betty-app -> .../Betty.app
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let bundle = exe.ancestors().nth(3).ok_or("app bundle not found")?;
        if bundle.extension().is_some_and(|e| e == "app") {
            let mut ctx = trash::TrashContext::default();
            ctx.set_delete_method(DeleteMethod::NsFileManager);
            ctx.delete(bundle).map_err(|e| e.to_string())?;
        }
    }

    #[cfg(windows)]
    {
        // The installer's own uninstaller removes the program files and shortcuts.
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let uninstaller = exe.with_file_name("uninstall.exe");
        if uninstaller.exists() {
            std::process::Command::new(uninstaller).spawn().map_err(|e| e.to_string())?;
        }
    }

    crate::tray::quit(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ours;
    use std::path::Path;

    #[test]
    fn only_betty_folders() {
        let id = "io.github.lfabregu.betty";
        assert!(ours(Path::new("/Users/x/Library/Caches/io.github.lfabregu.betty"), id));
        assert!(ours(Path::new("/Users/x/Library/Preferences/io.github.lfabregu.betty.plist"), id));
        assert!(!ours(Path::new("/Users/x/Library/Caches"), id));
        assert!(!ours(Path::new("/Users/x/Pictures"), id));
    }
}
