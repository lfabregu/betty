//! Built-in presets. A preset is only a starting structure: once loaded,
//! every folder can be renamed, moved or removed, and Undo brings back
//! what was there before.

use betty_media::{MediaKind, PhotoFormat};
use betty_structure::{Field, Filter, Rule, Structure};

pub struct Preset {
    pub id: &'static str,
    pub en: &'static str,
    pub fr: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset { id: "wedding", en: "Wedding", fr: "Mariage" },
    Preset { id: "party", en: "Party", fr: "Soirée" },
    Preset { id: "live", en: "Live show", fr: "Captation" },
];

const CAMERA: Rule = Rule::SplitBy { by: Field::Camera };

fn kind(k: MediaKind) -> Rule {
    Rule::Match(Filter::Kind { kind: k })
}

pub fn build(id: &str, fr: bool) -> Option<Structure> {
    let n = |en: &'static str, f: &'static str| if fr { f } else { en };
    let mut s = Structure::new();
    let photo = s.add(n("Photo", "Photo"), None, kind(MediaKind::Photo)).ok()?;
    let video = s.add(n("Video", "Vidéo"), None, kind(MediaKind::Video)).ok()?;
    match id {
        "wedding" => {
            let moments = [
                n("Preparations", "Préparatifs"),
                n("Ceremony", "Cérémonie"),
                n("Couple", "Couple"),
                n("Cocktail", "Cocktail"),
                n("Party", "Soirée"),
            ];
            // Moment, then camera: Video/Ceremony/<camera>.
            for parent in [photo, video] {
                for m in moments {
                    s.add(m, Some(parent), Rule::Manual).ok()?;
                }
                s.add(n("Camera", "Caméra"), Some(parent), CAMERA).ok()?;
            }
            s.add("Audio", None, kind(MediaKind::Audio)).ok()?;
        }
        "party" => {
            s.add("RAW", Some(photo), Rule::Match(Filter::PhotoFormat { format: PhotoFormat::Raw })).ok()?;
            s.add("JPEG", Some(photo), Rule::Match(Filter::PhotoFormat { format: PhotoFormat::Jpeg })).ok()?;
            s.add(n("Slow shutter", "Slow shutter"), Some(photo), Rule::Manual).ok()?;
            s.add(n("Slow motion", "Ralenti"), Some(video), Rule::Match(Filter::FrameRate { min: Some(50.0), max: None })).ok()?;
            for parent in [photo, video] {
                s.add(n("Camera", "Caméra"), Some(parent), CAMERA).ok()?;
            }
        }
        "live" => {
            // Camera, then moment: Video/<camera>/Garden.
            let cam = s.add(n("Camera", "Caméra"), Some(video), CAMERA).ok()?;
            for m in [
                n("Garden", "Jardin"),
                n("Court", "Cour"),
                n("Back", "Fond"),
                n("Handheld", "Mobile"),
                n("Crane", "Grue"),
                "Dolly",
                "Keyshot",
            ] {
                s.add(m, Some(cam), Rule::Manual).ok()?;
            }
            s.add("Audio", None, kind(MediaKind::Audio)).ok()?;
        }
        _ => return None,
    }
    s.add("Export", None, Rule::Fixed).ok()?;
    Some(s)
}

// The user's presets: `<dir>/<name>.json`, folders only (no files, no moments).

use std::path::Path;

fn no_dir() -> std::io::Error {
    std::io::Error::other("no preset folder")
}

pub fn user_names(dir: Option<&Path>) -> Vec<String> {
    let mut out: Vec<String> = dir
        .and_then(|d| std::fs::read_dir(d).ok())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    (p.extension()? == "json").then(|| p.file_stem()?.to_str().map(String::from))?
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|n| n.to_lowercase());
    out
}

pub fn save_user(dir: Option<&Path>, name: &str, s: &Structure) -> std::io::Result<()> {
    let dir = dir.ok_or_else(no_dir)?;
    std::fs::create_dir_all(dir)?;
    let mut s = s.clone();
    s.moments.clear();
    s.excluded.clear();
    let json = serde_json::to_string_pretty(&s).map_err(std::io::Error::other)?;
    std::fs::write(dir.join(format!("{name}.json")), json)
}

pub fn load_user(dir: Option<&Path>, name: &str) -> std::io::Result<Structure> {
    let dir = dir.ok_or_else(no_dir)?;
    let json = std::fs::read_to_string(dir.join(format!("{name}.json")))?;
    serde_json::from_str(&json).map_err(std::io::Error::other)
}

/// Writes a preset (built-in or mine) to a file to share it.
pub fn export(s: &Structure, path: &Path) -> std::io::Result<()> {
    let mut s = s.clone();
    s.moments.clear();
    s.excluded.clear();
    std::fs::write(path, serde_json::to_string_pretty(&s).map_err(std::io::Error::other)?)
}

/// Adds a shared preset file to my presets. Its name comes from the file
/// name; an existing preset with that name is kept and the new one gets
/// a number.
pub fn import(dir: Option<&Path>, path: &Path) -> std::io::Result<String> {
    let json = std::fs::read_to_string(path)?;
    let mut s: Structure = serde_json::from_str(&json).map_err(|_| std::io::Error::other("not a Betty preset"))?;
    s.reindex();
    let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or("Preset");
    let base = betty_structure::clean_name(stem.trim_end_matches(".betty")).unwrap_or_else(|_| "Preset".into());
    let taken = user_names(dir);
    let mut name = base.clone();
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = format!("{base} {n}");
        n += 1;
    }
    save_user(dir, &name, &s)?;
    Ok(name)
}

pub fn delete_user(dir: Option<&Path>, name: &str) -> std::io::Result<()> {
    std::fs::remove_file(dir.ok_or_else(no_dir)?.join(format!("{name}.json")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_preset_builds() {
        for p in super::PRESETS {
            assert!(super::build(p.id, true).is_some());
            assert!(super::build(p.id, false).is_some());
        }
    }
}
