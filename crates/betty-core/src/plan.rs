//! Turns a scan and the folder structure into what the interface shows
//! (files, counts, moments) and into a copy job.

use crate::{CommandError, Engine};
use betty_copy::{Item, Job};
use betty_detect::{Scan, ScannedFile};
use betty_media::{photo_format, MediaKind};
use betty_structure::{clean_name, route_in, FileFacts, FolderId, Structure};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanArgs {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub dests: Vec<PathBuf>,
    /// Sony XML and other sidecars follow their clip. On by default.
    #[serde(default = "yes")]
    pub sidecars: bool,
    /// Camera system files (PANA_GRP…). Off by default.
    #[serde(default)]
    pub other: bool,
}

fn yes() -> bool {
    true
}

pub fn key(f: &ScannedFile) -> String {
    f.path.to_string_lossy().replace('\\', "/")
}

pub fn is_media(f: &ScannedFile) -> bool {
    matches!(f.kind, MediaKind::Photo | MediaKind::Video | MediaKind::Audio)
}

fn facts(f: &ScannedFile, s: &Structure) -> FileFacts {
    FileFacts {
        kind: Some(f.kind),
        photo_format: photo_format(&f.path),
        moment: s.moments.get(&key(f)).cloned(),
        ..Default::default()
    }
}

/// Where a file goes, and the deepest structure folder it lands in.
pub fn place(scan: &Scan, s: &Structure, i: usize) -> (PathBuf, Option<FolderId>) {
    let f = &scan.files[i];
    let owner = match f.kind {
        MediaKind::Sidecar => f.sidecar_of.map(|m| &scan.files[m]).unwrap_or(f),
        _ => f,
    };
    let (segments, folder) = route_in(s, &facts(owner, s));
    let mut rel: PathBuf = segments.iter().collect();
    if let Some(name) = f.path.file_name() {
        rel.push(name);
    }
    (rel, folder)
}

/// Files that will be copied, with where each one goes.
pub fn routes(scan: &Scan, s: &Structure, a: &PlanArgs) -> Vec<(usize, PathBuf)> {
    let excluded = |f: &ScannedFile| s.excluded.contains(&key(f));
    scan.files
        .iter()
        .enumerate()
        .filter(|(_, f)| match f.kind {
            MediaKind::Sidecar => a.sidecars && !f.sidecar_of.is_some_and(|m| excluded(&scan.files[m])),
            MediaKind::Other => a.other,
            _ => !excluded(f),
        })
        .map(|(i, _)| (i, place(scan, s, i).0))
        .collect()
}

/// Number of included media files per structure folder (a folder counts
/// the files of its sub-folders too).
pub fn counts(scan: &Scan, s: &Structure) -> BTreeMap<FolderId, usize> {
    let mut out = BTreeMap::new();
    for (i, f) in scan.files.iter().enumerate() {
        if !is_media(f) || s.excluded.contains(&key(f)) {
            continue;
        }
        if let (_, Some(folder)) = place(scan, s, i) {
            for a in s.ancestors(folder) {
                *out.entry(a).or_insert(0) += 1;
            }
        }
    }
    out
}

impl Engine {
    /// The copy job for the current card, structure and options.
    pub fn copy_job(&self, args: serde_json::Value) -> Result<Job, CommandError> {
        let a: PlanArgs = serde_json::from_value(args)?;
        let scan = self.scan.as_ref().ok_or(CommandError::State("no card"))?;
        let project = PathBuf::from(clean_name(&a.project)?);
        if a.dests.is_empty() {
            return Err(CommandError::State("no destination"));
        }
        let s = self.editor.structure();
        let items = routes(scan, s, &a)
            .into_iter()
            .map(|(i, rel)| {
                let f = &scan.files[i];
                Item { src: scan.root.join(&f.path), rel: project.join(rel), size: f.size }
            })
            .collect();
        let dirs = s.dirs().into_iter().map(|d| project.join(d.iter().collect::<PathBuf>())).collect();
        Ok(Job { items, dests: a.dests, project, dirs })
    }
}

/// `YYYY-MM-DD` from the oldest photo, video or audio file, else today.
pub fn suggested_project(scan: &Scan) -> String {
    let oldest = scan.files.iter().filter(|f| is_media(f)).filter_map(|f| f.modified).min();
    let day = oldest
        .and_then(|s| Local.timestamp_opt(s as i64, 0).single())
        .unwrap_or_else(Local::now);
    day.format("%Y-%m-%d").to_string()
}

/// A run of files shot close together. A gap longer than the threshold
/// starts a new group: that is a suggested cut.
#[derive(Debug, Serialize)]
pub struct Group {
    pub start: u64,
    pub end: u64,
    pub files: Vec<String>,
}

pub fn groups(scan: &Scan, gap_minutes: u64) -> Vec<Group> {
    let mut media: Vec<(u64, String)> = scan
        .files
        .iter()
        .filter(|f| is_media(f))
        .filter_map(|f| Some((f.modified?, key(f))))
        .collect();
    media.sort();
    let mut out: Vec<Group> = Vec::new();
    for (t, k) in media {
        match out.last_mut() {
            Some(g) if t.saturating_sub(g.end) <= gap_minutes * 60 => {
                g.end = t;
                g.files.push(k);
            }
            _ => out.push(Group { start: t, end: t, files: vec![k] }),
        }
    }
    out
}
