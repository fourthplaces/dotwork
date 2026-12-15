//! Studio layer resizes through `brushwork.entity.transform`: a book-level `Backplate` parent
//! carries its nested child `Backplate` natively in `.pc` (1 single AST edit on the parent), and
//! a nested scene hold carries its child hold natively via `children` with independent explicit
//! `depth` — zero shadow `editGroup` metadata in `assets/book.json`.

use dotwork_server::workspace_store::{DocOp, WorkspaceTransaction};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider, OpenSessionInput, SessionStore};
use serde_json::{json, Value};

const STUDY: &str = r#"target dotwork/brushwork

public component Orb {
    render Entity {
        style {
            kind: "sphere"
            count: 120
        }
    }
}

public component Study {
    render Book(name: "Study") {
        Backplate hills(id: "hills", role: "far", imageUrl: "assets/layers/hills.png", depth: 0.66, size: 1.12, parallax: [0.013, 0.0028], parallaxDuration: 6.5)
        Backplate cottage(id: "cottage", role: "mid", imageUrl: "assets/layers/cottage.png", depth: 0.48, size: 1.12, parallax: [0.021, 0.0042], parallaxDuration: 6.5, sway: [0.0065, 1.6, 0.9]) {
            Backplate cottage_windows(id: "cottage_windows", role: "light", imageUrl: "assets/layers/cottage_windows.png", depth: 0.475, size: 0.982143, parallax: [0.021, 0.0042], parallaxDuration: 6.5, pulse: [0, 1, 6.2])
        }
        Scene living(name: "Living") {
            Orb house(at: [0.5, 0.6], size: 0.2, depth: 0.3) {
                Orb window(at: [0.5, -0.5], size: 0.25, depth: 0.25)
            }
            Orb tree(at: [0.2, 0.6], size: 0.3)
        }
        Scene calm(name: "Calm") {
            Orb house(at: [0.5, 0.6], size: 0.2) {
                Orb window(at: [0.5, -0.5], size: 0.25)
            }
        }
    }
}
"#;

/// Seeded workspace paintings only — ownership comes strictly from `.pc` AST nesting.
fn seeded_book() -> Value {
    json!({
        "paintings": { "kept_paint": { "dots": [[0.1, 0.2, 0.3]] } },
        "entities": {},
        "scenes": []
    })
}

fn open() -> (std::sync::Arc<SessionStore>, String) {
    open_with_pc(STUDY)
}

fn open_with_pc(pc: &str) -> (std::sync::Arc<SessionStore>, String) {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::disabled(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Brushwork Layers".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .expect("open session");
    let mut seed = WorkspaceTransaction::new("designer", "designer", "Seed peeled metadata");
    seed.ops = vec![DocOp::PutText {
        path: "assets/book.json".to_string(),
        content: seeded_book().to_string(),
        media_type: Some("application/json".to_string()),
        retention: None,
    }];
    store.apply_workspace_transaction(&sid, seed).expect("seed book.json");
    let written = store.write_pc_file(&sid, "brushwork.pc", pc, "designer").expect("write");
    assert!(written.hot_reloaded, "BrushworkReactor should lower assets/book.json");
    (store, sid)
}

fn book(store: &SessionStore, sid: &str) -> Value {
    let bytes = store.get_asset(sid, "book.json").expect("read").expect("book.json exists");
    serde_json::from_slice(&bytes).expect("parse book.json")
}

fn source(store: &SessionStore, sid: &str) -> String {
    store.read_pc_file(sid, "brushwork.pc").unwrap().unwrap()
}

fn transform(store: &SessionStore, sid: &str, params: Value) -> Result<(), String> {
    store
        .dispatch_command(sid, "brushwork.entity.transform", &params, "designer", None)
        .map(|_| ())
}

fn plate<'a>(book: &'a Value, id: &str) -> &'a Value {
    book["backplates"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["id"] == json!(id)))
        .unwrap_or_else(|| panic!("backplate `{id}`: {book}"))
}

fn nums(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_f64).collect(),
        other => other.as_f64().into_iter().collect(),
    }
}

#[track_caller]
fn close(v: &Value, want: &[f64]) {
    let got = nums(v);
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4),
        "got {v}, want {want:?}"
    );
}

