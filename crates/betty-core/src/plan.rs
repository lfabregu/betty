//! Turns a scan and the folder structure into a copy plan.

use crate::{CommandError, Engine};
use betty_copy::{Item, Job};
use betty_detect::{Scan, ScannedFile};
use betty_media::{photo_format, MediaKind};
use betty_structure::{clean_name, route, FileFacts, Structure};
use chrono::{Local, TimeZone};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanArgs {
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

fn facts(f: &ScannedFile) -> FileFacts {
    FileFacts { kind: Some(f.kind), photo_format: photo_format(&f.path), ..Default::default() }
}

/// Where each file goes, relative to the project folder.
pub fn routes(scan: &Scan, s: &Structure, a: &PlanArgs) -> Vec<(usize, PathBuf)> {
    let mut out = Vec::new();
    for (i, f) in scan.files.iter().enumerate() {
        let owner = match f.kind {
            MediaKind::Sidecar if !a.sidecars => continue,
            MediaKind::Sidecar => f.sidecar_of.map(|m| &scan.files[m]).unwrap_or(f),
            MediaKind::Other if !a.other => continue,
            _ => f,
        };
        let mut rel: PathBuf = route(s, &facts(owner)).iter().collect();
        if let Some(name) = f.path.file_name() {
            rel.push(name);
        }
        out.push((i, rel));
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
        let items = routes(scan, self.editor.structure(), &a)
            .into_iter()
            .map(|(i, rel)| {
                let f = &scan.files[i];
                Item { src: scan.root.join(&f.path), rel: project.join(rel), size: f.size }
            })
            .collect();
        Ok(Job { items, dests: a.dests, project })
    }
}

/// `YYYY-MM-DD` from the oldest photo, video or audio file, else today.
pub fn suggested_project(scan: &Scan) -> String {
    let oldest = scan
        .files
        .iter()
        .filter(|f| matches!(f.kind, MediaKind::Photo | MediaKind::Video | MediaKind::Audio))
        .filter_map(|f| f.modified)
        .min();
    let day = oldest
        .and_then(|s| Local.timestamp_opt(s as i64, 0).single())
        .unwrap_or_else(Local::now);
    day.format("%Y-%m-%d").to_string()
}
