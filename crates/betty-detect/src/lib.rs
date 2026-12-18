//! Card detection and scanning.
//!
//! Safety rule: this crate only ever opens files and folders for reading.
//! There is no write, rename or delete call anywhere in it.

mod volumes;

pub use volumes::{eject, inspect, list_volumes, looks_like_card, mounted, Volume};

use betty_media::{classify, MediaKind};
use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Which kind of card or recorder a volume looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CardKind {
    Panasonic,
    Sony,
    Nikon,
    Canon,
    Fujifilm,
    /// Any card with a DCIM folder.
    Camera,
    /// Audio recorder (MixPre, Zoom…): audio files, no DCIM.
    Audio,
}

/// Guess the card kind from its folder layout. Reads directory names only.
pub fn card_kind(root: &Path) -> Option<CardKind> {
    let dcim = root.join("DCIM");
    if let Ok(entries) = fs::read_dir(&dcim) {
        let names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_ascii_uppercase()))
            .collect();
        let has = |tag: &str| names.iter().any(|n| n.contains(tag));
        return Some(if has("PANA") {
            CardKind::Panasonic
        } else if has("MSDCF") || root.join("PRIVATE/M4ROOT").is_dir() {
            CardKind::Sony
        } else if has("NIKON") || has("NCZ_") {
            CardKind::Nikon
        } else if has("CANON") || has("EOS") {
            CardKind::Canon
        } else if has("FUJI") {
            CardKind::Fujifilm
        } else {
            CardKind::Camera
        });
    }
    // XAVC (FX3, Z200) or XDCAM (FX6, FX9) cards.
    if root.join("PRIVATE/M4ROOT").is_dir() || root.join("PRIVATE/XDROOT").is_dir() || root.join("XDROOT").is_dir() {
        return Some(CardKind::Sony);
    }
    let audio_at_top = fs::read_dir(root)
        .ok()?
        .flatten()
        .take(500)
        .any(|e| {
            let p = e.path();
            classify(&p) == MediaKind::Audio
                || (p.is_dir() && fs::read_dir(&p).map(|d| d.flatten().take(50).any(|f| classify(&f.path()) == MediaKind::Audio)).unwrap_or(false))
        });
    audio_at_top.then_some(CardKind::Audio)
}

#[derive(Debug, Clone, Serialize)]
pub struct ScannedFile {
    /// Path relative to the card root.
    pub path: PathBuf,
    pub size: u64,
    pub kind: MediaKind,
    /// Modification time, seconds since Unix epoch.
    pub modified: Option<u64>,
    /// For a sidecar: index of the media file it belongs to.
    pub sidecar_of: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub photos: usize,
    pub videos: usize,
    pub audio: usize,
    pub sidecars: usize,
    pub other: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Scan {
    pub root: PathBuf,
    pub files: Vec<ScannedFile>,
    pub totals: Totals,
}

/// Lists every file on the card. Hidden and system folders are skipped.
pub fn scan(root: &Path) -> io::Result<Scan> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&dir)?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || is_system_dir(&name) || name.ends_with(".app") || name.ends_with(".photoslibrary") || name.ends_with(".fcpbundle") {
                continue;
            }
            let ft = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            let path = e.path();
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                let meta = e.metadata()?;
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                files.push(ScannedFile {
                    kind: classify(&rel),
                    path: rel,
                    size: meta.len(),
                    modified: meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs()),
                    sidecar_of: None,
                });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    pair_sidecars(&mut files);
    let totals = totals(&files);
    Ok(Scan { root: root.to_path_buf(), files, totals })
}

fn is_system_dir(name: &str) -> bool {
    matches!(
        name,
        "System Volume Information" | "$RECYCLE.BIN" | "Trashes" | "Spotlight-V100" | "fseventsd"
            // Apps, games and system folders on an external drive are never rushes.
            | "Applications" | "Library" | "System" | "steamapps" | "SteamLibrary" | "node_modules"
    )
}

