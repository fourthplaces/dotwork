//! The command catalog: board, studio and workspace commands — every name once, and every one reaches a handler.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{examples, seed};
use dotwork_studio::catalog::{self, CommandKind, BOARD_COMMANDS, STUDIO_COMMANDS, WORKSPACE_COMMANDS};
use dotwork_studio::{AccessPolicy, EditOrigin, ManualClock, MemoryStore, Roots, Studio, WorkspaceHost};
use serde_json::json;

#[test]
fn the_catalog_is_28_board_11_studio_and_5_workspace_commands_each_once() {
    let all = catalog::all();
    let count = |kind: CommandKind| all.iter().filter(|spec| spec.kind == kind).count();
    assert_eq!((count(CommandKind::Board), count(CommandKind::Studio), count(CommandKind::Workspace)), (28, 11, 5));
    assert_eq!((BOARD_COMMANDS.len(), STUDIO_COMMANDS.len(), WORKSPACE_COMMANDS.len(), all.len()), (28, 11, 5, 44));
    let names: BTreeSet<&str> = all.iter().map(|spec| spec.name).collect();
    let tools: BTreeSet<String> = all.iter().map(|spec| spec.tool_name()).collect();
    assert_eq!((names.len(), tools.len()), (44, 44), "names and MCP tool names are unique");
    for spec in &all {
        assert_eq!(catalog::command_for_tool(&spec.tool_name()).map(|found| found.name), Some(spec.name));
        assert_eq!(spec.params["type"], json!("object"), "{}", spec.name);
        assert!(!spec.summary.is_empty(), "{}", spec.name);
    }
}

#[test]
fn every_command_in_the_catalog_reaches_a_handler() {
    let roots = Roots::new([PathBuf::from("/work")]);
    let store = Arc::new(MemoryStore::new(roots.clone(), AccessPolicy::RootsOnly));
    seed(&store, &examples(), Path::new("/work"));
    let host = WorkspaceHost::new(store, roots, AccessPolicy::RootsOnly, Arc::new(ManualClock::new(10.0)));
    let mut studio = Studio::new(host);
    studio.open(Path::new("/work/examples.dotwork-board")).unwrap();

    let listed = studio.call(EditOrigin::Claude, "app.commands", &json!({})).unwrap();
    assert_eq!(listed.result["commands"].as_array().map(Vec::len), Some(44));

    for spec in catalog::all() {
        let params = json!({ "canvas": "roll1", "path": "/work/examples.dotwork-board" });
        if let Err(error) = studio.call(EditOrigin::Claude, spec.name, &params) {
            for unanswered in ["No command", "No studio command", "No workspace command", "isn't a board command"] {
                assert!(!error.message.contains(unanswered), "{}: {}", spec.name, error.message);
            }
        }
    }
    let error = studio.call(EditOrigin::Claude, "dials.nope", &json!({})).unwrap_err();
    assert!(error.message.starts_with("No command dials.nope"), "{}", error.message);
}
