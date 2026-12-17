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

/// Sorting options that apply to the whole dérush.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    /// Each folder gets one sub-folder per camera (`Panasonic_DC-S1M2`).
    #[serde(default = "yes")]
    pub by_camera: bool,
    /// Language of the base folders (Photo, Vidéo…).
    #[serde(default)]
    pub lang: String,
}

impl Default for Options {
    fn default() -> Self {
        Self { by_camera: true, lang: String::new() }
    }
}

/// Everything routing needs: the card, its cameras, the structure, the options.
pub struct Ctx<'a> {
    pub scan: &'a Scan,
    pub cameras: &'a [Option<String>],
    pub s: &'a Structure,
    pub opts: &'a Options,
}

impl Engine {
    pub(crate) fn ctx(&self) -> Result<Ctx<'_>, CommandError> {
        Ok(Ctx {
            scan: self.scan.as_ref().ok_or(CommandError::State("no card"))?,
            cameras: &self.cameras,
            s: self.editor.structure(),
            opts: &self.options,
        })
    }
}

fn facts(c: &Ctx, i: usize) -> FileFacts {
    let f = &c.scan.files[i];
    FileFacts {
        kind: Some(f.kind),
        photo_format: photo_format(&f.path),
        moment: c.s.moments.get(&key(f)).cloned(),
        camera: c.cameras.get(i).cloned().flatten(),
        ..Default::default()
    }
}

/// Base folders in the interface's language.
fn base_name(segment: &str, fr: bool) -> &str {
    match (segment, fr) {
        ("Video", true) => "Vidéo",
        ("Other", true) => "Autres",
        (s, _) => s,
    }
}

/// Where a file goes, and the deepest structure folder it lands in.
pub fn place(c: &Ctx, i: usize) -> (PathBuf, Option<FolderId>) {
    let f = &c.scan.files[i];
    let owner = match f.kind {
        MediaKind::Sidecar => f.sidecar_of.unwrap_or(i),
        _ => i,
    };
    let facts = facts(c, owner);
    let (segments, folder) = route_in(c.s, &facts);
    let fr = c.opts.lang == "fr";
    let mut rel: PathBuf = if folder.is_none() {
        segments.iter().map(|x| base_name(x, fr)).collect()
    } else {
        segments.iter().collect()
    };
    if c.opts.by_camera {
        if let Some(cam) = &facts.camera {
            rel.push(cam);
        }
    }
    if let Some(name) = f.path.file_name() {
        rel.push(name);
    }
    (rel, folder)
}

/// Files that will be copied, with where each one goes.
pub fn routes(c: &Ctx, a: &PlanArgs) -> Vec<(usize, PathBuf)> {
    let (scan, s) = (c.scan, c.s);
    let excluded = |f: &ScannedFile| s.excluded.contains(&key(f));
    scan.files
        .iter()
        .enumerate()
        .filter(|(_, f)| match f.kind {
            MediaKind::Sidecar => a.sidecars && !f.sidecar_of.is_some_and(|m| excluded(&scan.files[m])),
            MediaKind::Other => a.other,
            _ => !excluded(f),
        })
        .map(|(i, _)| (i, place(c, i).0))
        .collect()
}

/// Number of included media files per structure folder (a folder counts
/// the files of its sub-folders too).
pub fn counts(c: &Ctx) -> BTreeMap<FolderId, usize> {
    let (scan, s) = (c.scan, c.s);
    let mut out = BTreeMap::new();
    for (i, f) in scan.files.iter().enumerate() {
        if !is_media(f) || s.excluded.contains(&key(f)) {
            continue;
        }
        if let (_, Some(folder)) = place(c, i) {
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
        let c = self.ctx()?;
        let (scan, s) = (c.scan, c.s);
        let wanted = clean_name(&a.project)?;
        if a.dests.is_empty() {
            return Err(CommandError::State("no destination"));
        }
        let planned = routes(&c, &a);
        // Never mix two dérushs: an existing folder is reused only to resume
        // this very copy; otherwise the project gets a number.
        let rels: Vec<PathBuf> = planned.iter().map(|(_, r)| r.clone()).collect();
        let project = PathBuf::from(betty_copy::free_project(&a.dests, &wanted, &rels));
        let items = planned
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

/// `YYYY-MM-DD_HHhMM` from the oldest photo, video or audio file, else now:
/// two dérushs of the same day get different names.
pub fn suggested_project(scan: &Scan) -> String {
    let oldest = scan.files.iter().filter(|f| is_media(f)).filter_map(|f| f.modified).min();
    let day = oldest
        .and_then(|s| Local.timestamp_opt(s as i64, 0).single())
        .unwrap_or_else(Local::now);
    day.format("%Y-%m-%d_%Hh%M").to_string()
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

/// Camera folder name of each file (`Panasonic_DC-S1M2`), read once when the
/// card is opened. Two bodies of the same model on one card (told apart by
/// serial number) get `_2`, `_3`…. A RAW, a JPEG or a sidecar without a
/// camera takes the one of its twin or clip.
pub fn cameras(scan: &Scan) -> Vec<Option<String>> {
    use std::collections::HashMap;
    let sidecar_of: HashMap<usize, usize> =
        scan.files.iter().enumerate().filter_map(|(i, f)| Some((f.sidecar_of?, i))).collect();
    let n = scan.files.len();
    let found: Vec<Option<betty_meta::Camera>> = {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new(vec![None; n]);
        std::thread::scope(|t| {
            for _ in 0..4 {
                t.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let f = &scan.files[i];
                    if !is_media(f) {
                        continue;
                    }
                    let side = sidecar_of.get(&i).map(|&k| scan.root.join(&scan.files[k].path));
                    let cam = betty_meta::camera(&scan.root.join(&f.path), side.as_deref());
                    out.lock().unwrap()[i] = cam;
                });
            }
        });
        out.into_inner().unwrap()
    };
    // Same model, several serials: number them in order of appearance.
    let mut serials: HashMap<String, Vec<String>> = HashMap::new();
    for c in found.iter().flatten() {
        if let Some(sn) = &c.serial {
            let list = serials.entry(c.folder()).or_default();
            if !list.contains(sn) {
                list.push(sn.clone());
            }
        }
    }
    let mut names: Vec<Option<String>> = found
        .iter()
        .map(|c| {
            let c = c.as_ref()?;
            let base = c.folder();
            let k = c.serial.as_ref().and_then(|sn| serials.get(&base)?.iter().position(|x| x == sn)).unwrap_or(0);
            Some(if k == 0 { base } else { format!("{base}_{}", k + 1) })
        })
        .collect();
    // Twins and sidecars follow: JPEG ↔ RAW of the same shot.
    let stem = |f: &ScannedFile| f.path.with_extension("").to_string_lossy().to_ascii_uppercase();
    let by_stem: HashMap<String, String> = scan
        .files
        .iter()
        .zip(&names)
        .filter_map(|(f, n)| Some((stem(f), n.clone()?)))
        .collect();
    for (i, f) in scan.files.iter().enumerate() {
        if names[i].is_none() {
            names[i] = match f.sidecar_of {
                Some(m) => names[m].clone(),
                None if is_media(f) => by_stem.get(&stem(f)).cloned(),
                None => None,
            };
        }
    }
    names
}
