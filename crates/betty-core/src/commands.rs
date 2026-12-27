//! The command table. One line per command: adding a feature means adding
//! a line here and a small function, never touching the interface's logic.

use crate::{CommandError, Engine};
use betty_structure::Op;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;

type Handler = fn(&mut Engine, Value) -> Result<Value, CommandError>;

pub struct CommandInfo {
    pub name: &'static str,
    pub summary: &'static str,
    pub run: Handler,
}

pub static COMMANDS: &[CommandInfo] = &[
    CommandInfo { name: "commands.list", summary: "List every command", run: list },
    CommandInfo { name: "volumes.list", summary: "List mounted volumes and guess which are cards", run: volumes },
    CommandInfo { name: "card.scan", summary: "Scan a card, read-only: { path }", run: scan },
    CommandInfo { name: "structure.get", summary: "Current folder structure", run: structure },
    CommandInfo { name: "structure.apply", summary: "Edit the structure: an Op as JSON", run: apply },
    CommandInfo { name: "structure.clear", summary: "Start the structure over", run: clear },
    CommandInfo { name: "structure.undo", summary: "Undo the last structure edit", run: undo },
    CommandInfo { name: "structure.redo", summary: "Redo", run: redo },
    CommandInfo { name: "copy.plan", summary: "Where each file will go: { project, only?, sidecars?, other? } (only: keys to copy, else the whole card)", run: plan },
    CommandInfo { name: "presets.list", summary: "Built-in presets: { lang }", run: presets_list },
    CommandInfo { name: "presets.load", summary: "Replace the structure with a preset (undoable): { id, lang }", run: presets_load },
    CommandInfo { name: "presets.save", summary: "Save the current structure as a preset: { name }", run: presets_save },
    CommandInfo { name: "presets.export", summary: "Write a preset to a file to share it: { id, lang, path }", run: presets_export },
    CommandInfo { name: "presets.import", summary: "Add a shared preset file to my presets: { path }", run: presets_import },
    CommandInfo { name: "presets.delete", summary: "Delete one of the user's presets: { id }", run: presets_delete },
    CommandInfo { name: "options.set", summary: "Sorting options: { byCamera, lang }", run: options_set },
    CommandInfo { name: "derush.open", summary: "Add this card to an existing dérush: { path }", run: derush_open },
    CommandInfo { name: "derush.anchor", summary: "Re-sort the card from one rush whose moment is known: { file, moment } (no file: by order)", run: derush_anchor },
    CommandInfo { name: "derush.close", summary: "Back to a new dérush", run: derush_close },
    CommandInfo { name: "volume.eject", summary: "Eject a drive so it can be pulled out: { path }", run: eject },
    CommandInfo { name: "files.list", summary: "Photos, videos and audio of the card, with their folder", run: files },
    CommandInfo { name: "files.path", summary: "Full path of a file on the card: { key }", run: file_path },
    CommandInfo { name: "moments.groups", summary: "Files grouped by time, cut at gaps: { gapMinutes }", run: moment_groups },
];

fn to_value<T: Serialize>(v: T) -> Result<Value, CommandError> {
    Ok(serde_json::to_value(v)?)
}

fn list(_: &mut Engine, _: Value) -> Result<Value, CommandError> {
    Ok(Value::Array(
        COMMANDS.iter().map(|c| json!({ "name": c.name, "summary": c.summary })).collect(),
    ))
}

/// Mounted drives, by name only: nothing on them is opened until the
/// user picks one (that is what keeps macOS from asking for access).
fn volumes(_: &mut Engine, _: Value) -> Result<Value, CommandError> {
    let drives: Vec<_> = betty_detect::mounted()
        .into_iter()
        .map(betty_detect::Volume::unopened)
        // A mounted app installer (.dmg) is never a source; told by its name alone.
        .filter(|v| !v.name.starts_with("Install "))
        .collect();
    to_value(drives)
}

fn scan(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    struct Args {
        path: PathBuf,
    }
    let a: Args = serde_json::from_value(args)?;
    let mut s = betty_detect::scan(&a.path)?;
    crate::plan::recorder_clock(&mut s);
    let out = json!({
        "root": s.root,
        "card": betty_detect::card_kind(&s.root),
        "totals": s.totals,
        "files": s.files.len(),
    });
    e.cameras = crate::plan::cameras(&s);
    let mut out = out;
    let mut cams: Vec<&String> = e.cameras.iter().flatten().collect();
    cams.sort();
    cams.dedup();
    out["cameras"] = json!(cams);
    e.scan = Some(s);
    e.editor.forget_files();
    // Adding to a dérush: this card is sorted into its moments right away.
    e.propose_moments()?;
    Ok(out)
}

