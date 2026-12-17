//! Built-in presets. A preset is only a starting structure: once loaded,
//! every folder can be renamed, moved or removed, and Undo brings back
//! what was there before.

use betty_media::{MediaKind, PhotoFormat};
use betty_structure::{Filter, Rule, Structure};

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
            for parent in [photo, video] {
                for m in moments {
                    s.add(m, Some(parent), Rule::Manual).ok()?;
                }
            }
            s.add("Audio", None, kind(MediaKind::Audio)).ok()?;
        }
        "party" => {
            s.add("RAW", Some(photo), Rule::Match(Filter::PhotoFormat { format: PhotoFormat::Raw })).ok()?;
            s.add("JPEG", Some(photo), Rule::Match(Filter::PhotoFormat { format: PhotoFormat::Jpeg })).ok()?;
            s.add(n("Slow shutter", "Slow shutter"), Some(photo), Rule::Manual).ok()?;
            s.add(n("Slow motion", "Ralenti"), Some(video), Rule::Match(Filter::FrameRate { min: Some(50.0), max: None })).ok()?;
        }
        "live" => {
            for m in [
                n("Garden", "Jardin"),
                n("Court", "Cour"),
                n("Back", "Fond"),
                n("Handheld", "Mobile"),
                n("Crane", "Grue"),
                "Dolly",
                "Keyshot",
            ] {
                s.add(m, Some(video), Rule::Manual).ok()?;
            }
            s.add("Audio", None, kind(MediaKind::Audio)).ok()?;
        }
        _ => return None,
    }
    s.add("Export", None, Rule::Fixed).ok()?;
    Some(s)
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
