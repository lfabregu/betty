//! Mounted volumes that could be a card.

use crate::{card_kind, CardKind};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Volume {
    pub path: PathBuf,
    pub name: String,
    /// `None` when the volume does not look like a card. The user can still pick it.
    pub card: Option<CardKind>,
}

impl Volume {
    /// A drive known by its name only (not opened).
    pub fn unopened(path: PathBuf) -> Self {
        Self { name: display_name(&path), card: None, path }
    }
}

/// Mounted volumes, except the system disk and disk images (an app's .dmg).
/// Only lists them: nothing on them is opened.
pub fn mounted() -> Vec<PathBuf> {
    let mut paths = candidates();
    paths.sort();
    paths.dedup();
    paths
}

/// Ejects a mounted drive (card, SSD…) the way Finder or Explorer does,
/// so it can be pulled out safely. Only drives listed by [`mounted`].
pub fn eject(path: &Path) -> std::io::Result<()> {
    if !mounted().iter().any(|m| m == path) {
        return Err(std::io::Error::other("not a mounted drive"));
    }
    let status = eject_command(path)?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("the drive is in use"))
    }
}

#[cfg(target_os = "macos")]
fn eject_command(path: &Path) -> std::io::Result<std::process::ExitStatus> {
    std::process::Command::new("diskutil").arg("eject").arg(path).output().map(|o| o.status)
}

#[cfg(target_os = "windows")]
fn eject_command(path: &Path) -> std::io::Result<std::process::ExitStatus> {
    use std::os::windows::process::CommandExt;
    // Explorer's own "Eject" verb; the drive letter is passed as an argument.
    let script = "param($d) (New-Object -ComObject Shell.Application).Namespace(17).ParseName($d).InvokeVerb('Eject'); Start-Sleep -Milliseconds 800; if (Test-Path $d) { exit 1 }";
    let drive = path.to_string_lossy().trim_end_matches('\\').to_string();
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("& {{{script}}} '{drive}'")])
        .creation_flags(0x0800_0000) // no console window
        .output()
        .map(|o| o.status)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn eject_command(path: &Path) -> std::io::Result<std::process::ExitStatus> {
    std::process::Command::new("umount").arg(path).output().map(|o| o.status)
}

/// Folders a camera or recorder writes at the root of its card.
const CARD_ROOTS: &[&str] = &["DCIM", "PRIVATE", "CLIP", "XDROOT", "AVCHD", "MP_ROOT", "CONTENTS", "M4ROOT"];

/// True when the volume has a camera folder at its root. Looks up a few
/// names only: a music drive or a games disk is never browsed.
pub fn looks_like_card(root: &Path) -> bool {
    CARD_ROOTS.iter().any(|n| root.join(n).is_dir())
}

/// A mounted volume as a source. Every drive can be a source (a card, an
/// SSD with a dérush, a sound recorder); only a camera card gets a `card`
/// kind, which is what auto-selection goes by. App installers are left out.
/// Call once per mounted volume.
pub fn inspect(path: &Path) -> Option<Volume> {
    if is_installer(path) {
        return None;
    }
    let card = if looks_like_card(path) { card_kind(path) } else { audio_recorder(path) };
    Some(Volume { name: display_name(path), card, path: path.to_path_buf() })
}

/// Sound recorders (MixPre, Zoom…) write WAV files at the root or one folder down.
fn audio_recorder(root: &Path) -> Option<CardKind> {
    let is_wav = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    let top: Vec<PathBuf> = std::fs::read_dir(root).ok()?.flatten().take(64).map(|e| e.path()).collect();
    let found = top.iter().any(|p| is_wav(p))
        || top.iter().filter(|p| p.is_dir()).take(8).any(|d| {
            std::fs::read_dir(d).map(|rd| rd.flatten().take(32).any(|e| is_wav(&e.path()))).unwrap_or(false)
        });
    found.then_some(CardKind::Audio)
}

/// Sources among the mounted volumes.
pub fn list_volumes() -> Vec<Volume> {
    mounted().iter().filter_map(|p| inspect(p)).collect()
}