fn state(e: &Engine) -> Result<Value, CommandError> {
    let s = e.editor.structure();
    Ok(json!({
        "structure": s,
        "moments": s.moment_names(),
        "counts": e.ctx().map(|c| crate::plan::counts(&c)).unwrap_or_default(),
        "options": e.options,
        "addTo": e.add_to.as_ref().map(|t| json!({ "name": t.name, "root": t.root, "moments": t.key.moments.len(), "cards": t.key.cards.len() })),
        // A preset with type folders decides what is copied: the switches step aside.
        "structureSorts": crate::plan::sorts(s),
        "canUndo": e.editor.can_undo(),
        "canRedo": e.editor.can_redo(),
    }))
}

fn derush_open(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    struct Args {
        path: PathBuf,
    }
    let a: Args = serde_json::from_value(args)?;
    e.open_derush(&a.path)?;
    state(e)
}

fn derush_anchor(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    struct Args {
        #[serde(default)]
        file: Option<String>,
        #[serde(default)]
        moment: Option<String>,
    }
    let a: Args = serde_json::from_value(args)?;
    match (&a.file, &a.moment) {
        (Some(f), Some(m)) => e.sort_card(Some((f, m)))?,
        _ => e.sort_card(None)?,
    }
    state(e)
}

fn derush_close(e: &mut Engine, _: Value) -> Result<Value, CommandError> {
    e.add_to = None;
    state(e)
}

fn eject(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    struct Args {
        path: PathBuf,
    }
    let a: Args = serde_json::from_value(args)?;
    betty_detect::eject(&a.path)?;
    // The card is gone: forget it, the structure stays.
    if e.scan.as_ref().is_some_and(|s| s.root.starts_with(&a.path)) {
        e.scan = None;
        e.cameras.clear();
    }
    Ok(Value::Null)
}

fn options_set(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    e.options = serde_json::from_value(args)?;
    state(e)
}

fn files(e: &mut Engine, _: Value) -> Result<Value, CommandError> {
    let c = e.ctx()?;
    let (scan, s) = (c.scan, c.s);
    // Sidecars per clip, counted in one pass.
    let mut sidecars = vec![0usize; scan.files.len()];
    for m in scan.files.iter().filter_map(|f| f.sidecar_of) {
        sidecars[m] += 1;
    }
    // RAW + JPEG of the same shot: the JPEG points to its RAW.
    let stem = |f: &betty_detect::ScannedFile| f.path.with_extension("").to_string_lossy().to_ascii_uppercase();
    let raws: std::collections::HashMap<String, String> = scan
        .files
        .iter()
        .filter(|f| betty_media::photo_format(&f.path) == Some(betty_media::PhotoFormat::Raw))
        .map(|f| (stem(f), crate::plan::key(f)))
        .collect();
    let out: Vec<Value> = scan
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| crate::plan::is_media(f))
        .map(|(i, f)| {
            let key = crate::plan::key(f);
            let (dest, folder) = crate::plan::place(&c, i);
            json!({
                "key": key,
                "name": f.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(),
                "ext": f.path.extension().map(|x| x.to_string_lossy().to_ascii_uppercase()).unwrap_or_default(),
                "kind": f.kind,
                "size": f.size,
                "modified": f.modified,
                "excluded": s.excluded.contains(&key) || !crate::plan::wants(&c, f.kind) || !crate::plan::placed(&c, folder),
                "moment": s.moments.get(&key),
                "dest": dest.parent().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default(),
                "sidecars": sidecars[i],
                "camera": e.cameras.get(i).cloned().flatten(),
                "rawOf": (betty_media::photo_format(&f.path) == Some(betty_media::PhotoFormat::Jpeg)).then(|| raws.get(&stem(f))).flatten(),
            })
        })
        .collect();
    Ok(Value::Array(out))
}

#[derive(serde::Deserialize)]
struct PresetArgs {
    #[serde(default)]
    id: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: Option<std::path::PathBuf>,
}

