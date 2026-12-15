//! Shared Brushwork component library + theme tokens -> multi-scene Book propagation through the
//! real Studio `SessionStore` path (in-memory `.pc` files, no AI/model calls).

use dotwork_server::workspace_store::{DocOp, WorkspaceTransaction};
use dotwork_server::{AutoVisionProvider, LlmDesignerProvider, OpenSessionInput, SessionStore};
use serde_json::{json, Value};

const THEME_V1: &str = r#"target any

public token ink = #2b4c7e
public token glow = #f5e2a8
"#;

const THEME_V2: &str = r#"target any

public token ink = #9a3c5d
public token glow = #f5e2a8
"#;

fn library(count: u32) -> String {
    format!(
        r#"target dotwork/brushwork
import "./theme.pc" as theme

public token hero = "right"

/**
 * @id("bloom")
 */
public component Bloom {{
    render Entity {{
        style {{
            kind: "sphere"
            count: {count}
            palette: [var(theme.ink), var(theme.glow)]
        }}
    }}
}}
"#
    )
}

const SCENES: &str = r#"target dotwork/brushwork
import "./shared.pc" as lib

public component Voyage {
    render Book {
        Scene dawn {
            lib.Bloom dawnLeft(id: "left", at: [0.25, 0.5], size: 0.14)
            lib.Bloom dawnRight(id: lib.hero, at: [0.75, 0.5], size: 0.14)
        }

        Scene dusk {
            lib.Bloom duskLeft(id: "left", at: [0.5, 0.4], size: 0.2)
            lib.Bloom duskRight(id: lib.hero, at: [0.8, 0.6], size: 0.12)
        }
    }
}
"#;