/// A mounted app installer (a .dmg with an app and an Applications link).
/// Never a card, so it is not listed.
fn is_installer(path: &Path) -> bool {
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

/// Without the disk images. macOS is asked only when the list of volumes
/// changes: this runs every two seconds.
#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    use std::time::{Duration, Instant};
    struct Last {
        all: Vec<PathBuf>,
        drives: Vec<PathBuf>,
        since: Instant,
        settled: bool,
    }
    static LAST: std::sync::Mutex<Option<Last>> = std::sync::Mutex::new(None);
    // An image shows up in /Volumes a few dozen ms before hdiutil knows it:
    // an answer is kept for good only once the list has been still a moment.
    const SETTLE: Duration = Duration::from_secs(1);

    let all = volumes_folder();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let same = last.as_ref().filter(|l| l.all == all);
    if let Some(l) = same.filter(|l| l.settled) {
        return l.drives.clone();
    }
    let since = same.map_or_else(Instant::now, |l| l.since);
    if all.is_empty() {
        *last = None;
        return all;
    }
    let settled = since.elapsed() >= SETTLE;
    // No answer: show everything rather than hide a card, and ask again next time.
    let info = std::process::Command::new("/usr/bin/hdiutil").args(["info", "-plist"]).output();
    let Some(info) = info.ok().filter(|o| o.status.success()) else { return all };
    let images = image_mounts(&String::from_utf8_lossy(&info.stdout));
    let drives: Vec<PathBuf> = all.iter().filter(|p| !images.contains(p)).cloned().collect();
    *last = Some(Last { all, drives: drives.clone(), since, settled });
    drives
}

/// Where the attached disk images are mounted, from `hdiutil info -plist`.
#[cfg(any(target_os = "macos", test))]
fn image_mounts(plist: &str) -> Vec<PathBuf> {
    plist
        .split("<key>mount-point</key>")
        .skip(1)
        .filter_map(|s| s.trim_start().strip_prefix("<string>")?.split_once("</string>"))
        .map(|(p, _)| PathBuf::from(p.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")))
        .collect()
}

#[cfg(target_os = "macos")]
fn volumes_folder() -> Vec<PathBuf> {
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
        .filter(|p| p.exists())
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
    fn disk_images_are_told_by_their_mount_point() {
        let plist = "<dict><key>system-entities</key><array><dict><key>dev-entry</key><string>/dev/disk4</string></dict>\
            <dict><key>mount-point</key>\n\t<string>/Volumes/OpenFOAM-v2506</string></dict>\
            <dict><key>mount-point</key><string>/Volumes/R&amp;D</string></dict></array></dict>";
        assert_eq!(image_mounts(plist), [PathBuf::from("/Volumes/OpenFOAM-v2506"), PathBuf::from("/Volumes/R&D")]);
        assert!(image_mounts("<plist><dict><key>images</key><array/></dict></plist>").is_empty());
    }

    #[test]
    fn app_installers_are_not_sources() {
        let root = std::env::temp_dir().join(format!("betty-vol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("dmg/Install Google Drive.app")).unwrap();
        std::fs::create_dir_all(root.join("card/DCIM/100_PANA")).unwrap();
        assert!(is_installer(&root.join("dmg")));
        assert!(!is_installer(&root.join("card")));
        std::fs::create_dir_all(root.join("ssd/Albums")).unwrap();
        assert_eq!(inspect(&root.join("ssd")).unwrap().card, None); // listed, not auto-picked
        assert!(inspect(&root.join("dmg")).is_none());
        assert_eq!(inspect(&root.join("card")).unwrap().card, Some(CardKind::Panasonic));
        std::fs::create_dir_all(root.join("mixpre/FOLDER01")).unwrap();
        std::fs::write(root.join("mixpre/FOLDER01/T001.WAV"), b"x").unwrap();
        assert_eq!(inspect(&root.join("mixpre")).unwrap().card, Some(CardKind::Audio));
    }
}
