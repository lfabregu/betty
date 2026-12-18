//! The project's folder structure.
//!
//! A structure is a tree of folders. Each folder has a name and a rule
//! that says which files go in it. Nothing here touches the disk: the
//! structure is a plan, applied only when the copy starts. That is what
//! makes undo, redo and clear free and safe.

mod history;
mod route;

pub use history::{Editor, Op};
pub use route::{route, route_full, route_in, FileFacts, Orientation, Route};

use betty_media::{MediaKind, PhotoFormat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type FolderId = u32;

/// A file, named by its path on the card (`DCIM/101_PANA/P1012771.RW2`).
pub type FileKey = String;

/// Which files a folder takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Rule {
    /// A plain folder: files never land here by rule (Export, Edit…).
    Fixed,
    /// Takes the files that match a filter.
    Match(Filter),
    /// One folder per value of a field (one per camera…). The block itself
    /// makes no folder of its own name. With sub-folders, the value comes
    /// first (`Video/<camera>/Ceremony`); without, it is added at the end of
    /// every path through its parent (`Video/Ceremony/<camera>`).
    SplitBy { by: Field },
    /// Filled by hand: takes the files put in a moment of the same name
    /// (Ceremony, Party…). `Photo/Ceremony` and `Video/Ceremony` both take
    /// the files of the moment "Ceremony".
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "camelCase")]
pub enum Filter {
    Kind { kind: MediaKind },
    PhotoFormat { format: PhotoFormat },
    Orientation { orientation: Orientation },
    /// Frame rate within `[min, max)`. Slow motion is `min: 50`.
    FrameRate { min: Option<f32>, max: Option<f32> },
    Camera { name: String },
    Codec { name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Camera,
    Codec,
    Resolution,
    FrameRate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
    pub parent: Option<FolderId>,
    pub rule: Rule,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    /// Folders in display order. Children follow their parent's order.
    pub folders: Vec<Folder>,
    #[serde(default)]
    next_id: FolderId,
    /// Moment of each file put in one by hand.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub moments: BTreeMap<FileKey, String>,
    /// Files left out of the copy.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub excluded: BTreeSet<FileKey>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("folder {0} not found")]
    NotFound(FolderId),
    #[error("a folder cannot be moved inside itself")]
    Cycle,
    #[error("folder name is empty or invalid")]
    BadName,
    #[error("no moment with that name")]
    NoMoment,
}

impl Structure {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes ids safe after loading a preset from disk.
    pub fn reindex(&mut self) {
        self.next_id = self.folders.iter().map(|f| f.id + 1).max().unwrap_or(0).max(self.next_id);
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    pub fn get(&self, id: FolderId) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn children(&self, parent: Option<FolderId>) -> impl Iterator<Item = &Folder> {
        self.folders.iter().filter(move |f| f.parent == parent)
    }

    pub fn add(&mut self, name: &str, parent: Option<FolderId>, rule: Rule) -> Result<FolderId, Error> {
        let name = clean_name(name)?;
        if let Some(p) = parent {
            self.get(p).ok_or(Error::NotFound(p))?;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.folders.push(Folder { id, name, parent, rule });
        Ok(id)
    }

    pub fn rename(&mut self, id: FolderId, name: &str) -> Result<(), Error> {
        let name = clean_name(name)?;
        let f = self.get_mut(id)?;
        let old = std::mem::replace(&mut f.name, name.clone());
        // Renaming a moment folder renames the moment, unless another
        // folder still carries the old name.
        if f.rule == Rule::Manual && !self.has_moment(&old) {
            for m in self.moments.values_mut().filter(|m| **m == old) {
                *m = name.clone();
            }
        }
        Ok(())
    }

    /// Renames a moment: all its folders and every file in it.
    pub fn rename_moment(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let to = clean_name(to)?;
        if !self.has_moment(from) {
            return Err(Error::NoMoment);
        }
        for f in self.folders.iter_mut().filter(|f| f.rule == Rule::Manual && f.name.eq_ignore_ascii_case(from)) {
            f.name = to.clone();
        }
        for m in self.moments.values_mut().filter(|m| m.eq_ignore_ascii_case(from)) {
            *m = to.clone();
        }
        Ok(())
    }

    /// Moment names: the names of the manual folders, without duplicates.
    pub fn moment_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in self.folders.iter().filter(|f| f.rule == Rule::Manual) {
            if !out.iter().any(|n| n.eq_ignore_ascii_case(&f.name)) {
                out.push(f.name.clone());
            }
        }
        out
    }

    /// Adds a moment: one folder under each top-level type folder
    /// (Photo/Ceremony, Video/Ceremony…), or one at the top if there is none.
    pub fn add_moment(&mut self, name: &str) -> Result<(), Error> {
        let name = clean_name(name)?;
        // Moments go under each type folder, and inside a split block
        // there (Video/<camera>/Ceremony) when it already holds folders.
        let parents: Vec<FolderId> = self
            .children(None)
            .filter(|f| matches!(f.rule, Rule::Match(Filter::Kind { .. })))
            .map(|f| self.moment_level(f.id))
            .collect();
        if parents.is_empty() && !self.children(None).any(|f| f.rule == Rule::Manual && f.name.eq_ignore_ascii_case(&name)) {
            self.add(&name, None, Rule::Manual)?;
        }
        for p in parents {
            if !self.children(Some(p)).any(|f| f.rule == Rule::Manual && f.name.eq_ignore_ascii_case(&name)) {
                self.add(&name, Some(p), Rule::Manual)?;
            }
        }
        Ok(())
    }

    fn moment_level(&self, mut id: FolderId) -> FolderId {
        while let Some(split) = self
            .children(Some(id))
            .find(|f| matches!(f.rule, Rule::SplitBy { .. }) && self.children(Some(f.id)).next().is_some())
        {
            id = split.id;
        }
        id
    }

    fn has_moment(&self, name: &str) -> bool {
        self.folders.iter().any(|f| f.rule == Rule::Manual && f.name.eq_ignore_ascii_case(name))
    }

    /// Puts files in a moment, or takes them out of any with `None`.
    pub fn assign(&mut self, files: &[FileKey], moment: Option<&str>) -> Result<(), Error> {
        match moment {
            Some(m) => {
                let m = clean_name(m)?;
                for f in files {
                    self.moments.insert(f.clone(), m.clone());
                }
            }
            None => {
                for f in files {
                    self.moments.remove(f);
                }
            }
        }
        Ok(())
    }

    pub fn include(&mut self, files: &[FileKey], include: bool) {
        for f in files {
            if include {
                self.excluded.remove(f);
            } else {
                self.excluded.insert(f.clone());
            }
        }
    }

    pub fn set_rule(&mut self, id: FolderId, rule: Rule) -> Result<(), Error> {
        self.get_mut(id)?.rule = rule;
        Ok(())
    }

    /// Removes a folder and everything under it.
    pub fn remove(&mut self, id: FolderId) -> Result<(), Error> {
        self.get(id).ok_or(Error::NotFound(id))?;
        let doomed = self.subtree(id);
        self.folders.retain(|f| !doomed.contains(&f.id));
        // Moments with no folder left are dropped.
        let names = self.moment_names();
        self.moments.retain(|_, m| names.iter().any(|n| n.eq_ignore_ascii_case(m)));
        Ok(())
    }

    pub fn move_to(&mut self, id: FolderId, parent: Option<FolderId>) -> Result<(), Error> {
        self.get(id).ok_or(Error::NotFound(id))?;
        if let Some(p) = parent {
            self.get(p).ok_or(Error::NotFound(p))?;
            if self.subtree(id).contains(&p) {
                return Err(Error::Cycle);
            }
        }
        self.get_mut(id)?.parent = parent;
        Ok(())
    }

    /// The folder and all its parents.
    pub fn ancestors(&self, id: FolderId) -> Vec<FolderId> {
        let mut out = Vec::new();
        let mut cur = self.get(id);
        while let Some(f) = cur {
            out.push(f.id);
            cur = f.parent.and_then(|p| self.get(p));
        }
        out
    }

    /// Every folder to create on disk, as paths. Folders under a
    /// "one per value" rule are made by the files themselves.
    pub fn dirs(&self) -> Vec<Vec<&str>> {
        self.folders
            .iter()
            .filter(|f| !self.ancestors(f.id).iter().any(|a| matches!(self.get(*a).map(|x| &x.rule), Some(Rule::SplitBy { .. }))))
            .map(|f| self.path(f.id))
            .collect()
    }

    /// Folder path from the root, e.g. `["Video", "Ceremony", "Slow"]`.
    pub fn path(&self, id: FolderId) -> Vec<&str> {
        let mut out = Vec::new();
        let mut cur = self.get(id);
        while let Some(f) = cur {
            out.push(f.name.as_str());
            cur = f.parent.and_then(|p| self.get(p));
        }
        out.reverse();
        out
    }

    fn get_mut(&mut self, id: FolderId) -> Result<&mut Folder, Error> {
        self.folders.iter_mut().find(|f| f.id == id).ok_or(Error::NotFound(id))
    }

    fn subtree(&self, id: FolderId) -> Vec<FolderId> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            let cur = out[i];
            out.extend(self.folders.iter().filter(|f| f.parent == Some(cur)).map(|f| f.id));
            i += 1;
        }
        out
    }
}

