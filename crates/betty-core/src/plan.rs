//! Turns a scan and the folder structure into what the interface shows
//! (files, counts, moments) and into a copy job.

use crate::{CommandError, Engine};
use betty_copy::{Item, Job};
use betty_detect::{Scan, ScannedFile};
use betty_media::{photo_format, MediaKind};
use betty_structure::{clean_name, route_full, snake, FileFacts, FolderId, Route, Rule, Structure};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
    /// Delete the last copy of this session before copying.
    #[serde(default)]
    pub replace: bool,
    /// Copy these files only (keys). Without it, the whole card.
    #[serde(default)]
    pub only: Option<BTreeSet<String>>,
}

impl PlanArgs {
    /// The file is part of what the user asked for.
    pub fn picked(&self, key: &str) -> bool {
        self.only.as_ref().is_none_or(|o| o.contains(key))
    }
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
    /// Kinds of media to copy; sidecars follow their clip.
    #[serde(default = "yes")]
    pub photo: bool,
    #[serde(default = "yes")]
    pub video: bool,
    #[serde(default = "yes")]
    pub audio: bool,
    /// Files the camera writes with a clip (Sony XML, thumbnails…), kept
    /// in a folder of their own next to the rushes.
    #[serde(default = "yes")]
    pub sidecars: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { by_camera: true, lang: String::new(), photo: true, video: true, audio: true, sidecars: true }
    }
}

impl Options {
    pub fn wants(&self, kind: MediaKind) -> bool {
        match kind {
            MediaKind::Photo => self.photo,
            MediaKind::Video => self.video,
            MediaKind::Audio => self.audio,
            _ => true,
        }
    }
}

/// Everything routing needs: the card, its cameras, the structure, the options.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub scan: &'a Scan,
    pub cameras: &'a [Option<String>],
    pub s: &'a Structure,
    pub opts: &'a Options,
    /// The structure decides what is copied (computed once per command).
    pub sorts: bool,
}