fn preset_args(args: Value) -> Result<PresetArgs, CommandError> {
    Ok(serde_json::from_value(if args.is_null() { json!({}) } else { args })?)
}

/// Built-in presets, then the user's own (id `user:<name>`).
fn presets_list(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a = preset_args(args)?;
    let mut out: Vec<Value> = crate::presets::PRESETS
        .iter()
        .map(|p| json!({ "id": p.id, "name": if a.lang == "fr" { p.fr } else { p.en }, "user": false }))
        .collect();
    for name in crate::presets::user_names(e.presets_dir.as_deref()) {
        out.push(json!({ "id": format!("user:{name}"), "name": name, "user": true }));
    }
    Ok(Value::Array(out))
}

fn preset(e: &Engine, a: &PresetArgs) -> Result<betty_structure::Structure, CommandError> {
    Ok(match a.id.strip_prefix("user:") {
        Some(name) => crate::presets::load_user(e.presets_dir.as_deref(), name)?,
        None => crate::presets::build(&a.id, a.lang == "fr").ok_or(CommandError::State("unknown preset"))?,
    })
}

fn presets_load(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a = preset_args(args)?;
    let s = preset(e, &a)?;
    e.editor.apply(Op::Load { structure: s })?;
    state(e)
}

fn presets_export(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a = preset_args(args)?;
    let path = a.path.clone().ok_or(CommandError::State("no file"))?;
    // No id: the structure on screen.
    let s = if a.id.is_empty() { e.editor.structure().clone() } else { preset(e, &a)? };
    crate::presets::export(&s, &path)?;
    Ok(Value::Null)
}

fn presets_import(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a = preset_args(args)?;
    let path = a.path.ok_or(CommandError::State("no file"))?;
    let name = crate::presets::import(e.presets_dir.as_deref(), &path)?;
    Ok(json!({ "id": format!("user:{name}") }))
}

fn presets_save(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a = preset_args(args)?;
    let name = betty_structure::clean_name(&a.name)?;
    crate::presets::save_user(e.presets_dir.as_deref(), &name, e.editor.structure())?;
    Ok(json!({ "id": format!("user:{name}") }))
}

fn presets_delete(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a = preset_args(args)?;
    let name = a.id.strip_prefix("user:").ok_or(CommandError::State("built-in presets cannot be deleted"))?;
    crate::presets::delete_user(e.presets_dir.as_deref(), name)?;
    Ok(Value::Null)
}

fn file_path(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    struct Args {
        key: String,
    }
    let a: Args = serde_json::from_value(args)?;
    let scan = e.scan.as_ref().ok_or(CommandError::State("no card"))?;
    let f = scan
        .files
        .iter()
        .find(|f| crate::plan::key(f) == a.key)
        .ok_or(CommandError::State("file not on this card"))?;
    Ok(json!(scan.root.join(&f.path)))
}

fn moment_groups(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Args {
        #[serde(default = "fifteen")]
        gap_minutes: u64,
    }
    fn fifteen() -> u64 {
        15
    }
    let a: Args = serde_json::from_value(if args.is_null() { json!({}) } else { args })?;
    let scan = e.scan.as_ref().ok_or(CommandError::State("no card"))?;
    to_value(crate::plan::groups(scan, a.gap_minutes))
}

fn structure(e: &mut Engine, _: Value) -> Result<Value, CommandError> {
    state(e)
}

fn apply(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let op: Op = serde_json::from_value(args)?;
    e.editor.apply(op)?;
    state(e)
}

fn clear(e: &mut Engine, _: Value) -> Result<Value, CommandError> {
    e.editor.apply(Op::Clear)?;
    state(e)
}

fn undo(e: &mut Engine, _: Value) -> Result<Value, CommandError> {
    e.editor.undo();
    state(e)
}

fn redo(e: &mut Engine, _: Value) -> Result<Value, CommandError> {
    e.editor.redo();
    state(e)
}