/// Sizes of hills / cottage / cottage_windows, plus everything that must never change.
#[track_caller]
fn assert_plates(book: &Value, cottage: f64, windows: f64) {
    close(&plate(book, "hills")["size"], &[1.12]);
    close(&plate(book, "cottage")["size"], &[cottage]);
    close(&plate(book, "cottage_windows")["size"], &[windows]);
    assert_eq!(plate(book, "cottage_windows")["parent"], json!("cottage"));
    close(&plate(book, "cottage")["depth"], &[0.48]);
    close(&plate(book, "cottage_windows")["depth"], &[0.475]);
    close(&plate(book, "cottage_windows")["pulse"], &[0.0, 1.0, 6.2]);
    close(&plate(book, "cottage_windows")["parallax"], &[0.021, 0.0042]);
    close(&plate(book, "cottage")["sway"], &[0.0065, 1.6, 0.9]);
    close(&plate(book, "cottage")["parallaxDuration"], &[6.5]);
    assert!(book["paintings"]["kept_paint"].is_object(), "stored painting kept");
}

#[test]
fn backplate_root_resize_scales_attached_light_in_one_undo() {
    let (store, sid) = open();
    assert_plates(&book(&store, &sid), 1.12, 1.1);

    // Parent resize edits ONLY `cottage` in `.pc`; nested `cottage_windows` inherits scale natively.
    transform(&store, &sid, json!({ "path": "pc/brushwork.pc", "backplateId": "cottage", "size": 1.344 }))
        .expect("resize cottage");
    let resized = source(&store, &sid);
    assert!(resized.contains("1.344") && resized.contains("0.982143"), "{resized}");
    assert_plates(&book(&store, &sid), 1.344, 1.32);

    // One undo restores parent + child effective size; redo replays both.
    assert!(store.undo(&sid).expect("undo").0.is_some());
    assert_eq!(source(&store, &sid), STUDY);
    assert_plates(&book(&store, &sid), 1.12, 1.1);
    assert!(store.redo(&sid).expect("redo").0.is_some());
    assert_eq!(source(&store, &sid), resized);
    assert_plates(&book(&store, &sid), 1.344, 1.32);
    assert!(store.undo(&sid).expect("undo again").0.is_some());

    // A nested child resize divides by parent effective size so only the child changes.
    transform(&store, &sid, json!({ "backplateId": "cottage_windows", "size": 0.9 }))
        .expect("resize light");
    assert_plates(&book(&store, &sid), 1.12, 0.9);
    assert!(store.undo(&sid).expect("undo light").0.is_some());

    // An ungrouped plane changes only itself.
    transform(&store, &sid, json!({ "backplateId": "hills", "size": 1.3 })).expect("resize hills");
    let b = book(&store, &sid);
    close(&plate(&b, "hills")["size"], &[1.3]);
    close(&plate(&b, "cottage")["size"], &[1.12]);
    close(&plate(&b, "cottage_windows")["size"], &[1.1]);
    assert!(store.undo(&sid).expect("undo hills").0.is_some());

    // Missing ids and hold-only args are rejected without touching the source.
    for bad in [
        json!({ "backplateId": "nope", "size": 1.2 }),
        json!({ "backplateId": "cottage", "size": 1.2, "at": [0.1, 0.1] }),
        json!({ "backplateId": "cottage", "size": 1.2, "holdId": "house" }),
        json!({ "backplateId": "cottage" }),
        json!({ "backplateId": "cottage", "size": 0 }),
    ] {
        assert!(transform(&store, &sid, bad.clone()).is_err(), "must reject {bad}");
        assert_eq!(source(&store, &sid), STUDY, "rejected {bad} must not edit");
    }
}