#[test]
fn shared_library_and_theme_edits_regenerate_importing_book_with_scoped_undo_redo() {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::disabled(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Brushwork Shared Library".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .expect("open session");

    store.write_pc_file(&sid, "theme.pc", THEME_V1, "designer").expect("write theme.pc");
    store
        .write_pc_file(&sid, "shared.pc", &library(600), "designer")
        .expect("write shared.pc");
    let written = store
        .write_pc_file(&sid, "brushwork.pc", SCENES, "designer")
        .expect("write brushwork.pc");
    assert!(written.hot_reloaded, "BrushworkReactor should lower assets/book.json");

    let read_book = |label: &str| -> Value {
        let bytes = store
            .get_asset(&sid, "book.json")
            .expect(label)
            .expect("book.json exists");
        serde_json::from_slice(&bytes).expect("parse book.json")
    };
    let lower = |v: &Value| v.to_string().to_ascii_lowercase();
    let hold_at = |book: &Value, scene: usize, id: &str| book["scenes"][scene]["holds"][id]["at"].clone();

    let v1 = read_book("book v1");
    assert_eq!(v1["scenes"].as_array().map(Vec::len), Some(2), "book: {v1}");
    assert_eq!(hold_at(&v1, 0, "left"), json!([0.25, 0.5]));
    assert_eq!(hold_at(&v1, 0, "right"), json!([0.75, 0.5]));
    assert_eq!(hold_at(&v1, 1, "left"), json!([0.5, 0.4]));
    assert!(lower(&v1).contains("#2b4c7e"), "theme ink must reach the Book: {v1}");
    assert!(lower(&v1["entities"]).contains("600"));

    // 1. Theme token edit (target any, two hops away) propagates into the importing Book.
    let theme_edit = store
        .write_pc_file(&sid, "theme.pc", THEME_V2, "designer")
        .expect("edit theme.pc");
    assert!(theme_edit.hot_reloaded, "theme edit should re-lower the importing Book");
    let v2 = read_book("book v2");
    assert!(lower(&v2).contains("#9a3c5d"), "edited ink must propagate: {v2}");
    assert!(!lower(&v2).contains("#2b4c7e"), "stale ink must be gone: {v2}");
    assert_eq!(hold_at(&v2, 0, "right"), json!([0.75, 0.5]));

    // 2. Shared component library edit (Book-less brushwork file) regenerates the importing Book
    //    and must not clobber it with an empty/unrelated lowering.
    let lib_edit = store
        .write_pc_file(&sid, "shared.pc", &library(900), "designer")
        .expect("edit shared.pc");
    assert!(lib_edit.hot_reloaded, "library edit should re-lower the importing Book");
    let v3 = read_book("book v3");
    assert_eq!(v3["scenes"].as_array().map(Vec::len), Some(2), "book: {v3}");
    assert!(lower(&v3["entities"]).contains("900"), "entities: {}", v3["entities"]);
    assert!(!lower(&v3["entities"]).contains("600"), "entities: {}", v3["entities"]);
    assert!(lower(&v3).contains("#9a3c5d"));

    // 3. Stable `holdId` "right" is reused by both scenes under different local names: an
    //    unqualified transform is ambiguous and must be rejected without editing anything.
    let ambiguous = store.dispatch_command(
        &sid,
        "brushwork.entity.transform",
        &json!({ "path": "brushwork.pc", "holdId": "right", "at": [0.1, 0.1] }),
        "designer",
        None,
    );
    assert!(ambiguous.is_err(), "ambiguous stable id without scene must be rejected");
    assert_eq!(store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap(), SCENES);

    let ids_intact = |pc: &str| {
        for decl in [
            r#"dawnLeft(id: "left""#,
            "dawnRight(id: lib.hero",
            r#"duskLeft(id: "left""#,
            "duskRight(id: lib.hero",
        ] {
            assert!(pc.contains(decl), "`{decl}` must survive unchanged:\n{pc}");
        }
    };

    // A local instance name is not a stable hold id: `holdId: "dawnRight"` must be rejected
    // rather than falling back to name addressing.
    let by_local_name = store.dispatch_command(
        &sid,
        "brushwork.entity.transform",
        &json!({ "path": "brushwork.pc", "scene": "dawn", "holdId": "dawnRight", "at": [0.1, 0.1] }),
        "designer",
        None,
    );
    assert!(by_local_name.is_err(), "local name must not resolve as a stable holdId");
    assert_eq!(store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap(), SCENES);

    // Scoped transform of stable id "right" (from token `lib.hero`) in `dawn` (local name `dawnRight`) leaves the
    // sibling and `dusk`'s own "right" alone.
    store
        .dispatch_command(
            &sid,
            "brushwork.entity.transform",
            &json!({
                "path": "brushwork.pc",
                "scene": "dawn",
                "holdId": "right",
                "at": [0.66, 0.33],
                "size": 0.18
            }),
            "designer",
            None,
        )
        .expect("dispatch brushwork.entity.transform");
    let pc_after = store
        .read_pc_file(&sid, "brushwork.pc")
        .expect("read brushwork.pc")
        .expect("brushwork.pc exists");
    assert!(pc_after.contains("0.66") && pc_after.contains("0.33"));
    ids_intact(&pc_after);
    let shared_after = store
        .read_pc_file(&sid, "shared.pc")
        .expect("read shared.pc")
        .expect("shared.pc exists");
    assert_eq!(shared_after, library(900), "shared library must be untouched by instance edit");

    let v4 = read_book("book v4");
    assert_eq!(hold_at(&v4, 0, "right"), json!([0.66, 0.33]));
    assert_eq!(v4["scenes"][0]["holds"]["right"]["size"], json!(0.18));
    assert_eq!(hold_at(&v4, 0, "left"), json!([0.25, 0.5]), "sibling instance untouched");
    assert_eq!(hold_at(&v4, 1, "left"), json!([0.5, 0.4]), "other scene untouched");
    assert_eq!(hold_at(&v4, 1, "right"), json!([0.8, 0.6]), "other scene's same id untouched");
    assert_eq!(v4["scenes"][1]["holds"]["right"]["size"], json!(0.12));
    assert!(lower(&v4["entities"]).contains("900"));

    // 4. Undo restores source + Book atomically, across the transform and the library edit.
    let (cp, _) = store.undo(&sid).expect("undo transform");
    assert!(cp.is_some());
    let u1 = read_book("book after undo 1");
    assert_eq!(hold_at(&u1, 0, "right"), json!([0.75, 0.5]));
    assert!(lower(&u1["entities"]).contains("900"));
    let pc_u1 = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    assert!(!pc_u1.contains("0.66"));
    ids_intact(&pc_u1);
    assert_eq!(hold_at(&u1, 1, "right"), json!([0.8, 0.6]));

    let (cp, _) = store.undo(&sid).expect("undo library edit");
    assert!(cp.is_some());
    let u2 = read_book("book after undo 2");
    assert!(lower(&u2["entities"]).contains("600"), "entities: {}", u2["entities"]);
    assert_eq!(store.read_pc_file(&sid, "shared.pc").unwrap().unwrap(), library(600));

    // 5. Redo replays both.
    let (cp, _) = store.redo(&sid).expect("redo library edit");
    assert!(cp.is_some());
    assert!(lower(&read_book("redo 1")["entities"]).contains("900"));
    let (cp, _) = store.redo(&sid).expect("redo transform");
    assert!(cp.is_some());
    let r2 = read_book("redo 2");
    assert_eq!(hold_at(&r2, 0, "right"), json!([0.66, 0.33]));
    assert_eq!(hold_at(&r2, 0, "left"), json!([0.25, 0.5]));
    assert_eq!(hold_at(&r2, 1, "left"), json!([0.5, 0.4]));
    assert_eq!(hold_at(&r2, 1, "right"), json!([0.8, 0.6]));
    ids_intact(&store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap());
}

/// Same local actor name (`hero`) in two named scenes; Dawn nests `lantern` under `hero`.
/// The canonical `sky` backplate is source-authored as a direct child of `Book`, as a real
/// generated (peeled) project would author it, linking the workspace image asset.
const STAGED_SCENES: &str = r#"target dotwork/brushwork
import "./shared.pc" as lib

public component Voyage {
    render Book {
        Backplate sky(id: "sky", role: "far", imageUrl: "assets/layers/sky.png", depth: 0.9, size: 1.0)

        Scene dawn(name: "Dawn") {
            lib.Bloom hero(at: [0.3, 0.5], size: 0.2, depth: 0.2) {
                lib.Bloom lantern(at: [2, 0], size: 0.5)
            }
        }

        Scene dusk(name: "Dusk") {
            lib.Bloom hero(at: [0.4, 0.6], size: 0.2, depth: 0.2)
            lib.Bloom lantern(at: [0.6, 0.4], size: 0.1)
        }
    }
}
"#;

const SKY_PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 7, 7, 7];