impl Engine {
    pub(crate) fn ctx(&self) -> Result<Ctx<'_>, CommandError> {
        let s = self.editor.structure();
        Ok(Ctx {
            scan: self.scan.as_ref().ok_or(CommandError::State("no card"))?,
            cameras: &self.cameras,
            s,
            opts: &self.options,
            sorts: sorts(s),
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
    let (rel, r) = place_full(c, i);
    (rel, r.folder)
}

fn place_full(c: &Ctx, i: usize) -> (PathBuf, Route) {
    let f = &c.scan.files[i];
    let owner = match f.kind {
        MediaKind::Sidecar => f.sidecar_of.unwrap_or(i),
        _ => i,
    };
    let facts = facts(c, owner);
    let r = route_full(c.s, &facts);
    let fr = c.opts.lang == "fr";
    // Folders are written in snake_case; the file keeps its own name.
    let mut rel: PathBuf = if r.folder.is_none() {
        r.path.iter().map(|x| snake(base_name(x, fr))).collect()
    } else {
        r.path.iter().map(|x| snake(x)).collect()
    };
    // With no structure, files are sorted by type then camera. A structure
    // places cameras with its own "Camera" block.
    if c.opts.by_camera && c.s.folders.is_empty() {
        if let Some(cam) = &facts.camera {
            rel.push(snake(cam));
        }
    }
    // A camera's extra files go apart, so the rush folder holds only
    // rushes. XMP stays next to its photo: Lightroom reads it there.
    if f.kind == MediaKind::Sidecar && !f.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xmp")) {
        rel.push(if fr { "annexes" } else { "sidecars" });
    }
    if let Some(name) = f.path.file_name() {
        rel.push(name);
    }
    (rel, r)
}

/// When the structure sorts by type or field, only files that have a
/// folder in it are copied (a preset with just "Rushes · videos" copies the
/// videos). With no sorting folder, everything goes to the base folders.
pub fn placed(c: &Ctx, folder: Option<FolderId>) -> bool {
    !c.sorts || folder.is_some()
}

/// The structure decides what is copied (it has type or filter folders).
/// A camera block only sorts: files without a camera are still copied.
pub fn sorts(s: &Structure) -> bool {
    s.folders.iter().any(|f| matches!(f.rule, Rule::Match(_)))
}

/// The Photo / Video / Audio switches apply only without a sorting
/// structure: a preset decides on its own, never both at once.
pub fn wants(c: &Ctx, kind: MediaKind) -> bool {
    c.sorts || c.opts.wants(kind)
}

/// Files that will be copied, with where each one goes.
pub fn routes(c: &Ctx, a: &PlanArgs) -> Vec<(usize, PathBuf)> {
    let (scan, s) = (c.scan, c.s);
    let excluded = |f: &ScannedFile| {
        let k = key(f);
        !a.picked(&k) || s.excluded.contains(&k) || !wants(c, f.kind)
    };
    scan.files
        .iter()
        .enumerate()
        .filter(|(_, f)| match f.kind {
            // A card's own index files (MEDIAPRO.XML…) belong to no clip:
            // they go with the camera system files, off by default.
            MediaKind::Sidecar => match f.sidecar_of {
                Some(m) => a.sidecars && c.opts.sidecars && !excluded(&scan.files[m]),
                None => a.other,
            },
            MediaKind::Other => a.other,
            _ => !excluded(f),
        })
        .filter_map(|(i, _)| {
            // Routed once per file.
            let (rel, folder) = place(c, i);
            placed(c, folder).then_some((i, rel))
        })
        .collect()
}

/// Number of included media files per structure folder (a folder counts
/// the files of its sub-folders too).
pub fn counts(c: &Ctx) -> BTreeMap<FolderId, usize> {
    let (scan, s) = (c.scan, c.s);
    let mut out = BTreeMap::new();
    for (i, f) in scan.files.iter().enumerate() {
        if !is_media(f) || !wants(c, f.kind) || s.excluded.contains(&key(f)) {
            continue;
        }
        // Only the route: no file path to build.
        let r = route_full(s, &facts(c, i));
        if c.sorts && r.folder.is_none() {
            continue;
        }
        for a in r.folder.map(|x| s.ancestors(x)).unwrap_or_default().into_iter().chain(r.tails) {
            *out.entry(a).or_insert(0) += 1;
        }
    }
    out
}

/// The last copy of this session: to resume it, or to replace it.
#[derive(Debug, Clone)]
pub struct LastCopy {
    /// The name typed for it (empty if none).
    pub name: String,
    pub folder: PathBuf,
    pub dests: Vec<PathBuf>,
    /// Finished and verified. If not, copying again resumes it.
    pub done: bool,
    /// Added to an existing dérush: never deleted by "Replace".
    pub added: bool,
    /// The files it was limited to, if any.
    pub only: Option<BTreeSet<String>>,
}

/// "Add to dérush…": the folder this card goes into, and what it remembers.
#[derive(Debug, Clone)]
pub struct AddTo {
    /// Drive or folder that holds the dérush.
    pub root: PathBuf,
    /// The dérush folder's name.
    pub name: String,
    pub key: crate::derush::Key,
}

/// `<name>_YYYY-MM-DD_HHhMM` at the time of the copy. Without a name, the
/// camera goes first (`Panasonic_DC-S1M2_…`, `Multi_…` for several), so
/// three cards copied one after the other are told apart at a glance.
fn stamped(name: &str, camera: Option<&str>) -> Result<String, CommandError> {
    let now = Local::now().format("%Y-%m-%d_%Hh%M").to_string();
    Ok(snake(&match (name.trim(), camera) {
        ("", None) => now,
        ("", Some(cam)) => format!("{cam}_{now}"),
        (n, _) => format!("{}_{now}", clean_name(n)?),
    }))
}

/// What a copy comes from: the camera of its files, `Multi` for several,
/// else the source's own name (a MixPre, a drive), cleaned for a folder.
fn copy_camera(c: &Ctx, routes: &[(usize, PathBuf)]) -> Option<String> {
    let cams: std::collections::BTreeSet<&str> =
        routes.iter().filter_map(|(i, _)| c.cameras.get(*i)?.as_deref()).collect();
    match cams.len() {
        0 => {
            let name = c.scan.root.file_name()?.to_string_lossy().replace(' ', "_");
            clean_name(&name).ok()
        }
        1 => cams.into_iter().next().map(str::to_string),
        _ => Some("Multi".into()),
    }
}

impl Engine {
    /// The folder a copy to `a.dests` would use. Each copy gets its own
    /// folder, stamped with the computer's clock; only an unfinished copy
    /// is resumed in place.
    /// `routes` is the plan already worked out by the caller (not redone).
    pub(crate) fn copy_folder(&self, a: &PlanArgs, routes: &[(usize, PathBuf)]) -> Result<(PathBuf, bool), CommandError> {
        if let Some(t) = &self.add_to {
            return Ok((PathBuf::from(&t.name), false));
        }
        if let Some(l) = &self.last {
            if !a.replace && !l.done && l.dests == a.dests && l.name == a.project.trim() && l.only == a.only {
                return Ok((l.folder.clone(), true));
            }
        }
        let camera = self.ctx().ok().and_then(|c| copy_camera(&c, routes));
        let name = stamped(&a.project, camera.as_deref())?;
        Ok((PathBuf::from(betty_copy::free_project(&a.dests, &name)), false))
    }

