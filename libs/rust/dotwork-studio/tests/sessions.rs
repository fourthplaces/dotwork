//! Board and canvas sessions on the example `screen` look (copied into a memory store): the
//! designer's holds and Claude's deferred sets, undo names that say "by Claude", undo and redo of a
//! close, Revert that never acts on a replaced canvas, candidate sweeps, previews and applies, and
//! the designer's quick repeats sharing one step.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{examples, object, seed};
use dotwork_studio::{
    AccessPolicy, ActivityKind, BoardSession, EditOrigin, ExpectedRev, ManualClock, MemoryStore, ProjectStore, Roots,
    SpawnRequest,
};
use serde_json::{json, Value};

struct Fixture {
    board: BoardSession,
    clock: ManualClock,
    store: Arc<MemoryStore>,
}

/// An untitled board with one `screen` canvas, `c1`, added and selected by the designer.
fn fixture() -> Fixture {
    let store = Arc::new(MemoryStore::new(Roots::new([PathBuf::from("/work")]), AccessPolicy::RootsOnly));
    seed(&store, &examples().join("screen"), Path::new("/work/screen"));
    let clock = ManualClock::new(1_000.0);
    let mut board = BoardSession::untitled(store.clone(), Arc::new(clock.clone()));
    let request = SpawnRequest { look: Some("/work/screen".into()), select: true, ..SpawnRequest::default() };
    assert_eq!(board.spawn(request, EditOrigin::Designer).unwrap(), "c1");
    Fixture { board, clock, store }
}

fn dial(board: &BoardSession, canvas: &str, id: &str) -> Value {
    board.canvas(canvas).unwrap().values().get(id).cloned().unwrap_or(Value::Null)
}

fn number(board: &BoardSession, id: &str) -> f64 {
    dial(board, "c1", id).as_f64().unwrap_or_else(|| panic!("{id} isn't a number"))
}

fn set(board: &mut BoardSession, values: Value, origin: EditOrigin) {
    board.set_dials("c1", &object(values), origin).unwrap();
}

fn entries(board: &BoardSession) -> Vec<(Option<EditOrigin>, String)> {
    board.activity().entries().map(|entry| (entry.origin, entry.summary.clone())).collect()
}