/// Depth authored on `Backplate sky` in `STAGED_SCENES`.
const SOURCE_SKY_DEPTH: f64 = 0.9;
/// Different depth left on the stale seeded `book.json` sky; must never win over source.
const STALE_SKY_DEPTH: f64 = 0.35;

/// What a peeled exploration left in the workspace: calibrated look/changes, a multiplane
/// backplate + layered manifest linking a real image asset, sampled paintings, and generated
/// `editGroup` links — plus stale placements, a stale `sky` depth that the source-authored
/// `Backplate sky` must override, and a hold the source no longer has.
fn seeded_book() -> Value {
    json!({
        "look": { "preset": "gouache", "paper": "#f3ead8", "tooth": 0.4 },
        "changes": { "wind": { "duration": 3.2, "river": "chance" } },
        "backplates": [
            { "id": "sky", "role": "far", "imageUrl": "assets/layers/sky.png", "depth": STALE_SKY_DEPTH, "size": 1.0 }
        ],
        "layeredManifest": {
            "version": 1,
            "layers": [{ "id": "sky", "role": "far", "depth": 0.9, "renderMode": "plane", "url": "assets/layers/sky.png" }]
        },
        "paintings": { "embedded_paint": { "dots": [[0.1, 0.2, 0.3]] } },
        "entities": {},
        "scenes": [
            {
                "name": "Dawn",
                "holds": {
                    "hero": { "at": [0.9, 0.9], "size": 0.5, "editGroup": "hero" },
                    "lantern": { "at": [0.1, 0.1], "editGroup": "hero" },
                    "ghost": { "at": [0.5, 0.5], "editGroup": "hero" }
                }
            },
            {
                "name": "Dusk",
                "holds": { "lantern": { "editGroup": "ghost" } }
            }
        ]
    })
}

fn assert_linked_assets(book: &Value, what: &str) {
    // `.pc` is authoritative: stale `look` and `changes` from legacy `assets/book.json` must NOT
    // resurrect onto a lowered `.pc` Book that did not author them.
    assert!(book.get("look").is_none(), "{what}: stale book.json look must not resurrect: {book}");
    assert!(book.get("changes").is_none(), "{what}: stale book.json changes must not resurrect: {book}");
    assert_eq!(book["backplates"][0]["id"], json!("sky"), "{what}: backplates: {book}");
    assert_eq!(
        book["backplates"][0]["imageUrl"],
        json!("assets/layers/sky.png"),
        "{what}: canonical book keeps the workspace-relative asset URL"
    );
    assert_eq!(
        book["backplates"][0]["depth"],
        json!(SOURCE_SKY_DEPTH),
        "{what}: source-authored sky depth wins over stale book.json depth {STALE_SKY_DEPTH}: {book}"
    );
    assert_eq!(
        book["layeredManifest"]["layers"][0]["url"],
        json!("assets/layers/sky.png"),
        "{what}: layeredManifest"
    );
    assert!(book["paintings"]["embedded_paint"].is_object(), "{what}: book.json painting");
    assert!(book["paintings"]["study"].is_object(), "{what}: assets/paintings/study.json");
}