    /// The copy job for the current card, structure and options. With
    /// `replace`, the last copy of this session is deleted first.
    pub fn copy_job(&mut self, args: serde_json::Value) -> Result<Job, CommandError> {
        let mut a: PlanArgs = serde_json::from_value(args)?;
        if let Some(t) = &self.add_to {
            if a.replace {
                return Err(CommandError::State("a dérush another card went into is never replaced"));
            }
            // The dérush's own drive, plus the backup if it holds the same dérush.
            a.dests.retain(|d| d.join(&t.name).is_dir());
            if !a.dests.contains(&t.root) && t.root.join(&t.name).is_dir() {
                a.dests.insert(0, t.root.clone());
            }
        }
        if a.dests.is_empty() {
            return Err(CommandError::State("no destination"));
        }
        self.ctx()?;
        if a.replace {
            if let Some(l) = self.last.take() {
                for d in &l.dests {
                    betty_copy::remove(d, &l.folder)?;
                }
            }
        }
        let planned = routes(&self.ctx()?, &a);
        let (project, _) = self.copy_folder(&a, &planned)?;
        let c = self.ctx()?;
        let (scan, s) = (c.scan, c.s);
        let items = planned
            .into_iter()
            .map(|(i, rel)| {
                let f = &scan.files[i];
                Item { src: scan.root.join(&f.path), rel: project.join(rel), size: f.size }
            })
            .collect();
        let dirs = s.dirs().into_iter().map(|d| project.join(d.iter().map(|x| snake(x)).collect::<PathBuf>())).collect();
        self.last = Some(LastCopy { name: a.project.trim().to_string(), folder: project.clone(), dests: a.dests.clone(), done: false, added: self.add_to.is_some(), only: a.only });
        Ok(Job { items, dests: a.dests, project, dirs })
    }

    /// Called when a copy ends: a verified copy is done; any other is
    /// resumed by the next copy.
    pub fn copy_finished(&mut self, ok: bool) {
        if let Some(l) = &mut self.last {
            l.done = ok;
        }
        if ok {
            self.write_key();
        }
    }

    /// The dérush remembers its structure and moments, so another card can
    /// be added to it later. Never fails a copy: the files are safe anyway.
    fn write_key(&mut self) {
        let (Some(l), Ok(c)) = (&self.last, self.ctx()) else { return };
        let mut cams: Vec<&str> = c.cameras.iter().flatten().map(String::as_str).collect();
        cams.sort_unstable();
        cams.dedup();
        let card = crate::derush::Card {
            source: c.scan.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            camera: (!cams.is_empty()).then(|| cams.join(", ")),
            copied: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        };
        let mut written = None;
        for d in &l.dests {
            let folder = d.join(&l.folder);
            let existing = crate::derush::read(&folder).ok();
            let k = crate::derush::updated(existing, &c, card.clone());
            let _ = crate::derush::write(&folder, &k);
            written.get_or_insert(k);
        }
        if let (Some(t), Some(k)) = (&mut self.add_to, written) {
            t.key = k;
        }
    }

    /// "Add to dérush…": the structure of that dérush comes back, and the
    /// card on screen is sorted into its moments (to check by hand).
    pub(crate) fn open_derush(&mut self, folder: &std::path::Path) -> Result<(), CommandError> {
        let key = crate::derush::read(folder).map_err(|_| CommandError::State("not a Betty dérush (no .betty/derush.json)"))?;
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or(CommandError::State("bad folder"))?;
        let root = folder.parent().map(PathBuf::from).ok_or(CommandError::State("bad folder"))?;
        self.editor.apply(betty_structure::Op::Load { structure: key.structure.clone() })?;
        self.add_to = Some(AddTo { root, name, key });
        self.propose_moments()
    }