/// Folder names must be valid on both macOS and Windows.
/// Folder names as Betty writes them on disk: snake_case, no accents, no
/// spaces ("Vidéo" → "video", "Panasonic_DC-S1M2" → "panasonic_dc_s1m2"),
/// safe on macOS, Windows, Linux and network drives. Files keep their name.
pub fn snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
            'æ' => "ae",
            'ç' => "c",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => "o",
            'œ' => "oe",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ý' | 'ÿ' => "y",
            'ß' => "ss",
            c if c.is_ascii_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => "_",
        };
        out.push_str(plain);
    }
    let parts: Vec<&str> = out.split('_').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { "_".to_string() } else { parts.join("_") }
}

pub fn clean_name(name: &str) -> Result<String, Error> {
    let n = name.trim();
    let bad = |c: char| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control();
    if n.is_empty() || n == "." || n == ".." || n.chars().any(bad) || n.ends_with('.') {
        return Err(Error::BadName);
    }
    Ok(n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_are_snake_case() {
        assert_eq!(snake("Vidéo"), "video");
        assert_eq!(snake("Panasonic_DC-S1M2"), "panasonic_dc_s1m2");
        assert_eq!(snake("Cérémonie / Église"), "ceremonie_eglise");
        assert_eq!(snake("2026-12-17_23h55"), "2026_12_17_23h55");
        assert_eq!(snake("Mixpre-6 II"), "mixpre_6_ii");
        assert_eq!(snake("  "), "_");
    }

    #[test]
    fn add_move_remove() {
        let mut s = Structure::new();
        let v = s.add("Video", None, Rule::Match(Filter::Kind { kind: MediaKind::Video })).unwrap();
        let c = s.add("Ceremony", Some(v), Rule::Manual).unwrap();
        let slow = s.add("Slow", Some(c), Rule::Match(Filter::FrameRate { min: Some(50.0), max: None })).unwrap();
        assert_eq!(s.path(slow), vec!["Video", "Ceremony", "Slow"]);
        assert_eq!(s.move_to(v, Some(slow)), Err(Error::Cycle));
        s.remove(c).unwrap();
        assert!(s.get(slow).is_none());
        assert_eq!(s.folders.len(), 1);
    }

    #[test]
    fn names_valid_on_windows() {
        let mut s = Structure::new();
        assert_eq!(s.add("a/b", None, Rule::Fixed), Err(Error::BadName));
        assert_eq!(s.add("CON?", None, Rule::Fixed), Err(Error::BadName));
        assert_eq!(s.add("  ", None, Rule::Fixed), Err(Error::BadName));
        assert!(s.add(" Jardin ", None, Rule::Fixed).is_ok());
    }

    #[test]
    fn rules_serialize_for_presets() {
        let r = Rule::Match(Filter::FrameRate { min: Some(50.0), max: None });
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, r#"{"type":"match","by":"frameRate","min":50.0,"max":null}"#);
        assert_eq!(serde_json::from_str::<Rule>(&json).unwrap(), r);
    }
}