#[test]
fn nested_hold_parent_resize_and_move_carries_child_in_one_ast_op() {
    let (store, sid) = open();
    let hold = |b: &Value, scene: usize, id: &str| b["scenes"][scene]["holds"][id].clone();
    let child = |b: &Value, scene: usize, parent: &str, id: &str| {
        b["scenes"][scene]["holds"][parent]["children"][id].clone()
    };

    // Resizing the parent edits only `house` in `.pc`; nested `window` inherits parent scale/position natively
    // while preserving its own independent explicit `depth`.
    transform(
        &store,
        &sid,
        json!({ "scene": "Living", "holdId": "house", "at": [0.5, 0.6], "size": 0.3 }),
    )
    .expect("resize house");
    let b = book(&store, &sid);
    close(&hold(&b, 0, "house")["size"], &[0.3]);
    close(&child(&b, 0, "house", "window")["at"], &[0.5, -0.5]);
    close(&child(&b, 0, "house", "window")["size"], &[0.25]);
    close(&child(&b, 0, "house", "window")["depth"], &[0.25]);
    close(&hold(&b, 0, "tree")["at"], &[0.2, 0.6]);
    close(&hold(&b, 0, "tree")["size"], &[0.3]);
    close(&hold(&b, 1, "house")["size"], &[0.2]);

    assert!(store.undo(&sid).expect("undo").0.is_some());
    assert_eq!(source(&store, &sid), STUDY, "one undo restores parent");

    // Moving the parent edits only `house`; nested child stays attached natively.
    transform(&store, &sid, json!({ "scene": "Living", "holdId": "house", "at": [0.4, 0.6] }))
        .expect("move house");
    let b = book(&store, &sid);
    close(&hold(&b, 0, "house")["at"], &[0.4, 0.6]);
    close(&child(&b, 0, "house", "window")["at"], &[0.5, -0.5]);
    close(&hold(&b, 0, "tree")["at"], &[0.2, 0.6]);
    assert!(store.undo(&sid).expect("undo move").0.is_some());

    // A nested child edits alone.
    transform(&store, &sid, json!({ "scene": "Living", "holdId": "window", "size": 0.4 }))
        .expect("resize window");
    let b = book(&store, &sid);
    close(&child(&b, 0, "house", "window")["size"], &[0.4]);
    close(&hold(&b, 0, "house")["size"], &[0.2]);
    close(&hold(&b, 0, "house")["at"], &[0.5, 0.6]);
}

#[test]
fn brushwork_transform_persists_visibility_delete_backplate_depth_and_book_look_to_pc_with_undo() {
    let (store, sid) = open();

    // 1. Hold visibility toggle (`visible: false` -> alpha 0, then `visible: true` removes arg).
    transform(&store, &sid, json!({ "scene": "Living", "holdId": "tree", "visible": false }))
        .expect("hide tree");
    let b = book(&store, &sid);
    assert_eq!(b["scenes"][0]["holds"]["tree"]["visible"], json!(false));
    close(&b["scenes"][0]["holds"]["tree"]["alpha"], &[0.0]);
    assert!(source(&store, &sid).contains("visible: false"));

    transform(&store, &sid, json!({ "scene": "Living", "holdId": "tree", "visible": true }))
        .expect("show tree");
    let b = book(&store, &sid);
    assert!(b["scenes"][0]["holds"]["tree"].get("visible").is_none());
    assert!(!source(&store, &sid).contains("visible: false"));

    // 2. Backplate depth & visibility persist directly into `.pc` and undo cleanly.
    transform(&store, &sid, json!({ "backplateId": "hills", "depth": 0.42, "visible": false }))
        .expect("adjust hills depth and visibility");
    let b = book(&store, &sid);
    close(&plate(&b, "hills")["depth"], &[0.42]);
    assert_eq!(plate(&b, "hills")["visible"], json!(false));
    assert!(store.undo(&sid).expect("undo hills").0.is_some());
    let b = book(&store, &sid);
    close(&plate(&b, "hills")["depth"], &[0.66]);
    assert!(plate(&b, "hills").get("visible").is_none());

    // 3. Root `Book` concrete surface style persists directly into `.pc` and undoes cleanly.
    transform(
        &store,
        &sid,
        json!({ "bookStyle": { "paper": 0.45, "glow": 0.8, "ground": [16, 20, 32] } }),
    )
    .expect("set bookStyle");
    let b = book(&store, &sid);
    close(&b["look"]["paper"], &[0.45]);
    close(&b["look"]["glow"], &[0.8]);
    assert_eq!(b["look"]["ground"], json!([16, 20, 32]));
    assert!(source(&store, &sid).contains("paper: 0.45"));
    assert!(store.undo(&sid).expect("undo bookStyle").0.is_some());
    assert!(book(&store, &sid).get("look").is_none());

    // 4. Deleting a hold removes it from `.pc` and one session undo restores it cleanly.
    transform(&store, &sid, json!({ "scene": "Living", "holdId": "tree", "delete": true }))
        .expect("delete tree hold");
    assert!(book(&store, &sid)["scenes"][0]["holds"].get("tree").is_none());
    assert!(store.undo(&sid).expect("undo delete").0.is_some());
    assert!(book(&store, &sid)["scenes"][0]["holds"].get("tree").is_some());
}

