//! Where does a file go? Routing walks the tree from the root and, at each
//! level, takes the first folder whose rule accepts the file.

use crate::{Field, Filter, FolderId, Rule, Structure};
use betty_media::{MediaKind, PhotoFormat};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    Horizontal,
    Vertical,
}

/// What Betty knows about a file, read from its name and metadata.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileFacts {
    pub kind: Option<MediaKind>,
    pub photo_format: Option<PhotoFormat>,
    pub camera: Option<String>,
    pub codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f32>,
    pub orientation: Option<Orientation>,
    /// Moment the user put this file in (Ceremony, Party…).
    pub moment: Option<String>,
}

impl Filter {
    pub fn matches(&self, f: &FileFacts) -> bool {
        match self {
            Filter::Kind { kind } => f.kind == Some(*kind),
            Filter::PhotoFormat { format } => f.photo_format == Some(*format),
            Filter::Orientation { orientation } => f.orientation == Some(*orientation),
            Filter::FrameRate { min, max } => f.fps.is_some_and(|fps| {
                min.is_none_or(|m| fps >= m - 0.01) && max.is_none_or(|m| fps < m - 0.01)
            }),
            Filter::Camera { name } => f.camera.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(name)),
            Filter::Codec { name } => f.codec.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(name)),
        }
    }
}

fn field_value(field: Field, f: &FileFacts) -> Option<String> {
    match field {
        Field::Camera => f.camera.clone(),
        Field::Codec => f.codec.clone(),
        Field::Resolution => Some(format!("{}x{}", f.width?, f.height?)),
        Field::FrameRate => f.fps.map(|fps| {
            let r = (fps * 100.0).round() / 100.0;
            if r.fract() == 0.0 { format!("{}p", r as u32) } else { format!("{r}p") }
        }),
    }
}

/// Base sort, always on: used when the structure is empty or no top-level
/// folder takes the file.
fn base_folder(f: &FileFacts) -> &'static str {
    match f.kind {
        Some(MediaKind::Photo) => "Photo",
        Some(MediaKind::Video) => "Video",
        Some(MediaKind::Audio) => "Audio",
        _ => "Other",
    }
}

/// Relative folder path for a file, as path segments.
pub fn route(s: &Structure, f: &FileFacts) -> Vec<String> {
    route_in(s, f).0
}

/// Like [`route`], plus the deepest folder of the structure the file
/// lands in (`None` when it falls back to the base type folder).
pub fn route_in(s: &Structure, f: &FileFacts) -> (Vec<String>, Option<FolderId>) {
    let mut path = Vec::new();
    let mut level: Option<FolderId> = None;
    loop {
        let mut next = None;
        for child in s.children(level) {
            let accepted = match &child.rule {
                Rule::Fixed => None,
                Rule::Match(filter) => filter.matches(f).then(Vec::new),
                Rule::Manual => f.moment.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(&child.name)).then(Vec::new),
                Rule::SplitBy(field) => field_value(*field, f).map(|v| vec![sanitize(&v)]),
            };
            if let Some(extra) = accepted {
                path.push(child.name.clone());
                path.extend(extra);
                next = Some(child.id);
                break;
            }
        }
        match next {
            Some(id) => level = Some(id),
            None => break,
        }
    }
    if path.is_empty() {
        path.push(base_folder(f).to_string());
    }
    (path, level)
}

fn sanitize(v: &str) -> String {
    v.chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(fps: f32, cam: &str) -> FileFacts {
        FileFacts { kind: Some(MediaKind::Video), fps: Some(fps), camera: Some(cam.into()), ..Default::default() }
    }

    #[test]
    fn empty_structure_sorts_by_type() {
        let s = Structure::new();
        assert_eq!(route(&s, &video(25.0, "S1 II")), vec!["Video"]);
        let photo = FileFacts { kind: Some(MediaKind::Photo), ..Default::default() };
        assert_eq!(route(&s, &photo), vec!["Photo"]);
    }

    #[test]
    fn rules_nest_and_fall_back() {
        let mut s = Structure::new();
        let v = s.add("Video", None, Rule::Match(Filter::Kind { kind: MediaKind::Video })).unwrap();
        let cam = s.add("Cameras", Some(v), Rule::SplitBy(Field::Camera)).unwrap();
        s.add("Slow", Some(cam), Rule::Match(Filter::FrameRate { min: Some(50.0), max: None })).unwrap();
        s.add("Export", None, Rule::Fixed).unwrap();

        assert_eq!(route(&s, &video(100.0, "S1 II")), vec!["Video", "Cameras", "S1 II", "Slow"]);
        assert_eq!(route(&s, &video(25.0, "S1 II")), vec!["Video", "Cameras", "S1 II"]);
        let photo = FileFacts { kind: Some(MediaKind::Photo), ..Default::default() };
        assert_eq!(route(&s, &photo), vec!["Photo"]);
    }

    #[test]
    fn manual_folders_take_assigned_files() {
        let mut s = Structure::new();
        let p = s.add("Photo", None, Rule::Match(Filter::Kind { kind: MediaKind::Photo })).unwrap();
        s.add("Ceremony", Some(p), Rule::Manual).unwrap();
        let v = s.add("Video", None, Rule::Match(Filter::Kind { kind: MediaKind::Video })).unwrap();
        s.add("Ceremony", Some(v), Rule::Manual).unwrap();
        let mut f = video(50.0, "S1 II");
        assert_eq!(route(&s, &f), vec!["Video"]);
        f.moment = Some("ceremony".into());
        assert_eq!(route(&s, &f), vec!["Video", "Ceremony"]);
        let photo = FileFacts { kind: Some(MediaKind::Photo), moment: Some("Ceremony".into()), ..Default::default() };
        assert_eq!(route(&s, &photo), vec!["Photo", "Ceremony"]);
    }

    #[test]
    fn frame_rate_tolerates_ntsc() {
        let slow = Filter::FrameRate { min: Some(50.0), max: None };
        assert!(slow.matches(&video(59.94, "x")));
        assert!(slow.matches(&video(50.0, "x")));
        assert!(!slow.matches(&video(29.97, "x")));
        assert_eq!(field_value(Field::FrameRate, &video(23.976, "x")).unwrap(), "23.98p");
        assert_eq!(field_value(Field::FrameRate, &video(100.0, "x")).unwrap(), "100p");
    }
}