#[test]
fn claudes_set_to_a_held_dial_waits_for_the_release_and_lands_as_claudes() {
    let Fixture { mut board, clock, .. } = fixture();
    assert_eq!(board.undo_name(), Some("Add Canvas"));

    board.begin_hold("c1", "cell").unwrap();
    set(&mut board, json!({ "cell": 20 }), EditOrigin::Designer);
    assert_eq!(board.undo_name(), Some("Add Canvas"), "the designer's drag is one step, registered on release");

    clock.advance(1.0);
    let reply = board
        .dispatch(EditOrigin::Claude, "dials.set", &json!({ "canvas": "c1", "values": { "cell": 30, "gain": 0.3 } }))
        .unwrap();
    assert_eq!(reply.result["deferred"], json!(["cell"]));
    assert_eq!(number(&board, "cell"), 20.0, "the designer's value stays while they hold it");
    assert_eq!(number(&board, "gain"), 0.3);
    assert_eq!(board.canvas("c1").unwrap().deferred()["cell"], json!(30));
    assert_eq!(board.undo_name(), Some("Change Dot gain by Claude"));

    clock.advance(1.0);
    assert!(board.end_hold("c1", "cell").unwrap(), "Claude's value lands on release");
    assert_eq!(number(&board, "cell"), 30.0);
    assert!(board.canvas("c1").unwrap().deferred().is_empty());
    assert_eq!(board.undo_name(), Some("Change Dot size by Claude"));

    assert_eq!(board.undo().as_deref(), Some("Change Dot size by Claude"));
    assert_eq!(number(&board, "cell"), 20.0);
    assert_eq!(board.undo().as_deref(), Some("Change Dot size"), "the designer's own drag, one step");
    assert_eq!(number(&board, "cell"), 12.0);
    assert_eq!(board.redo_name(), Some("Change Dot size"));
    assert_eq!(board.redo().as_deref(), Some("Change Dot size"));
    assert_eq!(number(&board, "cell"), 20.0);

    let log = entries(&board);
    for expected in [
        (Some(EditOrigin::Claude), "Set Dot size"),
        (Some(EditOrigin::Designer), "Set Dot size"),
        (Some(EditOrigin::Claude), "Set Dot gain"),
    ] {
        assert!(log.contains(&(expected.0, expected.1.to_string())), "{expected:?} missing from {log:?}");
    }
    let listed = board.dispatch(EditOrigin::Claude, "activity.list", &json!({})).unwrap().result;
    let who: Vec<(&str, &str)> = listed["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| Some((entry["who"].as_str()?, entry["summary"].as_str()?)))
        .collect();
    assert!(who.contains(&("claude", "Set Dot gain")), "{who:?}");
}

#[test]
fn the_web_studios_hold_defers_claudes_mutations_too() {
    let Fixture { mut board, .. } = fixture();
    let hold = json!({ "cmd": "begin_hold", "lease_id": "drag", "target": { "target": "params", "params": ["gain"] } });
    assert_eq!(board.execute_studio("c1", EditOrigin::Designer, &hold).outcome, "applied");
    let mutation = json!({ "cmd": "apply_mutations", "mutations": [{ "op": "set_param", "target": { "param": "gain" }, "value": 0.5 }] });
    let reply = board.execute_studio("c1", EditOrigin::Claude, &mutation);
    assert_eq!(reply.outcome, "deferred", "{reply:?}");
    assert!(reply.message.as_deref().unwrap().contains("gain"));
    assert_eq!(number(&board, "gain"), 0.2);

    let release = json!({ "cmd": "end_hold", "lease_id": "drag", "commit": "keep" });
    assert_eq!(board.execute_studio("c1", EditOrigin::Designer, &release).outcome, "applied");
    assert_eq!(number(&board, "gain"), 0.5);
    assert_eq!(board.undo_name(), Some("Change Dot gain by Claude"));

    // validate checks everything and changes nothing; one bad mutation refuses them all.
    let validate = json!({ "cmd": "apply_mutations", "mode": "validate",
        "mutations": [{ "op": "set_param", "target": { "param": "gain" }, "value": 0.9 }] });
    assert_eq!(board.execute_studio("c1", EditOrigin::Claude, &validate).outcome, "validated");
    let mixed = json!({ "cmd": "apply_mutations", "mutations": [
        { "op": "set_param", "target": { "param": "gain" }, "value": 0.9 },
        { "op": "set_param", "target": { "param": "nope" }, "value": 1 } ] });
    let reply = board.execute_studio("c1", EditOrigin::Claude, &mixed);
    assert_eq!(reply.outcome, "rejected");
    assert!(reply.message.as_deref().unwrap().contains("No dial nope"), "{reply:?}");
    assert_eq!(number(&board, "gain"), 0.5);
}

#[test]
fn rolls_and_resets_leave_held_and_locked_dials_and_say_so() {
    let Fixture { mut board, .. } = fixture();
    board.lock_dials("c1", &["ink1".to_string()], true, EditOrigin::Designer).unwrap();
    assert_eq!(board.undo_name(), Some("Lock Ink 1"));
    board.begin_hold("c1", "cell").unwrap();
    let ink1 = dial(&board, "c1", "ink1");
    let cell = dial(&board, "c1", "cell");

    let reply = board.dispatch(EditOrigin::Claude, "dials.roll", &json!({ "canvas": "c1" })).unwrap();
    let skipped = reply.result["skipped"].as_object().unwrap();
    assert!(skipped.contains_key("ink1") && skipped.contains_key("cell"), "{skipped:?}");
    let rolled = reply.result["values"].as_object().unwrap();
    assert!(!rolled.contains_key("ink1") && !rolled.contains_key("cell"));
    assert_eq!((dial(&board, "c1", "ink1"), dial(&board, "c1", "cell")), (ink1.clone(), cell.clone()));
    assert_eq!(board.undo_name(), Some("Roll Dials by Claude"));

    let reply = board.dispatch(EditOrigin::Claude, "dials.reset", &json!({ "canvas": "c1" })).unwrap();
    assert!(reply.result["skipped"].as_object().unwrap().contains_key("ink1"));
    assert_eq!(dial(&board, "c1", "ink1"), ink1, "Claude's reset leaves locked dials alone unless named");
    assert_eq!(board.undo_name(), Some("Reset Dials by Claude"));
}

#[test]
fn undo_and_redo_bring_back_the_same_closed_canvas() {
    let Fixture { mut board, clock, .. } = fixture();
    let instance = board.canvas("c1").unwrap().instance();
    set(&mut board, json!({ "gain": 0.33 }), EditOrigin::Designer);
    clock.advance(1.0);

    let reply = board.dispatch(EditOrigin::Claude, "canvas.close", &json!({ "canvas": "c1" })).unwrap();
    assert_eq!(reply.result, json!({ "closed": "c1" }));
    assert_eq!(reply.effects.len(), 1);
    assert!(board.canvas("c1").is_none());
    assert_eq!(board.undo_name(), Some("Close Canvas by Claude"));

    assert_eq!(board.undo().as_deref(), Some("Close Canvas by Claude"));
    let back = board.canvas("c1").unwrap();
    assert_eq!(back.instance(), instance, "the same canvas, not a copy");
    assert_eq!(number(&board, "gain"), 0.33);
    assert_eq!(board.selected(), Some("c1"));

    assert_eq!(board.redo().as_deref(), Some("Close Canvas by Claude"));
    assert!(board.canvas("c1").is_none());

    // A new canvas never takes an id this session has used.
    let request = SpawnRequest { look: Some("/work/screen".into()), ..SpawnRequest::default() };
    assert_eq!(board.spawn(request, EditOrigin::Claude).unwrap(), "c2");
    assert_eq!(board.undo_name(), Some("Add Canvas by Claude"));
    assert!(board.canvas("c2").unwrap().is_new_from_claude());
}

#[test]
fn revert_puts_back_one_edit_and_never_touches_a_replaced_canvas() {
    let Fixture { mut board, clock, store } = fixture();
    let instance = board.canvas("c1").unwrap().instance();
    set(&mut board, json!({ "gain": 0.3 }), EditOrigin::Designer);
    clock.advance(1.0);
    board.dispatch(EditOrigin::Claude, "dials.set", &json!({ "canvas": "c1", "values": { "gain": 0.4 } })).unwrap();
    let claudes = board
        .activity()
        .entries()
        .find(|entry| entry.origin == Some(EditOrigin::Claude) && entry.summary == "Set Dot gain")
        .unwrap()
        .id
        .clone();
    clock.advance(1.0);
    board.revert(&claudes).unwrap();
    assert_eq!(number(&board, "gain"), 0.3);
    assert_eq!(board.undo_name(), Some("Change Dot gain"), "a revert is the designer's own edit");

    // Reverting a close puts the same canvas back; once it's back there is nothing to revert.
    clock.advance(1.0);
    board.close("c1", EditOrigin::Designer).unwrap();
    let close = board.activity().entries().find(|entry| entry.kind == ActivityKind::Close).unwrap().id.clone();
    board.revert(&close).unwrap();
    assert_eq!(board.canvas("c1").unwrap().instance(), instance);
    assert!(board.revert(&close).is_err());

    // The board file read again: every canvas is a new instance, so old entries revert nothing,
    // even though a canvas has the same id.
    board.save_as(Path::new("/work/board.dotwork-board"), ExpectedRev::Absent).unwrap();
    board.reload().unwrap();
    assert_ne!(board.canvas("c1").unwrap().instance(), instance);
    let refused = board.revert(&claudes).unwrap_err();
    assert!(refused.message.contains("gone or was replaced"), "{}", refused.message);
    assert_eq!(number(&board, "gain"), 0.3);
    assert_eq!(board.undo_name(), None, "undo steps went with the canvases they pointed at");

    // Another writer changed the file: saving over it is refused, a reload takes their change.
    let path = Path::new("/work/board.dotwork-board");
    let theirs = store.read(path).unwrap().text().unwrap().replace("\"c1\"", "\"theirs\"");
    store.write(path, theirs.as_bytes(), &ExpectedRev::Any).unwrap();
    set(&mut board, json!({ "gain": 0.25 }), EditOrigin::Designer);
    let conflict = board.save().unwrap_err();
    assert!(conflict.message.contains("Nothing was written"), "{}", conflict.message);
    assert_eq!(store.read(path).unwrap().text().unwrap(), theirs);
    board.reload().unwrap();
    assert!(board.canvas("theirs").is_some() && board.canvas("c1").is_none());
    board.save().unwrap();
}

#[test]
fn sweeps_are_repeatable_previews_change_nothing_and_applies_undo() {
    let Fixture { mut board, .. } = fixture();
    board.lock_dials("c1", &["ink1".to_string()], true, EditOrigin::Designer).unwrap();
    let before = board.canvas("c1").unwrap().values().clone();
    let sweep = json!({ "cmd": "generate_candidate_sweep", "count": 3, "seed_prefix": "v" });
    let reply = board.execute_studio("c1", EditOrigin::Claude, &sweep);
    assert_eq!(reply.outcome, "applied", "{reply:?}");
    let candidates = reply.facts[0]["candidates"].as_array().unwrap().clone();
    let ids: Vec<&str> = candidates.iter().map(|candidate| candidate["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["v-1", "v-2", "v-3"]);
    for candidate in &candidates {
        let patches = candidate["patches"].as_object().unwrap();
        assert!(!patches.is_empty());
        assert!(!patches.contains_key("ink1"), "a locked dial stays out of the sweep");
    }
    assert_eq!(board.canvas("c1").unwrap().values(), &before, "a sweep only proposes");

    // The same prefix on the same values gives the same candidates.
    let Fixture { board: mut other, .. } = fixture();
    other.lock_dials("c1", &["ink1".to_string()], true, EditOrigin::Designer).unwrap();
    let again = other.execute_studio("c1", EditOrigin::Claude, &sweep);
    assert_eq!(again.facts[0]["candidates"], json!(candidates));

    let hold = json!({ "cmd": "begin_hold", "lease_id": "look", "target": { "target": "candidate", "candidate": "v-2" } });
    assert_eq!(board.execute_studio("c1", EditOrigin::Designer, &hold).outcome, "applied");
    let preview = json!({ "cmd": "preview_candidate", "lease_id": "look", "mode": { "mode": "single", "id": "v-2" } });
    assert_eq!(board.execute_studio("c1", EditOrigin::Designer, &preview).outcome, "applied");
    let morph = json!({ "cmd": "preview_candidate", "lease_id": "look", "mode": { "mode": "morph", "a": "v-1", "b": "v-2", "t": 0.5 } });
    assert_eq!(board.execute_studio("c1", EditOrigin::Designer, &morph).outcome, "applied");
    assert_eq!(board.canvas("c1").unwrap().values(), &before, "a preview shows, it doesn't set");

    let apply = json!({ "cmd": "end_hold", "lease_id": "look", "commit": "apply" });
    assert_eq!(board.execute_studio("c1", EditOrigin::Claude, &apply).outcome, "applied");
    assert_eq!(board.undo_name(), Some("Apply Variant by Claude"));
    let after = board.canvas("c1").unwrap().values().clone();
    assert_ne!(after, before);
    let chosen = candidates[1]["patches"].as_object().unwrap();
    for (id, value) in chosen {
        match (value.as_f64(), after[id].as_f64()) {
            (Some(want), Some(got)) => assert!((want - got).abs() < 1e-9, "{id}: {want} vs {got}"),
            _ => assert_eq!(&after[id], value, "{id}"),
        }
    }
    assert!(board.activity().entries().any(|entry| entry.summary == "Applied Variant 2"));
    board.undo();
    assert_eq!(board.canvas("c1").unwrap().values(), &before);

    let unknown = json!({ "cmd": "apply_mutations", "mutations": [{ "op": "apply_candidate", "candidate_id": "nope" }] });
    let reply = board.execute_studio("c1", EditOrigin::Claude, &unknown);
    assert_eq!(reply.outcome, "rejected");
    assert!(reply.message.unwrap().contains("No candidate nope"));
}

#[test]
fn the_designers_quick_repeats_share_one_step_and_one_entry() {
    let Fixture { mut board, clock, .. } = fixture();
    let count = |board: &BoardSession| board.activity().entries().filter(|entry| entry.summary == "Set Dot gain").count();
    for gain in [0.3, 0.31, 0.32] {
        set(&mut board, json!({ "gain": gain }), EditOrigin::Designer);
        clock.advance(0.1);
    }
    assert_eq!(count(&board), 1);
    clock.advance(2.0);
    set(&mut board, json!({ "gain": 0.4 }), EditOrigin::Designer);
    assert_eq!(count(&board), 2);
    // Claude's edits never join the designer's, nor each other.
    set(&mut board, json!({ "gain": 0.41 }), EditOrigin::Claude);
    set(&mut board, json!({ "gain": 0.42 }), EditOrigin::Claude);
    assert_eq!(count(&board), 4);

    assert_eq!(board.undo().as_deref(), Some("Change Dot gain by Claude"));
    assert_eq!(board.undo().as_deref(), Some("Change Dot gain by Claude"));
    assert_eq!(number(&board, "gain"), 0.4);
    assert_eq!(board.undo().as_deref(), Some("Change Dot gain"));
    assert_eq!(number(&board, "gain"), 0.32);
    assert_eq!(board.undo().as_deref(), Some("Change Dot gain"), "the first run is one step");
    assert_eq!(number(&board, "gain"), 0.2);
    assert_eq!(board.undo().as_deref(), Some("Add Canvas"));
}

#[test]
fn takes_keep_values_and_bring_them_back_as_one_edit() {
    let Fixture { mut board, clock, .. } = fixture();
    set(&mut board, json!({ "gain": 0.3, "cell": 20 }), EditOrigin::Designer);
    let first = board.save_take("c1", None).unwrap();
    assert_eq!((first.id.as_str(), first.name.as_str()), ("t1", "Take 1"));
    assert_eq!((first.values["gain"].as_f64(), first.values["cell"].as_f64()), (Some(0.3), Some(20.0)));
    assert_eq!(board.undo_name(), Some("Change Dials"), "keeping a take isn't an edit");

    clock.advance(1.0);
    set(&mut board, json!({ "gain": 0.6 }), EditOrigin::Designer);
    let loud = board.save_take("c1", Some("Loud")).unwrap();
    assert_eq!((loud.id.as_str(), loud.name.as_str()), ("t2", "Loud"));
    assert_eq!(board.canvas("c1").unwrap().takes().len(), 2);

    clock.advance(1.0);
    let applied = board.apply_take("c1", "t1", EditOrigin::Claude).unwrap();
    assert_eq!(applied["gain"].as_f64(), Some(0.3));
    assert_eq!((number(&board, "gain"), number(&board, "cell")), (0.3, 20.0));
    assert_eq!(board.undo_name(), Some("Apply Take by Claude"));
    assert!(board
        .activity()
        .entries()
        .any(|entry| entry.origin == Some(EditOrigin::Claude) && entry.summary == "Applied Take 1"));
    assert_eq!(board.undo().as_deref(), Some("Apply Take by Claude"));
    assert_eq!(number(&board, "gain"), 0.6);

    assert_eq!(board.delete_take("c1", "t1").unwrap().name, "Take 1");
    let refused = board.apply_take("c1", "t1", EditOrigin::Designer).unwrap_err();
    assert_eq!(refused.message, "No take t1 on c1. Takes: t2");
    assert!(board.delete_take("c1", "t1").is_err());
    assert!(board.save_take("nope", None).is_err());
    assert_eq!(board.save_take("c1", None).unwrap().id, "t3", "a take id is never used twice");
    assert_eq!(number(&board, "gain"), 0.6, "a refused apply changes nothing");
}

#[test]
fn a_drag_is_one_move_and_claude_waits_for_it() {
    let Fixture { mut board, .. } = fixture();
    let start = board.canvas("c1").unwrap().spec().position.clone();
    board.begin_move("c1").unwrap();
    board.move_canvas("c1", vec![start[0] + 10.0, start[1]], EditOrigin::Designer).unwrap();
    let error = board
        .dispatch(EditOrigin::Claude, "canvas.move", &json!({ "canvas": "c1", "position": [5, 5] }))
        .unwrap_err();
    assert_eq!(error.message, "The designer is moving c1.");
    board.move_canvas("c1", vec![start[0] + 40.0, start[1] + 8.0], EditOrigin::Designer).unwrap();
    board.end_move("c1", false).unwrap();
    assert_eq!(board.undo_name(), Some("Move Canvas"));
    assert_eq!(board.canvas("c1").unwrap().spec().position, vec![start[0] + 40.0, start[1] + 8.0]);
    board.undo();
    assert_eq!(board.canvas("c1").unwrap().spec().position, start);

    board.dispatch(EditOrigin::Claude, "canvas.move", &json!({ "canvas": "c1", "position": [5, 5] })).unwrap();
    assert_eq!(board.undo_name(), Some("Move Canvas by Claude"));
    board.dispatch(EditOrigin::Claude, "canvas.resize", &json!({ "canvas": "c1", "size": [640, 480] })).unwrap();
    assert_eq!(board.undo_name(), Some("Resize Canvas by Claude"));
    assert!(board.activity().entries().any(|entry| entry.summary == "Resized to 640 × 480"));
}