/// Links each sidecar to the media file whose name it starts with,
/// e.g. Sony `C0001M01.XML` to `C0001.MP4`.
fn pair_sidecars(files: &mut [ScannedFile]) {
    let media: Vec<(usize, String)> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.kind, MediaKind::Photo | MediaKind::Video | MediaKind::Audio))
        .filter_map(|(i, f)| Some((i, f.path.file_stem()?.to_str()?.to_ascii_uppercase())))
        .collect();
    for f in files.iter_mut().filter(|f| f.kind == MediaKind::Sidecar) {
        let Some(stem) = f.path.file_stem().and_then(|s| s.to_str()) else { continue };
        let stem = stem.to_ascii_uppercase();
        f.sidecar_of = media
            .iter()
            .filter(|(_, m)| stem.starts_with(m.as_str()))
            .max_by_key(|(_, m)| m.len())
            .map(|(i, _)| *i);
    }
}

fn totals(files: &[ScannedFile]) -> Totals {
    let mut t = Totals::default();
    for f in files {
        t.bytes += f.size;
        match f.kind {
            MediaKind::Photo => t.photos += 1,
            MediaKind::Video => t.videos += 1,
            MediaKind::Audio => t.audio += 1,
            MediaKind::Sidecar => t.sidecars += 1,
            MediaKind::Other => t.other += 1,
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_card(layout: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "betty-card-{}-{}",
            std::process::id(),
            layout.len() * 7919 + layout.first().map(|s| s.len()).unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&root);
        for p in layout {
            let p = root.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b"0123456789").unwrap();
        }
        root
    }

    #[test]
    fn panasonic_card_scan() {
        let root = fake_card(&[
            "DCIM/100_PANA/P1000001.RW2",
            "DCIM/100_PANA/P1000002.JPG",
            "DCIM/100_PANA/P1000003.MOV",
            "DCIM/100_PANA/._P1000003.MOV",
            "PRIVATE/PANA_GRP/PAVC/LUMIX/PRG001.PRG",
        ]);
        assert_eq!(card_kind(&root), Some(CardKind::Panasonic));
        let s = scan(&root).unwrap();
        assert_eq!((s.totals.photos, s.totals.videos, s.totals.other), (2, 1, 1));
        assert_eq!(s.totals.bytes, 40);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sony_sidecars_pair_with_clips() {
        let root = fake_card(&[
            "PRIVATE/M4ROOT/CLIP/C0001.MP4",
            "PRIVATE/M4ROOT/CLIP/C0001M01.XML",
            "PRIVATE/M4ROOT/THMBNL/C0001T01.JPG",
            "PRIVATE/M4ROOT/CLIP/C0002.MP4",
        ]);
        assert_eq!(card_kind(&root), Some(CardKind::Sony));
        let s = scan(&root).unwrap();
        assert_eq!((s.totals.photos, s.totals.videos, s.totals.sidecars), (0, 2, 2));
        for side in s.files.iter().filter(|f| f.kind == MediaKind::Sidecar) {
            assert!(s.files[side.sidecar_of.unwrap()].path.ends_with("C0001.MP4"));
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sony_xdcam_card_is_sony() {
        let root = fake_card(&["PRIVATE/XDROOT/Clip/093_9845.MXF", "PRIVATE/XDROOT/Clip/093_9845M01.XML"]);
        assert_eq!(card_kind(&root), Some(CardKind::Sony));
        fs::remove_dir_all(&root).unwrap();
    }

    /// Layout of a real LUMIX S1 II card (fixtures/lumix-s1m2/card.txt).
    #[test]
    fn real_lumix_s1m2_layout() {
        let list = include_str!("../../../fixtures/lumix-s1m2/card.txt");
        let paths: Vec<&str> = list.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
        let root = fake_card(&paths);
        assert_eq!(card_kind(&root), Some(CardKind::Panasonic));
        let s = scan(&root).unwrap();
        assert_eq!(s.totals.photos, 212); // 106 RW2 + 106 JPG
        assert_eq!(s.totals.videos, 3);
        assert_eq!(s.totals.other, 7); // PRIVATE/PANA_GRP camera files
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn audio_recorder() {
        let root = fake_card(&["250614/250614_001.WAV", "250614/250614_002.WAV", "SETTINGS.SET"]);
        assert_eq!(card_kind(&root), Some(CardKind::Audio));
        fs::remove_dir_all(&root).unwrap();
    }
}
