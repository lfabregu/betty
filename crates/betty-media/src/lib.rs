//! Media kinds and fast classification by file name.
//!
//! Classification never opens the file: it only looks at the extension.
//! Each kind is a module of its own, so adding a kind (audio came last)
//! means adding a variant and its extensions, nothing else.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// What a file on a card is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Photo,
    Video,
    Audio,
    /// Files that belong to a clip or photo (Sony XML, THM, XMP…).
    Sidecar,
    Other,
}

/// Photo sub-format, used by the RAW / JPEG option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PhotoFormat {
    Raw,
    Jpeg,
    Heif,
    Other,
}

const RAW: &[&str] = &[
    "rw2", "arw", "nef", "nrw", "cr2", "cr3", "raf", "orf", "dng", "pef", "srw", "3fr", "iiq",
];
const JPEG: &[&str] = &["jpg", "jpeg"];
const HEIF: &[&str] = &["hif", "heif", "heic"];
const OTHER_PHOTO: &[&str] = &["tif", "tiff", "png"];
const VIDEO: &[&str] = &["mov", "mp4", "m4v", "mxf", "mts", "m2ts", "avi", "braw", "r3d", "crm", "insv"];
const AUDIO: &[&str] = &["wav", "bwf", "mp3", "aif", "aiff", "flac", "m4a"];
const SIDECAR: &[&str] = &["xml", "thm", "xmp", "lrf", "srt", "lrv", "cpi", "bim", "mpl"];

fn ext_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

/// Classify a file by its extension. Hidden files (`._x`, `.DS_Store`) are `Other`.
pub fn classify(path: &Path) -> MediaKind {
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
    {
        return MediaKind::Other;
    }
    let Some(ext) = ext_lower(path) else {
        return MediaKind::Other;
    };
    if camera_extra(path) {
        return MediaKind::Sidecar;
    }
    let e = ext.as_str();
    if RAW.contains(&e) || JPEG.contains(&e) || HEIF.contains(&e) || OTHER_PHOTO.contains(&e) {
        MediaKind::Photo
    } else if VIDEO.contains(&e) {
        MediaKind::Video
    } else if AUDIO.contains(&e) {
        MediaKind::Audio
    } else if SIDECAR.contains(&e) {
        MediaKind::Sidecar
    } else {
        MediaKind::Other
    }
}

/// Files a camera writes next to a clip: Sony thumbnails (`THMBNL`) and
/// proxies (`M4ROOT/SUB`). They follow their clip, never shown as rushes.
fn camera_extra(path: &Path) -> bool {
    let dirs: Vec<String> = path
        .parent()
        .into_iter()
        .flat_map(|p| p.components())
        .filter_map(|c| c.as_os_str().to_str().map(|s| s.to_ascii_uppercase()))
        .collect();
    dirs.iter().any(|d| d == "THMBNL") || dirs.windows(2).any(|w| w[0] == "M4ROOT" && w[1] == "SUB")
}

/// Photo format, or `None` when the file is not a photo.
pub fn photo_format(path: &Path) -> Option<PhotoFormat> {
    if classify(path) != MediaKind::Photo {
        return None;
    }
    let ext = ext_lower(path)?;
    let e = ext.as_str();
    Some(if RAW.contains(&e) {
        PhotoFormat::Raw
    } else if JPEG.contains(&e) {
        PhotoFormat::Jpeg
    } else if HEIF.contains(&e) {
        PhotoFormat::Heif
    } else {
        PhotoFormat::Other
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panasonic_card() {
        assert_eq!(classify(Path::new("DCIM/100_PANA/P1000001.RW2")), MediaKind::Photo);
        assert_eq!(classify(Path::new("DCIM/100_PANA/P1000002.JPG")), MediaKind::Photo);
        assert_eq!(classify(Path::new("DCIM/100_PANA/P1000003.MOV")), MediaKind::Video);
        assert_eq!(photo_format(Path::new("P1000001.RW2")), Some(PhotoFormat::Raw));
        assert_eq!(photo_format(Path::new("P1000002.jpg")), Some(PhotoFormat::Jpeg));
        assert_eq!(photo_format(Path::new("P1000003.MOV")), None);
    }

    #[test]
    fn sony_sidecar_and_audio() {
        assert_eq!(classify(Path::new("PRIVATE/M4ROOT/CLIP/C0001M01.XML")), MediaKind::Sidecar);
        assert_eq!(classify(Path::new("250614_012.WAV")), MediaKind::Audio);
    }

    #[test]
    fn sony_thumbnails_and_proxies_follow_the_clip() {
        assert_eq!(classify(Path::new("PRIVATE/M4ROOT/THMBNL/C8433T01.JPG")), MediaKind::Sidecar);
        assert_eq!(classify(Path::new("PRIVATE/M4ROOT/SUB/C8433S03.MP4")), MediaKind::Sidecar);
        assert_eq!(classify(Path::new("PRIVATE/M4ROOT/CLIP/C8433.MP4")), MediaKind::Video);
        assert_eq!(classify(Path::new("Photos/SUB/IMG_1.JPG")), MediaKind::Photo);
    }

    #[test]
    fn hidden_and_unknown() {
        assert_eq!(classify(Path::new("._P1000001.RW2")), MediaKind::Other);
        assert_eq!(classify(Path::new(".DS_Store")), MediaKind::Other);
        assert_eq!(classify(Path::new("README")), MediaKind::Other);
    }
}