    /// Puts the card's blocks into the dérush's moments (undoable).
    pub(crate) fn propose_moments(&mut self) -> Result<(), CommandError> {
        self.sort_card(None)
    }

    /// Sorts the card into the dérush's moments, by order or from one rush
    /// whose moment the user knows. Replaces what was proposed before.
    pub(crate) fn sort_card(&mut self, anchor: Option<(&str, &str)>) -> Result<(), CommandError> {
        let (Some(t), Ok(c)) = (&self.add_to, self.ctx()) else { return Ok(()) };
        let at = match anchor {
            Some((file, moment)) => {
                let t = c.scan.files.iter().find(|f| key(f) == file).and_then(|f| f.modified).ok_or(CommandError::State("no time for this rush"))?;
                Some((t, moment))
            }
            None => None,
        };
        let plan = crate::derush::proposal(&c, &t.key, at);
        let all: Vec<String> = c.scan.files.iter().filter(|f| is_media(f)).map(key).collect();
        self.editor.apply(betty_structure::Op::Assign { files: all, moment: None })?;
        for (moment, files) in plan {
            self.editor.apply(betty_structure::Op::Assign { files, moment: Some(moment) })?;
        }
        Ok(())
    }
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
/// Sound files take their time from the recorder's own clock (bext), not
/// from the file date: a MixPre can date its files in another time zone.
pub fn recorder_clock(scan: &mut Scan) {
    use chrono::TimeZone;
    for f in scan.files.iter_mut().filter(|f| f.kind == MediaKind::Audio) {
        let Some(at) = betty_meta::recorded_at(&scan.root.join(&f.path)) else { continue };
        let Ok(naive) = chrono::NaiveDateTime::parse_from_str(&at, "%Y-%m-%d %H:%M:%S") else { continue };
        if let Some(t) = Local.from_local_datetime(&naive).earliest() {
            f.modified = u64::try_from(t.timestamp()).ok();
        }
    }
}

pub fn cameras(scan: &Scan) -> Vec<Option<String>> {
    use std::collections::HashMap;
    // The clip's metadata file (Sony M01.XML), not its thumbnail or proxy.
    let sidecar_of: HashMap<usize, usize> = scan
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")))
        .filter_map(|(i, f)| Some((f.sidecar_of?, i)))
        .collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A Sony clip has its XML and a thumbnail: the camera comes from the XML.
    #[test]
    fn sony_camera_from_the_xml_not_the_thumbnail() {
        let root = std::env::temp_dir().join(format!("betty-sony-{}", std::process::id()));
        let clip = root.join("PRIVATE/M4ROOT/CLIP");
        let thumbs = root.join("PRIVATE/M4ROOT/THMBNL");
        std::fs::create_dir_all(&clip).unwrap();
        std::fs::create_dir_all(&thumbs).unwrap();
        std::fs::write(clip.join("C8433.MP4"), b"").unwrap();
        std::fs::write(
            clip.join("C8433M01.XML"),
            r#"<NonRealTimeMeta><Device manufacturer="Sony" modelName="PXW-Z200" serialNo="2001746"/></NonRealTimeMeta>"#,
        )
        .unwrap();
        std::fs::write(thumbs.join("C8433T01.JPG"), b"\xFF\xD8").unwrap();
        let scan = betty_detect::scan(&root).unwrap();
        let cams = cameras(&scan);
        let i = scan.files.iter().position(|f| f.path.ends_with("C8433.MP4")).unwrap();
        assert_eq!(cams[i].as_deref(), Some("Sony_PXW-Z200"));

        // The XML and the thumbnail go apart, in the clip's folder.
        let s = Structure::new();
        let opts = Options { lang: "fr".into(), ..Options::default() };
        let c = Ctx { scan: &scan, cameras: &cams, s: &s, opts: &opts, sorts: false };
        let xml = scan.files.iter().position(|f| f.path.ends_with("C8433M01.XML")).unwrap();
        assert_eq!(place(&c, i).0, PathBuf::from("video/sony_pxw_z200/C8433.MP4"));
        assert_eq!(place(&c, xml).0, PathBuf::from("video/sony_pxw_z200/annexes/C8433M01.XML"));
        let args: PlanArgs = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(routes(&c, &args).len(), 3);
        let off = Options { sidecars: false, ..opts.clone() };
        let c = Ctx { opts: &off, ..c };
        assert_eq!(routes(&c, &args).len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }
}