/// Dawn `hero` size; nested `lantern` inherits natively in `hero.children`.
struct DawnGroup {
    hero_size: f64,
}

const DAWN_AUTHORED: DawnGroup = DawnGroup { hero_size: 0.2 };
const DAWN_RESIZED: DawnGroup = DawnGroup { hero_size: 0.23 };

fn assert_hold_placements(book: &Value, dawn: &DawnGroup, what: &str) {
    let hold = |scene: usize, id: &str| &book["scenes"][scene]["holds"][id];
    assert_eq!(book["scenes"][0]["name"], json!("Dawn"), "{what}: {book}");
    assert_eq!(book["scenes"][1]["name"], json!("Dusk"), "{what}");
    assert_eq!(hold(0, "hero")["at"], json!([0.3, 0.5]), "{what}: stale seeded `at` must not return");
    assert_eq!(hold(0, "hero")["size"], json!(dawn.hero_size), "{what}: Dawn hero size");
    assert_eq!(hold(0, "hero")["children"]["lantern"]["at"], json!([2.0, 0.0]), "{what}: Dawn nested lantern at");
    assert_eq!(hold(0, "hero")["children"]["lantern"]["size"], json!(0.5), "{what}: Dawn nested lantern size");
    assert_eq!(hold(1, "hero")["at"], json!([0.4, 0.6]), "{what}: Dusk hero untouched");
    assert_eq!(hold(1, "hero")["size"], json!(0.2), "{what}: Dusk hero untouched");
    assert_eq!(hold(1, "lantern")["at"], json!([0.6, 0.4]), "{what}: Dusk sibling untouched");
    assert_eq!(hold(1, "lantern")["size"], json!(0.1), "{what}: Dusk sibling untouched");
    // Removed holds stay removed, and shadow editGroup metadata is never resurrected.
    assert!(hold(0, "ghost").is_null(), "{what}: removed hold resurrected: {book}");
    assert!(hold(0, "hero").get("editGroup").is_none(), "{what}: no shadow editGroup");
    assert!(hold(1, "lantern").get("editGroup").is_none(), "{what}: no dangling editGroup");
}

