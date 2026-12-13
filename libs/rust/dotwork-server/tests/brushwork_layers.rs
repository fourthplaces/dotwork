//! Studio layer resizes through `brushwork.entity.transform`: a book-level `Backplate` root carries
//! its attached light, and a hold edit-group root carries its members — both from the generated
//! `editGroup` metadata in `assets/book.json`, written to the `.pc` source in one undoable batch.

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
        Backplate cottage(id: "cottage", role: "mid", imageUrl: "assets/layers/cottage.png", depth: 0.48, size: 1.12, parallax: [0.021, 0.0042], parallaxDuration: 6.5, sway: [0.0065, 1.6, 0.9])
        Backplate cottage_windows(id: "cottage_windows", role: "light", imageUrl: "assets/layers/cottage_windows.png", depth: 0.475, size: 1.1, parallax: [0.021, 0.0042], parallaxDuration: 6.5, pulse: [0, 1, 6.2])
        Scene living(name: "Living") {
            Orb house(at: [0.5, 0.6], size: 0.2, depth: 0.3)
            Orb window(at: [0.6, 0.5], size: 0.05, depth: 0.25)
            Orb tree(at: [0.2, 0.6], size: 0.3)
        }
        Scene calm(name: "Calm") {
            Orb house(at: [0.5, 0.6], size: 0.2)
            Orb window(at: [0.6, 0.5], size: 0.05)
        }
    }
}
"#;

/// Generated metadata as a peeled exploration leaves it: the light → mid pairing on the manifest
/// and on both scenes' holds.
fn seeded_book() -> Value {
    let group = json!({ "house": { "editGroup": "house" }, "window": { "editGroup": "house" } });
    json!({
        "layeredManifest": {
            "version": 1,
            "layers": [
                { "id": "hills", "role": "far", "renderMode": "plane" },
                { "id": "cottage", "role": "mid", "renderMode": "plane", "editGroup": "cottage" },
                { "id": "cottage_windows", "role": "light", "renderMode": "plane", "editGroup": "cottage" }
            ]
        },
        "paintings": { "kept_paint": { "dots": [[0.1, 0.2, 0.3]] } },
        "entities": {},
        "scenes": [
            { "name": "Living", "holds": group },
            { "name": "Calm", "holds": group }
        ]
    })
}

fn open() -> (std::sync::Arc<SessionStore>, String) {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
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
    let written = store.write_pc_file(&sid, "brushwork.pc", STUDY, "designer").expect("write");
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
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9),
        "got {v}, want {want:?}"
    );
}

/// Sizes of hills / cottage / cottage_windows, plus everything that must never change.
#[track_caller]
fn assert_plates(book: &Value, cottage: f64, windows: f64) {
    close(&plate(book, "hills")["size"], &[1.12]);
    close(&plate(book, "cottage")["size"], &[cottage]);
    close(&plate(book, "cottage_windows")["size"], &[windows]);
    close(&plate(book, "cottage")["depth"], &[0.48]);
    close(&plate(book, "cottage_windows")["depth"], &[0.475]);
    close(&plate(book, "cottage_windows")["pulse"], &[0.0, 1.0, 6.2]);
    close(&plate(book, "cottage_windows")["parallax"], &[0.021, 0.0042]);
    close(&plate(book, "cottage")["sway"], &[0.0065, 1.6, 0.9]);
    close(&plate(book, "cottage")["parallaxDuration"], &[6.5]);
    assert_eq!(book["layeredManifest"]["layers"][2]["editGroup"], json!("cottage"));
    assert!(book["paintings"]["kept_paint"].is_object(), "stored painting kept");
}

#[test]
fn backplate_root_resize_scales_attached_light_in_one_undo() {
    let (store, sid) = open();
    assert_plates(&book(&store, &sid), 1.12, 1.1);

    // Root: the attached light scales by the same 1.2 from its own lowered size.
    transform(&store, &sid, json!({ "path": "pc/brushwork.pc", "backplateId": "cottage", "size": 1.344 }))
        .expect("resize cottage");
    let resized = source(&store, &sid);
    assert!(resized.contains("1.344") && resized.contains("1.32"), "{resized}");
    assert_plates(&book(&store, &sid), 1.344, 1.32);

    // One undo restores root + light; redo replays both.
    assert!(store.undo(&sid).expect("undo").0.is_some());
    assert_eq!(source(&store, &sid), STUDY);
    assert_plates(&book(&store, &sid), 1.12, 1.1);
    assert!(store.redo(&sid).expect("redo").0.is_some());
    assert_eq!(source(&store, &sid), resized);
    assert_plates(&book(&store, &sid), 1.344, 1.32);
    assert!(store.undo(&sid).expect("undo again").0.is_some());

    // A direct child changes only itself.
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
fn hold_group_root_resize_scales_members_about_root_in_one_undo() {
    let (store, sid) = open();
    let hold = |b: &Value, scene: usize, id: &str| b["scenes"][scene]["holds"][id].clone();

    // 1.5x about the root's position; members keep their own depth.
    transform(
        &store,
        &sid,
        json!({ "scene": "Living", "holdId": "house", "at": [0.5, 0.6], "size": 0.3 }),
    )
    .expect("resize house");
    let b = book(&store, &sid);
    close(&hold(&b, 0, "house")["size"], &[0.3]);
    close(&hold(&b, 0, "window")["at"], &[0.65, 0.45]);
    close(&hold(&b, 0, "window")["size"], &[0.075]);
    close(&hold(&b, 0, "window")["depth"], &[0.25]);
    close(&hold(&b, 0, "tree")["at"], &[0.2, 0.6]);
    close(&hold(&b, 0, "tree")["size"], &[0.3]);
    close(&hold(&b, 1, "house")["size"], &[0.2]);
    close(&hold(&b, 1, "window")["at"], &[0.6, 0.5]);
    close(&hold(&b, 1, "window")["size"], &[0.05]);

    assert!(store.undo(&sid).expect("undo").0.is_some());
    assert_eq!(source(&store, &sid), STUDY, "one undo restores root + member");
    let b = book(&store, &sid);
    close(&hold(&b, 0, "window")["at"], &[0.6, 0.5]);
    close(&hold(&b, 0, "window")["size"], &[0.05]);

    // Moving the root moves members by the same offset, sizes untouched.
    transform(&store, &sid, json!({ "scene": "Living", "holdId": "house", "at": [0.4, 0.6] }))
        .expect("move house");
    let b = book(&store, &sid);
    close(&hold(&b, 0, "window")["at"], &[0.5, 0.5]);
    close(&hold(&b, 0, "window")["size"], &[0.05]);
    close(&hold(&b, 0, "tree")["at"], &[0.2, 0.6]);
    assert!(store.undo(&sid).expect("undo move").0.is_some());

    // A member edits alone.
    transform(&store, &sid, json!({ "scene": "Living", "holdId": "window", "size": 0.08 }))
        .expect("resize window");
    let b = book(&store, &sid);
    close(&hold(&b, 0, "window")["size"], &[0.08]);
    close(&hold(&b, 0, "house")["size"], &[0.2]);
    close(&hold(&b, 0, "house")["at"], &[0.5, 0.6]);
}
