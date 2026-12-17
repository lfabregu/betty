//! Mounted volumes that could be a card.

use crate::{card_kind, CardKind};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct Volume {
    pub path: PathBuf,
    pub name: String,
    /// `None` when the volume does not look like a card. The user can still pick it.
    pub card: Option<CardKind>,
}

/// Lists mounted volumes except the system disk.
pub fn list_volumes() -> Vec<Volume> {
    let mut paths = candidates();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .filter(|p| p.is_dir() && !is_installer(p))
        .map(|path| Volume {
            name: display_name(&path),
            card: card_kind(&path),
            path,
        })
        .collect()
}

/// A mounted app installer (a .dmg with an app and an Applications link).
/// Never a card, so it is not listed.
fn is_installer(path: &std::path::Path) -> bool {
    if path.join("DCIM").is_dir() || path.join("PRIVATE").is_dir() {
        return false;
    }
    std::fs::read_dir(path).map(|d| {
        d.flatten().take(50).any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.ends_with(".app") || name.ends_with(".pkg") || name.ends_with(".mpkg")
                || (name == "Applications" && e.file_type().map(|t| t.is_symlink()).unwrap_or(false))
        })
    }).unwrap_or(false)
}

fn display_name(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    std::fs::read_dir("/Volumes")
        .map(|d| {
            d.flatten()
                // The startup disk is a symlink to "/" in /Volumes.
                .filter(|e| e.file_type().map(|t| !t.is_symlink()).unwrap_or(false))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn candidates() -> Vec<PathBuf> {
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_ascii_uppercase();
    (b'A'..=b'Z')
        .map(|l| format!("{}:", l as char))
        .filter(|d| *d != system)
        .map(|d| PathBuf::from(format!("{d}\\")))
        .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn candidates() -> Vec<PathBuf> {
    let user = std::env::var("USER").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| "root".into());
    let user_dirs = [format!("/media/{user}"), format!("/run/media/{user}")];
    ["/media".to_string(), user_dirs[0].clone(), user_dirs[1].clone()]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|d| d.flatten().map(|e| e.path()))
        // /media/<user> is a folder of mounts, not a mount.
        .filter(|p| !user_dirs.iter().any(|u| p.as_os_str() == u.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_installers_are_not_sources() {
        let root = std::env::temp_dir().join(format!("betty-vol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("dmg/Install Google Drive.app")).unwrap();
        std::fs::create_dir_all(root.join("card/DCIM/100_PANA")).unwrap();
        assert!(is_installer(&root.join("dmg")));
        assert!(!is_installer(&root.join("card")));
    }
}
