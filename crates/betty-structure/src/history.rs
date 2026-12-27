//! Undo, redo and clear. Every edit goes through `Editor::apply`, which
//! keeps a snapshot of the structure before the change. A structure is a
//! few hundred bytes, so snapshots are cheaper and safer than inverse ops.

use crate::{Error, FolderId, Rule, Structure};
use serde::{Deserialize, Serialize};

const MAX_HISTORY: usize = 500;

/// One edit of the structure. Serializable, so the UI sends it as data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    Add { name: String, parent: Option<FolderId>, rule: Rule },
    Rename { id: FolderId, name: String },
    /// Rename a moment everywhere (its folders and its files).
    RenameMoment { from: String, to: String },
    SetRule { id: FolderId, rule: Rule },
    Remove { id: FolderId },
    Move { id: FolderId, parent: Option<FolderId> },
    /// Create a moment (its folders), optionally putting files in it.
    AddMoment { name: String, #[serde(default)] files: Vec<crate::FileKey> },
    /// Put files in a moment (`None`: take them out).
    Assign { files: Vec<crate::FileKey>, moment: Option<String> },
    /// Keep files in the copy or leave them out.
    Include { files: Vec<crate::FileKey>, include: bool },
    /// Start over: no folders, no moments, every file included.
    Clear,
    /// Replace everything with a preset.
    Load { structure: Structure },
}

#[derive(Debug, Default)]
pub struct Editor {
    current: Structure,
    undo: Vec<Structure>,
    redo: Vec<Structure>,
}

impl Editor {
    pub fn new(start: Structure) -> Self {
        Self { current: start, ..Default::default() }
    }

    pub fn structure(&self) -> &Structure {
        &self.current
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applies an edit. On error nothing changes and history is untouched.
    pub fn apply(&mut self, op: Op) -> Result<Option<FolderId>, Error> {
        let mut next = self.current.clone();
        let created = match op {
            Op::Add { name, parent, rule } => Some(next.add(&name, parent, rule)?),
            Op::Rename { id, name } => next.rename(id, &name).map(|_| None)?,
            Op::RenameMoment { from, to } => next.rename_moment(&from, &to).map(|_| None)?,
            Op::SetRule { id, rule } => next.set_rule(id, rule).map(|_| None)?,
            Op::Remove { id } => next.remove(id).map(|_| None)?,
            Op::Move { id, parent } => next.move_to(id, parent).map(|_| None)?,
            Op::AddMoment { name, files } => {
                next.add_moment(&name)?;
                if !files.is_empty() {
                    next.assign(&files, Some(&name))?;
                }
                None
            }
            Op::Assign { files, moment } => next.assign(&files, moment.as_deref()).map(|_| None)?,
            Op::Include { files, include } => {
                next.include(&files, include);
                None
            }
            Op::Clear => {
                next = Structure::new();
                None
            }
            Op::Load { structure } => {
                let (moments, excluded) = (std::mem::take(&mut next.moments), std::mem::take(&mut next.excluded));
                next = structure;
                next.moments = moments;
                next.excluded = excluded;
                next.reindex();
                None
            }
        };
        if next != self.current {
            self.undo.push(std::mem::replace(&mut self.current, next));
            if self.undo.len() > MAX_HISTORY {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        Ok(created)
    }

    /// Another card: what was decided file by file belongs to the last one,
    /// and two cards of a camera can hold the same file names. Folders stay.
    pub fn forget_files(&mut self) {
        for s in self.undo.iter_mut().chain(&mut self.redo).chain([&mut self.current]) {
            s.moments.clear();
            s.excluded.clear();
        }
        // Edits that were only about files are now empty steps.
        self.undo.dedup();
        self.undo.pop_if(|s| *s == self.current);
        self.redo.dedup();
        self.redo.pop_if(|s| *s == self.current);
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.current, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.current, next));
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_then_undo_restores_everything() {
        let mut e = Editor::default();
        let v = e.apply(Op::Add { name: "Video".into(), parent: None, rule: Rule::Fixed }).unwrap().unwrap();
        e.apply(Op::Add { name: "Slow".into(), parent: Some(v), rule: Rule::Fixed }).unwrap();
        let before = e.structure().clone();
        e.apply(Op::Clear).unwrap();
        assert!(e.structure().is_empty());
        assert!(e.undo());
        assert_eq!(e.structure(), &before);
        assert!(e.redo());
        assert!(e.structure().is_empty());
    }

    #[test]
    fn failed_edit_leaves_history_alone() {
        let mut e = Editor::default();
        assert!(e.apply(Op::Remove { id: 42 }).is_err());
        assert!(!e.can_undo());
        e.apply(Op::Clear).unwrap(); // no change: nothing recorded
        assert!(!e.can_undo());
    }

    #[test]
    fn moments_go_under_each_type_folder() {
        use crate::{Filter, Rule};
        use betty_media::MediaKind;
        let mut e = Editor::default();
        e.apply(Op::Add { name: "Photo".into(), parent: None, rule: Rule::Match(Filter::Kind { kind: MediaKind::Photo }) }).unwrap();
        e.apply(Op::Add { name: "Video".into(), parent: None, rule: Rule::Match(Filter::Kind { kind: MediaKind::Video }) }).unwrap();
        e.apply(Op::AddMoment { name: "Ceremony".into(), files: vec!["A.MOV".into()] }).unwrap();
        let s = e.structure();
        assert_eq!(s.folders.len(), 4);
        assert_eq!(s.moments["A.MOV"], "Ceremony");
        assert_eq!(s.moment_names(), vec!["Ceremony"]);
        // Renaming a moment folder renames the moment only once no folder keeps the old name.
        let ids: Vec<_> = s.folders.iter().filter(|f| f.name == "Ceremony").map(|f| f.id).collect();
        e.apply(Op::Rename { id: ids[0], name: "Church".into() }).unwrap();
        assert_eq!(e.structure().moments["A.MOV"], "Ceremony");
        e.apply(Op::Rename { id: ids[1], name: "Church".into() }).unwrap();
        assert_eq!(e.structure().moments["A.MOV"], "Church");
        e.apply(Op::RenameMoment { from: "Church".into(), to: "Mairie".into() }).unwrap();
        assert_eq!(e.structure().moments["A.MOV"], "Mairie");
        assert!(e.structure().folders.iter().filter(|f| f.rule == Rule::Manual).all(|f| f.name == "Mairie"));
        e.undo();
        assert_eq!(e.structure().moments["A.MOV"], "Church");
        e.apply(Op::Clear).unwrap();
        assert!(e.structure().moments.is_empty());
    }

    #[test]
    fn new_edit_drops_redo() {
        let mut e = Editor::default();
        e.apply(Op::Add { name: "A".into(), parent: None, rule: Rule::Fixed }).unwrap();
        e.undo();
        assert!(e.can_redo());
        e.apply(Op::Add { name: "B".into(), parent: None, rule: Rule::Fixed }).unwrap();
        assert!(!e.can_redo());
    }
}
