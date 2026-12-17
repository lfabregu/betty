//! The project's folder structure.
//!
//! A structure is a tree of folders. Each folder has a name and a rule
//! that says which files go in it. Nothing here touches the disk: the
//! structure is a plan, applied only when the copy starts. That is what
//! makes undo, redo and clear free and safe.

mod history;
mod route;

pub use history::{Editor, Op};
pub use route::{route, FileFacts, Orientation};

use betty_media::{MediaKind, PhotoFormat};
use serde::{Deserialize, Serialize};

pub type FolderId = u32;

/// Which files a folder takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Rule {
    /// A plain folder: files never land here by rule (Export, Edit…).
    Fixed,
    /// Takes the files that match a filter.
    Match(Filter),
    /// Makes one sub-folder per value of a field (one per camera…).
    SplitBy(Field),
    /// Filled by hand (moments, scenes, camera positions).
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
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("folder {0} not found")]
    NotFound(FolderId),
    #[error("a folder cannot be moved inside itself")]
    Cycle,
    #[error("folder name is empty or invalid")]
    BadName,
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
        self.get_mut(id)?.name = name;
        Ok(())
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