#[test]
fn brushwork_transform_persists_book_style_knobs_hold_scalars_and_scene_ops_to_pc_with_undo() {
    let (store, sid) = open();

    // 1. Book `style { ... }` surface knobs persist to `.pc` and lower into `book.look`.
    transform(
        &store,
        &sid,
        json!({
            "bookStyle": { "glow": 1.45, "grain": 0.3, "ground": [16, 20, 32] }
        }),
    )
    .expect("set bookStyle");
    let b = book(&store, &sid);
    assert!(b["look"].get("preset").is_none(), "no legacy preset string");
    close(&b["look"]["glow"], &[1.45]);
    close(&b["look"]["grain"], &[0.3]);
    assert_eq!(b["look"]["ground"], json!([16, 20, 32]));
    let pc_after_style = source(&store, &sid);
    assert!(pc_after_style.contains("glow: 1.45"));
    assert!(pc_after_style.contains("#101420"));

    // Resetting style removes old style decls from `.pc`.
    transform(
        &store,
        &sid,
        json!({ "resetBookStyle": true }),
    )
    .expect("reset bookStyle");
    let b = book(&store, &sid);
    assert!(b.get("look").is_none(), "resetBookStyle clears book.look");
    assert!(!source(&store, &sid).contains("glow: 1.45"));

    // 2. Hold scalar inspector edits (`dots`, `brush`, `palette`) persist straight to `.pc`.
    transform(
        &store,
        &sid,
        json!({
            "scene": "Living",
            "holdId": "tree",
            "dots": 1600,
            "brush": 0.55,
            "palette": "#3366cc"
        }),
    )
    .expect("set hold scalar fields");
    let b = book(&store, &sid);
    close(&b["scenes"][0]["holds"]["tree"]["dots"], &[1600.0]);
    close(&b["scenes"][0]["holds"]["tree"]["brush"], &[0.55]);
    assert!(b["scenes"][0]["holds"]["tree"]["palette"].is_array());

    // 3. Scene add, rename, and remove persist directly as `Scene` AST nodes with clean undo!
    let initial_scenes = book(&store, &sid)["scenes"].as_array().unwrap().len();
    transform(
        &store,
        &sid,
        json!({ "sceneOp": { "kind": "add", "label": "Storm", "fromSceneIndex": 0 } }),
    )
    .expect("add scene");
    let b = book(&store, &sid);
    let scenes = b["scenes"].as_array().unwrap();
    assert_eq!(scenes.len(), initial_scenes + 1);
    assert_eq!(scenes[initial_scenes]["name"], json!("Storm"));

    transform(
        &store,
        &sid,
        json!({ "sceneOp": { "kind": "rename", "sceneIndex": initial_scenes, "label": "Gale" } }),
    )
    .expect("rename scene");
    assert_eq!(book(&store, &sid)["scenes"][initial_scenes]["name"], json!("Gale"));

    transform(
        &store,
        &sid,
        json!({ "sceneOp": { "kind": "remove", "sceneIndex": initial_scenes } }),
    )
    .expect("remove scene");
    assert_eq!(book(&store, &sid)["scenes"].as_array().unwrap().len(), initial_scenes);

    // One session undo restores the removed "Gale" scene!
    assert!(store.undo(&sid).expect("undo remove scene").0.is_some());
    let b = book(&store, &sid);
    assert_eq!(b["scenes"].as_array().unwrap().len(), initial_scenes + 1);
    assert_eq!(b["scenes"][initial_scenes]["name"], json!("Gale"));

    // 4. Add -> delete -> add never duplicates AST IDs or scene names, and backplate rejects hold-only fields.
    transform(
        &store,
        &sid,
        json!({ "sceneOp": { "kind": "remove", "sceneIndex": 0 } }),
    )
    .expect("remove first scene");
    transform(
        &store,
        &sid,
        json!({ "sceneOp": { "kind": "add", "label": "Gale", "fromSceneIndex": 0 } }),
    )
    .expect("add duplicate-named scene after delete");
    let b = book(&store, &sid);
    let names: Vec<&str> = b["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    let unique_names: std::collections::HashSet<&str> = names.iter().copied().collect();
    assert_eq!(names.len(), unique_names.len(), "scene names must stay unique: {names:?}");

    // Renaming a scene onto an existing scene's name deduplicates instead of colliding.
    transform(
        &store,
        &sid,
        json!({ "sceneOp": { "kind": "rename", "sceneIndex": 0, "label": "Gale" } }),
    )
    .expect("rename scene onto existing name");
    let b = book(&store, &sid);
    let renamed: Vec<&str> = b["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    let unique_renamed: std::collections::HashSet<&str> = renamed.iter().copied().collect();
    assert_eq!(renamed.len(), unique_renamed.len(), "renamed scene names must stay unique: {renamed:?}");

    // Every AST node ID in the resulting .pc document must be unique across elements, styles, etc.
    let pc_src = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    let parsed = paperclip::parser::parse_document(&pc_src, "brushwork.pc").expect("parse brushwork.pc");
    let doc_ids = paperclip::collect_document_ids(&parsed);
    assert!(doc_ids.len() >= 10, "expected parsed document to carry AST IDs");

    // Strict allowlist + mutual-exclusion target checks.
    let stray_err = transform(
        &store,
        &sid,
        json!({ "backplateId": "hills", "dots": 500 }),
    )
    .expect_err("backplateId must reject hold-only dots field");
    assert!(stray_err.contains("dots"), "unexpected err: {stray_err}");

    let unknown_err = transform(
        &store,
        &sid,
        json!({ "backplateId": "hills", "size": 1.2, "unknownKnob": 42 }),
    )
    .expect_err("backplateId must reject unknown fields via strict allowlist");
    assert!(unknown_err.contains("unknownKnob"), "unexpected err: {unknown_err}");

    let mixed_err = transform(
        &store,
        &sid,
        json!({ "backplateId": "hills", "bookStyle": { "glow": 0.5 } }),
    )
    .expect_err("combining backplateId and bookStyle must fail closed");
    assert!(mixed_err.contains("cannot combine"), "unexpected err: {mixed_err}");

    // Strict value & inner-key guards fail closed cleanly (while valid Studio JS surface dials still persist).
    transform(&store, &sid, json!({ "bookStyle": { "painterly": 0.72 } }))
        .expect("known Studio JS dial must persist to .pc Book style");
    assert!(store.undo(&sid).expect("undo painterly").0.is_some());
    for bad in [
        json!({ "bookLook": "watercolour" }),
        json!({ "bookStyle": { "preset": "watercolour" } }),
        json!({ "bookStyle": { "glwo": 0.8 } }),
        json!({ "bookStyle": { "glow": "high" } }),
        json!({ "bookStyle": { "glow": true } }),
        json!({ "backplateId": "hills", "depth": "far" }),
        json!({ "backplateId": "hills", "visible": "yes" }),
        json!({ "backplateId": "hills", "delete": true, "depth": 0.5 }),
        json!({ "scene": "Calm", "holdId": "house", "delete": true, "size": 0.5 }),
        json!({ "scene": "Calm", "holdId": "house", "size": -0.2 }),
        json!({ "scene": "Calm", "holdId": "house", "brush": 0.0 }),
        json!({ "scene": "Calm", "holdId": "house", "dots": 12.5 }),
        json!({ "sceneOp": { "kind": "add", "fromSceneIndex": 99 } }),
        json!({ "sceneOp": { "kind": "add", "label": "" } }),
        json!({ "sceneOp": { "kind": "rename", "sceneIndex": 0, "label": "X", "extra": 1 } }),
    ] {
        assert!(transform(&store, &sid, bad.clone()).is_err(), "must reject {bad}");
    }
    // Component shorthand `render Entity { style { kind: "sphere" count: 120 } }` lowers to canonical `forms.main`.
    let b_orb = book(&store, &sid);
    assert_eq!(
        b_orb["entities"]["house"]["forms"]["main"]["painting"]["shape"],
        json!("ball"),
        "component style-kind shorthand must synthesize canonical forms.main: {}",
        b_orb["entities"]["house"]
    );
}

#[test]
fn scene_extends_inherited_hold_edits_materialize_overrides_and_honor_visible_precedence() {
    let pc = r#"
target dotwork/brushwork

public component Lantern {
  render Entity {
    style {
      kind: "sphere"
      count: 120
    }
  }
}

public component Story {
  render Book(name: "Extends") {
    Scene dawn(name: "Dawn") {
      Lantern lantern(at: [0.3, 0.5], size: 0.14)
      Lantern ghost(at: [0.7, 0.5], size: 0.12, visible: false)
    }
    Scene dusk extends dawn(name: "Dusk") {
      Lantern ghost(alpha: 0.6)
    }
  }
}
"#;
    let (store, sid) = open_with_pc(pc);

    // 1. Inherited `ghost(visible: false)` + derived `alpha: 0.6` MUST stay hidden (`alpha == 0.0`).
    let b0 = book(&store, &sid);
    assert_eq!(b0["scenes"][1]["holds"]["ghost"]["visible"], json!(false));
    assert_eq!(b0["scenes"][1]["holds"]["ghost"]["alpha"], json!(0.0));

    // 2. Explicitly setting `visible: true` on `dusk/ghost` unhides it cleanly.
    transform(
        &store,
        &sid,
        json!({ "scene": "Dusk", "holdId": "ghost", "visible": true }),
    )
    .expect("unhide inherited ghost in Dusk");
    let b1 = book(&store, &sid);
    assert_eq!(b1["scenes"][0]["holds"]["ghost"]["visible"], json!(false), "Dawn stays hidden");
    assert_eq!(b1["scenes"][1]["holds"]["ghost"]["visible"], json!(true), "Dusk ghost is visible");
    assert_eq!(b1["scenes"][1]["holds"]["ghost"]["alpha"], json!(0.6), "Dusk explicit alpha survives");

    // 3. Editing inherited `lantern` in `Dusk` materializes a derived override without touching `Dawn`.
    transform(
        &store,
        &sid,
        json!({ "scene": "Dusk", "holdId": "lantern", "at": [0.8, 0.25], "size": 0.2 }),
    )
    .expect("transform inherited lantern in Dusk");
    let b2 = book(&store, &sid);
    assert_eq!(b2["scenes"][0]["holds"]["lantern"]["at"], json!([0.3, 0.5]), "Dawn lantern untouched");
    assert_eq!(b2["scenes"][1]["holds"]["lantern"]["at"], json!([0.8, 0.25]), "Dusk lantern moved");
    assert_eq!(b2["scenes"][1]["holds"]["lantern"]["size"], json!(0.2), "Dusk lantern resized");

    // 4. Undo reverts the materialized override cleanly.
    assert!(store.undo(&sid).expect("undo Dusk lantern override").0.is_some());
    let b3 = book(&store, &sid);
    assert_eq!(b3["scenes"][1]["holds"]["lantern"]["at"], json!([0.3, 0.5]), "undo restores inheritance");

    // 5. Editing an inherited hold THEN deleting it MUST remove it from Dusk (never resurrect Dawn's hold!).
    transform(
        &store,
        &sid,
        json!({ "scene": "Dusk", "holdId": "lantern", "at": [0.75, 0.3] }),
    )
    .expect("re-materialize lantern override in Dusk");
    transform(
        &store,
        &sid,
        json!({ "scene": "Dusk", "holdId": "lantern", "delete": true }),
    )
    .expect("delete overridden inherited lantern in Dusk");
    let b4 = book(&store, &sid);
    assert!(b4["scenes"][0]["holds"].get("lantern").is_some(), "Dawn still has lantern");
    assert!(
        b4["scenes"][1]["holds"].get("lantern").is_none(),
        "deleting overridden inherited hold must NOT resurrect Dawn's base hold"
    );

    // 6. Nested inherited hold edit stays nested under its parent without creating a top-level duplicate.
    let nested_pc = r#"
target dotwork/brushwork

public component Lantern {
  render Entity {
    style {
      kind: "sphere"
      count: 120
    }
  }
}

public component Story {
  render Book(name: "NestedExtends") {
    Scene dawn(name: "Dawn") {
      Lantern ship(at: [0.4, 0.5], size: 0.25) {
        Lantern lamp(at: [0.2, -0.1], size: 0.3)
      }
    }
    Scene dusk extends dawn(name: "Dusk") {}
  }
}
"#;
    let (nstore, nsid) = open_with_pc(nested_pc);
    transform(
        &nstore,
        &nsid,
        json!({ "scene": "Dusk", "holdId": "lamp", "at": [0.5, -0.2] }),
    )
    .expect("edit nested inherited lamp in Dusk");
    let nb = book(&nstore, &nsid);
    assert!(
        nb["scenes"][1]["holds"].get("lamp").is_none(),
        "nested inherited override must NOT appear as a top-level hold in Dusk"
    );
    assert_eq!(
        nb["scenes"][1]["holds"]["ship"]["children"]["lamp"]["at"],
        json!([0.5, -0.2]),
        "nested inherited override merges into ship.children.lamp"
    );
    assert_eq!(
        nb["scenes"][0]["holds"]["ship"]["children"]["lamp"]["at"],
        json!([0.2, -0.1]),
        "Dawn's nested lamp stays untouched"
    );

    // 7. Renaming Dusk to `dawn` (an existing scene's alias!) deduplicates instead of colliding.
    transform(
        &nstore,
        &nsid,
        json!({ "sceneOp": { "kind": "rename", "sceneIndex": 1, "label": "dawn" } }),
    )
    .expect("rename scene onto existing scene alias");
    let nb2 = book(&nstore, &nsid);
    assert_ne!(
        nb2["scenes"][1]["name"],
        json!("dawn"),
        "rename must deduplicate against existing scene aliases"
    );

    // 8. Removing a base Scene while another Scene `extends` it must fail closed via BOTH `sceneOp` AND `elementId` alias!
    let remove_base_err = transform(
        &nstore,
        &nsid,
        json!({ "sceneOp": { "kind": "remove", "sceneIndex": 0 } }),
    )
    .expect_err("cannot remove base Scene while Dusk extends it");
    assert!(remove_base_err.contains("extends"), "unexpected err: {remove_base_err}");
    let remove_by_alias_err = transform(
        &nstore,
        &nsid,
        json!({ "elementId": "dawn", "delete": true }),
    )
    .expect_err("elementId alias delete must NOT bypass Scene extends guard");
    assert!(remove_by_alias_err.contains("extends"), "unexpected err: {remove_by_alias_err}");

    // 9. Bare tag `"Scene"`, `"Book"`, top-level component name `"Story"`, non-boolean `resetBookStyle`,
    //    and out-of-range `trail: 1.0` must all fail closed.
    assert!(transform(&nstore, &nsid, json!({ "elementId": "Scene", "delete": true })).is_err());
    assert!(transform(&nstore, &nsid, json!({ "elementId": "Book", "delete": true })).is_err());
    assert!(transform(&nstore, &nsid, json!({ "elementId": "Story", "delete": true })).is_err());
    assert!(transform(&nstore, &nsid, json!({ "resetBookStyle": "true" })).is_err());
    assert!(transform(&nstore, &nsid, json!({ "bookStyle": { "trail": 1.0 } })).is_err());

    // 9. Overriding an inherited inline `Entity(kind: ...)` preserves its entity identity & shape.
    let inline_pc = r#"
target dotwork/brushwork

public component InlineStory {
  render Book(name: "InlineExtends") {
    Scene dawn(name: "Dawn") {
      Entity orb(kind: "ball", dots: 48, at: [0.25, 0.5], size: 0.2) {
        style { palette: #ff8844 }
      }
    }
    Scene dusk extends dawn(name: "Dusk") {}
  }
}
"#;
    let (istore, isid) = open_with_pc(inline_pc);
    transform(
        &istore,
        &isid,
        json!({ "scene": "Dusk", "holdId": "orb", "at": [0.75, 0.4] }),
    )
    .expect("override inherited inline Entity in Dusk");
    let ib = book(&istore, &isid);
    assert_eq!(ib["scenes"][1]["holds"]["orb"]["at"], json!([0.75, 0.4]));
    assert!(
        ib["entities"].as_object().unwrap().len() == 1
            && ib["entities"]["orb"]["forms"]["main"]["painting"]["shape"] == json!("ball")
            && ib["entities"]["orb"]["forms"]["main"]["painting"]["dots"] == json!(48),
        "inline Entity override must reuse base entity `orb` with integer dots=48: {}",
        ib["entities"]
    );
    assert!(
        ib["scenes"][1]["holds"]["orb"].get("of").is_none(),
        "reused inline Entity hold keeps canonical entity id `orb`"
    );
}
