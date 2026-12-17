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
    CommandInfo { name: "copy.plan", summary: "Where each file will go: { project, sidecars?, other? }", run: plan },
];

fn to_value<T: Serialize>(v: T) -> Result<Value, CommandError> {
    Ok(serde_json::to_value(v)?)
}

fn list(_: &mut Engine, _: Value) -> Result<Value, CommandError> {
    Ok(Value::Array(
        COMMANDS.iter().map(|c| json!({ "name": c.name, "summary": c.summary })).collect(),
    ))
}

fn volumes(_: &mut Engine, _: Value) -> Result<Value, CommandError> {
    to_value(betty_detect::list_volumes())
}

fn scan(e: &mut Engine, args: Value) -> Result<Value, CommandError> {
    #[derive(serde::Deserialize)]
    struct Args {
        path: PathBuf,
    }
    let a: Args = serde_json::from_value(args)?;
    let s = betty_detect::scan(&a.path)?;
    let out = json!({
        "root": s.root,
        "card": betty_detect::card_kind(&s.root),
        "totals": s.totals,
        "files": s.files.len(),
        "project": crate::plan::suggested_project(&s),
    });
    e.scan = Some(s);
    Ok(out)
}

fn state(e: &Engine) -> Result<Value, CommandError> {
    Ok(json!({
        "structure": e.editor.structure(),
        "canUndo": e.editor.can_undo(),
        "canRedo": e.editor.can_redo(),
    }))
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
    let scan = e.scan.as_ref().ok_or(CommandError::State("no card"))?;
    let project = betty_structure::clean_name(&a.project).unwrap_or_default();
    let routes = crate::plan::routes(scan, e.editor.structure(), &a);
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
    Ok(json!({ "project": project, "count": files.len(), "bytes": bytes, "files": files, "skipped": scan.files.len() - routes.len() }))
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
        let r = e.run("card.scan", json!({ "path": root })).unwrap();
        assert_eq!(r["project"].as_str().unwrap().len(), 10);
        let r = e.run("copy.plan", json!({ "project": "2026-06-14_Test" })).unwrap();
        assert_eq!(r["count"], 2);
        assert_eq!(r["skipped"], 1);
        assert_eq!(r["files"][0]["dest"], "Photo/P1000001.RW2");
        let job = e.copy_job(json!({ "project": "2026-06-14_Test", "dests": ["/tmp/w"] })).unwrap();
        assert_eq!(job.items[1].rel, std::path::Path::new("2026-06-14_Test/Video/P1000002.MOV"));
        assert!(e.copy_job(json!({ "project": "a/b", "dests": ["/tmp/w"] })).is_err());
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
}