#[test]
fn studio_instance_resize_persists_to_source_with_linked_assets_undo_redo_and_dotproj_reopen() {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::disabled(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Brushwork Instance Resize".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let mut seed = WorkspaceTransaction::new("designer", "designer", "Seed peeled assets");
    seed.ops = vec![
        DocOp::PutBlob {
            path: "assets/layers/sky.png".to_string(),
            bytes: SKY_PNG.to_vec(),
            media_type: Some("image/png".to_string()),
            retention: None,
        },
        DocOp::PutText {
            path: "assets/paintings/study.json".to_string(),
            content: json!({ "dots": [[0.4, 0.5, 0.6]] }).to_string(),
            media_type: Some("application/json".to_string()),
            retention: None,
        },
        DocOp::PutText {
            path: "assets/book.json".to_string(),
            content: seeded_book().to_string(),
            media_type: Some("application/json".to_string()),
            retention: None,
        },
    ];
    store.apply_workspace_transaction(&sid, seed).expect("seed assets");

    store.write_pc_file(&sid, "theme.pc", THEME_V1, "designer").expect("write theme.pc");
    store
        .write_pc_file(&sid, "shared.pc", &library(600), "designer")
        .expect("write shared.pc");
    let written = store
        .write_pc_file(&sid, "brushwork.pc", STAGED_SCENES, "designer")
        .expect("write brushwork.pc");
    assert!(written.hot_reloaded, "BrushworkReactor should lower assets/book.json");

    let read_book = |store: &SessionStore, sid: &str, label: &str| -> Value {
        let bytes = store
            .get_asset(sid, "book.json")
            .expect(label)
            .expect("book.json exists");
        serde_json::from_slice(&bytes).expect("parse book.json")
    };

    let lowered = read_book(&store, &sid, "lowered");
    assert_linked_assets(&lowered, "first lowering");
    assert_hold_placements(&lowered, &DAWN_AUTHORED,"first lowering");

    // Live view: same hydration, plus the live-only blob URL rewrite.
    let live = store.compile_pc_engine(&sid, "brushwork.pc").expect("compile brushwork.pc");
    let live_url = live["payload"]["backplates"][0]["imageUrl"].as_str().unwrap_or_default();
    assert!(live_url.contains("/history/blobs/"), "live backplate URL: {live_url}");
    assert!(live["payload"]["paintings"]["study"].is_object());

    // Studio resize of the selected Dawn `hero` by 15%, addressed by display scene name.
    let resized = DAWN_RESIZED.hero_size;
    assert!((resized / DAWN_AUTHORED.hero_size - 1.15).abs() < 1e-9);
    store
        .dispatch_command(
            &sid,
            "brushwork.entity.transform",
            &json!({
                "path": "pc/brushwork.pc",
                "scene": "Dawn",
                "holdId": "hero",
                "at": [0.3, 0.5],
                "size": resized,
                "depth": 0.2
            }),
            "designer",
            None,
        )
        .expect("dispatch brushwork.entity.transform");

    let pc_after = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    assert_eq!(pc_after.matches("0.23").count(), 1, "only Dawn hero resized:\n{pc_after}");
    // Nested Dawn lantern keeps its relative offset/size inside hero { ... }; Dusk's lantern is untouched.
    assert!(
        pc_after.contains("lib.Bloom lantern(at: [2, 0], size: 0.5)"),
        "Dawn nested lantern stays relative inside hero:\n{pc_after}"
    );
    assert!(
        pc_after.contains("lib.Bloom lantern(at: [0.6, 0.4], size: 0.1)"),
        "Dusk lantern must be untouched:\n{pc_after}"
    );
    assert_eq!(
        store.read_pc_file(&sid, "shared.pc").unwrap().unwrap(),
        library(600),
        "imported shared component must be untouched"
    );

    let after = read_book(&store, &sid, "after resize");
    assert_hold_placements(&after, &DAWN_RESIZED,"after resize");
    assert_linked_assets(&after, "after resize");

    // Undo / redo restore source + Book together, keeping linked assets.
    let (cp, _) = store.undo(&sid).expect("undo resize");
    assert!(cp.is_some());
    assert_eq!(store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap(), STAGED_SCENES);
    let undone = read_book(&store, &sid, "after undo");
    assert_hold_placements(&undone, &DAWN_AUTHORED,"after undo");
    assert_linked_assets(&undone, "after undo");

    let (cp, _) = store.redo(&sid).expect("redo resize");
    assert!(cp.is_some());
    assert_eq!(store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap(), pc_after);
    let redone = read_book(&store, &sid, "after redo");
    assert_hold_placements(&redone, &DAWN_RESIZED,"after redo");
    assert_linked_assets(&redone, "after redo");

    // Save to a real `.dotproj` on disk and reopen it in a fresh store.
    let tmp = tempfile::tempdir().expect("tempdir");
    let proj_path = tmp.path().join("Instance Resize.dotproj");
    std::fs::write(&proj_path, store.export_dotproj(&sid, None).expect("export .dotproj"))
        .expect("save .dotproj");

    let store2 = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::disabled(), true);
    let (sid2, _, _) = store2
        .open_session(OpenSessionInput {
            source_path: Some(proj_path.clone()),
            ..Default::default()
        })
        .expect("reopen .dotproj");
    assert_eq!(
        store2.read_pc_file(&sid2, "brushwork.pc").unwrap().unwrap(),
        pc_after,
        "resize persisted in the saved source"
    );
    assert_eq!(store2.read_pc_file(&sid2, "shared.pc").unwrap().unwrap(), library(600));
    assert_eq!(
        store2.get_asset(&sid2, "layers/sky.png").unwrap().as_deref(),
        Some(SKY_PNG),
        "original image asset saved"
    );
    let reopened = read_book(&store2, &sid2, "reopened");
    assert_hold_placements(&reopened, &DAWN_RESIZED,"reopened");
    assert_linked_assets(&reopened, "reopened");

    // Re-lower in the reopened project (theme edit two imports away): source wins for
    // placements; linked assets and compatible ownership links are still filled.
    let relowered = store2
        .write_pc_file(&sid2, "theme.pc", THEME_V2, "designer")
        .expect("edit theme.pc after reopen");
    assert!(relowered.hot_reloaded, "theme edit should re-lower the reopened Book");
    let relowered = read_book(&store2, &sid2, "re-lowered after reopen");
    assert!(relowered.to_string().to_ascii_lowercase().contains("#9a3c5d"));
    assert_hold_placements(&relowered, &DAWN_RESIZED,"re-lowered after reopen");
    assert_linked_assets(&relowered, "re-lowered after reopen");
}