fn plan(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    let a: crate::plan::PlanArgs = serde_json::from_value(args)?;
    let c = e.ctx()?;
    let scan = c.scan;
    let project = betty_structure::clean_name(&a.project).unwrap_or_default();
    let routes = crate::plan::routes(&c, &a);
    // Media left out because the structure has no folder for them (only a
    // sorting structure leaves files out).
    let unplaced = if c.sorts {
        scan.files
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                crate::plan::is_media(f)
                    && a.picked(&crate::plan::key(f))
                    && !c.s.excluded.contains(&crate::plan::key(f))
                    && crate::plan::place(&c, *i).1.is_none()
            })
            .count()
    } else {
        0
    };
    // What stays on the card only: said clearly, so nobody formats a card
    // after copying a part of it.
    let media = scan.files.iter().filter(|f| crate::plan::is_media(f)).count();
    let left = media - routes.iter().filter(|(i, _)| crate::plan::is_media(&scan.files[*i])).count();
    let mut bytes = 0;
    let files: Vec<Value> = routes
        .iter()
        .map(|(i, rel)| {
            let f = &scan.files[*i];
            bytes += f.size;
            json!({
                "source": f.path.to_string_lossy().replace('\\', "/"),
                "dest": rel.to_string_lossy().replace('\\', "/"),
                "size": f.size,
                "kind": f.kind,
                "modified": f.modified,
            })
        })
        .collect();
    // The folder the copy will really use (stamped now, or resumed).
    let (folder, resume) = match e.copy_folder(&a, &routes) {
        Ok((f, r)) => (f.to_string_lossy().into_owned(), r),
        Err(_) => (String::new(), false),
    };
    let last = e.last.as_ref().map(|l| json!({ "folder": l.folder, "done": l.done, "added": l.added }));
    Ok(json!({ "project": project, "folder": folder, "resume": resume, "last": last, "count": files.len(), "unplaced": unplaced, "left": left, "bytes": bytes, "files": files, "skipped": if a.other { 0 } else { scan.totals.other },
        "excluded": e.editor.structure().excluded.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_flow_through_commands_only() {
        let mut e = Engine::new();
        let r = e
            .run("structure.apply", json!({ "op": "add", "name": "Video", "parent": null, "rule": { "type": "match", "by": "kind", "kind": "video" } }))
            .unwrap();
        assert_eq!(r["structure"]["folders"][0]["name"], "Video");
        assert_eq!(r["canUndo"], true);

        let r = e.run("structure.clear", Value::Null).unwrap();
        assert_eq!(r["structure"]["folders"].as_array().unwrap().len(), 0);

        let r = e.run("structure.undo", Value::Null).unwrap();
        assert_eq!(r["structure"]["folders"][0]["name"], "Video");
        assert_eq!(r["canRedo"], true);
    }

    #[test]
    fn plan_routes_a_card() {
        let root = std::env::temp_dir().join(format!("betty-core-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for p in ["DCIM/100_PANA/P1000001.RW2", "DCIM/100_PANA/P1000002.MOV", "PRIVATE/PANA_GRP/X.BIN"] {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": root })).unwrap();
        let r = e.run("copy.plan", json!({ "project": "2026-06-14_Test" })).unwrap();
        assert_eq!(r["count"], 2);
        assert_eq!(r["skipped"], 1);
        assert_eq!(r["files"][0]["dest"], "photo/P1000001.RW2");

        // A moment folder under Photo takes the photo put in that moment.
        let r = e.run("structure.apply", json!({ "op": "add", "name": "Photo", "parent": null, "rule": { "type": "match", "by": "kind", "kind": "photo" } })).unwrap();
        let photo = r["structure"]["folders"][0]["id"].clone();
        e.run("structure.apply", json!({ "op": "add", "name": "Ceremony", "parent": photo, "rule": { "type": "manual" } })).unwrap();
        e.run("structure.apply", json!({ "op": "assign", "files": ["DCIM/100_PANA/P1000001.RW2"], "moment": "Ceremony" })).unwrap();
        let r = e.run("copy.plan", json!({ "project": "x" })).unwrap();
        assert_eq!(r["files"][0]["dest"], "photo/ceremony/P1000001.RW2");
        let r = e.run("structure.get", Value::Null).unwrap();
        assert_eq!(r["counts"]["1"], 1);
        assert_eq!(r["moments"][0], "Ceremony");

        // The structure has no place for the video: only the photo is copied.
        assert_eq!(e.run("copy.plan", json!({ "project": "x" })).unwrap()["count"], 1);
        // Left out of the copy, then back after undo.
        e.run("structure.apply", json!({ "op": "include", "files": ["DCIM/100_PANA/P1000001.RW2"], "include": false })).unwrap();
        assert_eq!(e.run("copy.plan", json!({ "project": "x" })).unwrap()["count"], 0);
        e.run("structure.undo", Value::Null).unwrap();
        assert_eq!(e.run("copy.plan", json!({ "project": "x" })).unwrap()["count"], 1);
        assert_eq!(e.run("moments.groups", Value::Null).unwrap().as_array().unwrap().len(), 1);
        e.run("structure.clear", Value::Null).unwrap();
        let job = e.copy_job(json!({ "project": "2026-06-14_Test", "dests": ["/tmp/w"] })).unwrap();
        let rel = job.items[1].rel.to_string_lossy().replace('\\', "/");
        assert!(rel.starts_with("2026_06_14_test_20") && rel.ends_with("/video/P1000002.MOV"), "{rel}");
        assert!(e.copy_job(json!({ "project": "a/b", "dests": ["/tmp/w"] })).is_err());
    }

    #[test]
    fn user_presets_round_trip() {
        let dir = std::env::temp_dir().join(format!("betty-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Engine::with_presets_dir(dir.clone());
        e.run("presets.load", json!({ "id": "wedding", "lang": "fr" })).unwrap();
        e.run("structure.apply", json!({ "op": "add", "name": "Drone", "parent": null, "rule": { "type": "manual" } })).unwrap();
        e.run("presets.save", json!({ "name": "Mon mariage" })).unwrap();
        let list = e.run("presets.list", json!({ "lang": "fr" })).unwrap();
        assert!(list.as_array().unwrap().iter().any(|p| p["id"] == "user:Mon mariage"));

        // Survives a new session (Betty starts clean on each launch).
        let mut e = Engine::with_presets_dir(dir.clone());
        let r = e.run("presets.load", json!({ "id": "user:Mon mariage" })).unwrap();
        assert!(r["structure"]["folders"].as_array().unwrap().iter().any(|f| f["name"] == "Drone"));
        // Shared with a colleague: export, then import on their side.
        let file = dir.join("Mariage équipe.json");
        e.run("presets.export", json!({ "id": "user:Mon mariage", "path": file })).unwrap();
        let mut other = Engine::with_presets_dir(dir.join("colleague"));
        let r = other.run("presets.import", json!({ "path": file })).unwrap();
        assert_eq!(r["id"], "user:Mariage équipe");
        let r = other.run("presets.import", json!({ "path": file })).unwrap();
        assert_eq!(r["id"], "user:Mariage équipe 2");
        e.run("presets.delete", json!({ "id": "user:Mon mariage" })).unwrap();
        assert!(e.run("presets.delete", json!({ "id": "wedding" })).is_err());
    }

    #[test]
    fn unknown_command_is_an_error() {
        let mut e = Engine::new();
        assert!(matches!(e.run("card.format", Value::Null), Err(CommandError::Unknown(_))));
    }

    #[test]
    fn every_command_is_listed() {
        let mut e = Engine::new();
        let r = e.run("commands.list", Value::Null).unwrap();
        assert_eq!(r.as_array().unwrap().len(), COMMANDS.len());
    }

    #[test]
    fn each_copy_gets_its_own_folder_and_can_replace_the_last() {
        let base = std::env::temp_dir().join(format!("betty-core-redo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("card");
        let p = root.join("DCIM/100_PANA/P1000002.MOV");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"video").unwrap();
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": root })).unwrap();
        let args = json!({ "project": "Test", "dests": [work] });
        let copy = |e: &mut Engine, args: Value| {
            let job = e.copy_job(args).unwrap();
            let ok = betty_copy::run(&job, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap().ok();
            e.copy_finished(ok);
            job.project
        };
        let plan = e.run("copy.plan", args.clone()).unwrap();
        let first = copy(&mut e, args.clone());
        assert_eq!(plan["folder"], first.to_string_lossy().as_ref());
        assert!(first.to_string_lossy().starts_with("test_20"));
        // Copying again: a new folder, the first one is untouched.
        let second = copy(&mut e, args.clone());
        assert_ne!(first, second);
        assert!(work.join(&first).join("video/P1000002.MOV").exists());
        // Replace the last: it is deleted, a fresh copy is made.
        let plan = e.run("copy.plan", args.clone()).unwrap();
        assert_eq!(plan["last"]["folder"], second.to_string_lossy().as_ref());
        let mut replace = args.clone();
        replace["replace"] = json!(true);
        let third = copy(&mut e, replace);
        assert!(work.join(&third).join("video/P1000002.MOV").exists());
        assert!(work.join(&first).exists());
        let dirs = std::fs::read_dir(&work).unwrap().count();
        assert_eq!(dirs, 2);
        // An unfinished copy is resumed in its own folder.
        e.copy_finished(false);
        let plan = e.run("copy.plan", args.clone()).unwrap();
        assert_eq!(plan["resume"], true);
        assert_eq!(copy(&mut e, args), third);
    }

    #[test]
    fn a_selection_is_copied_alone() {
        let base = std::env::temp_dir().join(format!("betty-core-only-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("card");
        for p in ["DCIM/100_PANA/P1000001.RW2", "DCIM/100_PANA/P1000001.XMP", "DCIM/100_PANA/P1000002.MOV", "DCIM/100_PANA/P1000003.MOV"] {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": root })).unwrap();
        let args = |only: Value| json!({ "project": "T", "dests": [work], "only": only });
        let plan = |e: &mut Engine, only: Value| e.run("copy.plan", args(only)).unwrap();
        // No selection: the whole card, nothing left behind.
        let r = plan(&mut e, Value::Null);
        assert_eq!((r["count"].as_u64(), r["left"].as_u64()), (Some(4), Some(0)));
        // One photo: its sidecar follows, the two clips stay.
        let one = json!(["DCIM/100_PANA/P1000001.RW2"]);
        let r = plan(&mut e, one.clone());
        assert_eq!((r["count"].as_u64(), r["left"].as_u64()), (Some(2), Some(2)));
        let job = e.copy_job(args(one.clone())).unwrap();
        assert_eq!(job.items.len(), 2);
        // Stopped: the same selection resumes, another one starts its own folder.
        e.copy_finished(false);
        assert_eq!(plan(&mut e, one)["resume"], true);
        assert_eq!(plan(&mut e, json!(["DCIM/100_PANA/P1000002.MOV"]))["resume"], false);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_new_card_starts_with_every_file() {
        let base = std::env::temp_dir().join(format!("betty-core-cards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let clip = "DCIM/100_PANA/P1000001.MOV";
        for card in ["a", "b"] {
            let p = base.join(card).join(clip);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": base.join("a") })).unwrap();
        e.run("structure.apply", json!({ "op": "addMoment", "name": "Live", "files": [clip] })).unwrap();
        e.run("structure.apply", json!({ "op": "include", "files": [clip], "include": false })).unwrap();
        assert_eq!(e.run("copy.plan", json!({})).unwrap()["count"], 0);
        // Same camera, same file name, other card: copied, in no moment. The folders stay.
        e.run("card.scan", json!({ "path": base.join("b") })).unwrap();
        assert_eq!(e.run("copy.plan", json!({})).unwrap()["count"], 1);
        assert!(e.run("files.list", Value::Null).unwrap()[0]["moment"].is_null());
        assert_eq!(e.run("structure.get", Value::Null).unwrap()["moments"][0], "Live");
        // One step back is the moment itself, not an empty step.
        let r = e.run("structure.undo", Value::Null).unwrap();
        assert_eq!((r["moments"].as_array().unwrap().len(), &r["canUndo"]), (0, &json!(false)));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn only_videos() {
        let root = std::env::temp_dir().join(format!("betty-core-kinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for p in ["DCIM/100_PANA/P1000001.RW2", "DCIM/100_PANA/P1000002.MOV"] {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": root })).unwrap();
        e.run("options.set", json!({ "photo": false })).unwrap();
        let r = e.run("copy.plan", json!({ "project": "x" })).unwrap();
        assert_eq!(r["count"], 1);
        assert_eq!(r["files"][0]["kind"], "video");
    }

    #[test]
    fn a_structure_copies_only_what_it_holds_and_names_the_camera() {
        let root = std::env::temp_dir().join(format!("betty-core-rushes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for p in ["DCIM/100_PANA/P1000001.RW2", "DCIM/100_PANA/P1000002.MOV"] {
            let p = root.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": root })).unwrap();
        e.run("structure.apply", json!({ "op": "add", "name": "rushs", "parent": null, "rule": { "type": "match", "by": "kind", "kind": "video" } })).unwrap();
        let r = e.run("copy.plan", json!({ "project": "", "dests": [root.join("out")] })).unwrap();
        assert_eq!(r["count"], 1);
        assert_eq!(r["unplaced"], 1);
        assert_eq!(r["files"][0]["dest"], "rushs/P1000002.MOV");
        // No camera in these fake files: the source's name goes first.
        assert!(r["folder"].as_str().unwrap().starts_with("betty_core_rushes_"));
        e.cameras[1] = Some("Sony_ILME-FX3".into());
        let r = e.run("copy.plan", json!({ "project": "", "dests": [root.join("out")] })).unwrap();
        assert!(r["folder"].as_str().unwrap().starts_with("sony_ilme_fx3_20"));
        // The switches do not fight the structure: video off changes nothing here.
        e.run("options.set", json!({ "video": false })).unwrap();
        let r = e.run("copy.plan", json!({ "project": "" })).unwrap();
        assert_eq!(r["count"], 1);
    }

    #[test]
    fn a_second_card_joins_the_first_dérush_by_its_moments() {
        use std::time::{Duration, SystemTime};
        let base = std::env::temp_dir().join(format!("betty-core-add-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // Two blocks two hours apart; card 2's clock is a day off.
        let card = |name: &str, t0: u64| {
            let root = base.join(name);
            for (i, dt) in [0u64, 60, 7200, 7260].iter().enumerate() {
                let p = root.join(format!("DCIM/100/C{i}.MOV"));
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, format!("{name}{i}")).unwrap();
                let f = std::fs::File::options().write(true).open(&p).unwrap();
                f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(t0 + dt)).unwrap();
            }
            root
        };
        let (c1, c2) = (card("cam1", 1_700_000_000), card("cam2", 1_700_090_000));
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": c1 })).unwrap();
        e.run("structure.apply", json!({ "op": "addMoment", "name": "Ceremonie", "files": ["DCIM/100/C0.MOV", "DCIM/100/C1.MOV"] })).unwrap();
        e.run("structure.apply", json!({ "op": "addMoment", "name": "Soiree", "files": ["DCIM/100/C2.MOV", "DCIM/100/C3.MOV"] })).unwrap();
        let job = e.copy_job(json!({ "project": "Mariage", "dests": [work] })).unwrap();
        assert!(betty_copy::run(&job, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap().ok());
        e.copy_finished(true);
        let folder = work.join(&job.project);
        assert!(folder.join(".betty/derush.json").exists());

        // Card 2, added to that dérush: same moments, by order.
        let mut e = Engine::new();
        e.run("card.scan", json!({ "path": c2 })).unwrap();
        let r = e.run("derush.open", json!({ "path": folder })).unwrap();
        assert_eq!(r["addTo"]["moments"], 2);
        let files = e.run("files.list", Value::Null).unwrap();
        let moment = |k: &str| files.as_array().unwrap().iter().find(|f| f["key"] == k).unwrap()["moment"].clone();
        assert_eq!(moment("DCIM/100/C1.MOV"), "Ceremonie");
        assert_eq!(moment("DCIM/100/C3.MOV"), "Soiree");
        // Or from one rush the user knows: C2 is at the ceremony.
        e.run("derush.anchor", json!({ "file": "DCIM/100/C2.MOV", "moment": "Ceremonie" })).unwrap();
        let files = e.run("files.list", Value::Null).unwrap();
        let moment = |k: &str| files.as_array().unwrap().iter().find(|f| f["key"] == k).unwrap()["moment"].clone();
        assert_eq!(moment("DCIM/100/C3.MOV"), "Ceremonie");
        // The copy goes into the same folder, next to card 1, and is never "replaced".
        let job = e.copy_job(json!({ "project": "", "dests": [] })).unwrap();
        assert_eq!(job.project, std::path::PathBuf::from(folder.file_name().unwrap()));
        assert!(e.copy_job(json!({ "project": "", "dests": [], "replace": true })).is_err());
        assert!(betty_copy::run(&job, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap().ok());
        e.copy_finished(true);
        assert_eq!(crate::derush::read(&folder).unwrap().cards.len(), 2);
        assert!(folder.join("betty_report_2.csv").exists());
    }
}
