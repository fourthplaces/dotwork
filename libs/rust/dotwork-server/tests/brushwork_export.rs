//! A Brushwork project opened from a `.dotproj`, edited through its `.pc`, and exported through the
//! real `SessionStore` path: the physical `.dotwork` must reopen with the canonical
//! `PackedBundle::from_bytes` reader and carry the edited instance, its untouched sibling, the
//! workspace paintings, the baked backplate image and the GPU payload.
//!
//! Set `DOTWORK_TEST_BRUSHWORK_EXPORT=<path>` to keep the exported file (for example to load it in
//! the Node/web player).

use std::path::PathBuf;

use dotwork_compiler::export::{PackedBundle, ReadLimits};
use dotwork_runtime::schema::RuntimeClass;
use dotwork_server::{
    AutoVisionProvider, DotprojArchive, LlmDesignerProvider, OpenSessionInput, PcEntrypoint, SessionStore,
};
use serde_json::{json, Value};

fn brushwork_pc(left_size: f64) -> String {
    format!(
        r#"target dotwork/brushwork

public component Gull {{
    render Entity {{
        style {{
            kind: "sphere"
            count: 300
        }}
    }}
}}

public component Voyage {{
    render Book(title: "Voyage Export") {{
        Backplate sky(id: "sky", label: "Sky", role: "background", imageUrl: "backplates/sky.png", depth: 0.9, size: 1.12)
        Scene dawn {{
            Gull gullLeft(id: "left", at: [0.25, 0.5], size: {left_size})
            Gull gullRight(id: "right", at: [0.75, 0.5], size: 0.14)
        }}
        Scene dusk {{
            Gull duskLeft(id: "left", at: [0.5, 0.4], size: 0.2)
        }}
    }}
}}
"#
    )
}

fn sky_png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(8, 4, image::Rgba([40, 60, 120, 255]))
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("encode sky png");
    out.into_inner()
}

/// A project whose `assets/book.json` is stale (left gull at 0.05) next to a `.pc` that says 0.14.
fn project_bytes(sky: &[u8]) -> Vec<u8> {
    project_with(&brushwork_pc(0.14), Some(sky))
}

/// [`project_bytes`] with any `.pc` source and an optional `assets/backplates/sky.png`.
fn project_with(pc: &str, sky: Option<&[u8]>) -> Vec<u8> {
    let stale_book = json!({
        "name": "Voyage Export",
        "title": "Voyage Export",
        "entities": { "left": { "kind": "sphere", "count": 300 }, "right": { "kind": "sphere", "count": 300 } },
        "scenes": [{
            "name": "dawn",
            "holds": {
                "left": { "at": [0.25, 0.5], "size": 0.05 },
                "right": { "at": [0.75, 0.5], "size": 0.14 }
            }
        }],
        "paintings": { "gull.main": { "dots": [[0.1, 0.2, 0.01], [0.3, 0.4, 0.02]] } }
    });
    let mut archive = DotprojArchive::new("voyage-export", "Voyage Export");
    archive.manifest.engine = Some("particle".to_string());
    archive.manifest.pc_entries = vec![PcEntrypoint {
        id: "brushwork".to_string(),
        path: "brushwork.pc".to_string(),
        target: "dotwork/brushwork".to_string(),
        label: "Voyage".to_string(),
        active: true,
    }];
    archive.pc_files.insert("brushwork.pc".to_string(), pc.to_string());
    archive
        .assets
        .insert("book.json".to_string(), serde_json::to_vec(&stale_book).expect("book json"));
    if let Some(sky) = sky {
        archive.assets.insert("backplates/sky.png".to_string(), sky.to_vec());
    }
    archive.to_bytes().expect("pack .dotproj")
}

fn open(project: Vec<u8>) -> (std::sync::Arc<SessionStore>, String) {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::disabled(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            dotproj_bytes: Some(project),
            ..Default::default()
        })
        .expect("open .dotproj");
    (store, sid)
}

fn reopen(bytes: &[u8]) -> PackedBundle {
    PackedBundle::from_bytes(bytes, None, ReadLimits::default()).expect("canonical reader accepts the export")
}

fn hold_size(book: &Value, scene: usize, id: &str) -> Value {
    book["scenes"][scene]["holds"][id]["size"].clone()
}

#[test]
fn edited_brushwork_session_exports_canonical_playable_dotwork_with_original_assets() {
    let sky = sky_png();
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::disabled(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            dotproj_bytes: Some(project_bytes(&sky)),
            ..Default::default()
        })
        .expect("open .dotproj");

    // The live `.pc` wins over the stale `assets/book.json`.
    let opened = store.export_dotwork(&sid, None, None).expect("export opened project");
    assert_eq!(opened.filename, "voyage-export.dotwork");
    let opened_book = reopen(&opened.bytes).bundle.skin.book.expect("skin.book");
    assert_eq!(hold_size(&opened_book, 0, "left"), json!(0.14), "book: {opened_book}");

    // Persisted resize of one instance.
    store
        .write_pc_file(&sid, "brushwork.pc", &brushwork_pc(0.3), "designer")
        .expect("persist resize");
    let exported = store.export_dotwork(&sid, None, None).expect("export edited project");

    let path = std::env::var_os("DOTWORK_TEST_BRUSHWORK_EXPORT").map(PathBuf::from);
    let dir = tempfile::tempdir().expect("temp dir");
    let path = path.unwrap_or_else(|| dir.path().join(&exported.filename));
    std::fs::write(&path, &exported.bytes).expect("write exported .dotwork");
    let packed = reopen(&std::fs::read(&path).expect("read exported .dotwork"));

    assert_eq!(packed.bundle.runtime_class, RuntimeClass::Brushwork);
    assert_eq!(packed.bundle.skin_hash, exported.skin_hash);
    assert!(
        packed.bundle.unknown.get("portableGpu").is_some_and(|gpu| !gpu.is_null()),
        "GPU payload travels"
    );
    let caps = packed.bundle.required_capabilities().expect("capabilities");
    // `sky` is an image-only Backplate without a painted hold, so export honestly declares
    // `brushwork-js` (native players refuse to silently drop the missing plane; painted planes
    // declare `brushwork-gpu`, verified in `dotwork-compiler/tests/export_export.rs`).
    assert!(
        caps.capabilities.iter().any(|c| c.as_str() == "brushwork-js"),
        "image-only backplate must declare brushwork-js, got: {:?}",
        caps.capabilities
    );

    let book = packed.bundle.skin.book.as_ref().expect("skin.book");
    assert_eq!(book["title"], "Voyage Export");
    assert_eq!(hold_size(book, 0, "left"), json!(0.3), "edited instance: {book}");
    assert_eq!(hold_size(book, 0, "right"), json!(0.14), "sibling untouched");
    assert_eq!(book["scenes"][0]["holds"]["right"]["at"], json!([0.75, 0.5]));
    assert_eq!(hold_size(book, 1, "left"), json!(0.2), "other scene untouched");
    assert_eq!(
        book["paintings"]["gull.main"]["dots"][1],
        json!([0.3, 0.4, 0.02]),
        "workspace paintings travel"
    );

    let plate = &book["backplates"][0];
    let key = plate["asset"].as_str().expect("backplate names a bundled asset");
    assert_eq!(plate["imageUrl"], key);
    assert_eq!(packed.bundle.baked.assets[key].mime_type, "image/png");
    assert_eq!(packed.assets.get(key), Some(&sky), "original backplate bytes");

    // The session's own workspace keeps its workspace-relative ref.
    let ws_book: Value = serde_json::from_slice(
        &store.get_asset(&sid, "book.json").expect("read book.json").expect("book.json exists"),
    )
    .expect("parse book.json");
    if let Some(ws_plate) = ws_book["backplates"].get(0) {
        assert_eq!(ws_plate["imageUrl"], "backplates/sky.png", "export must not rewrite the workspace");
    }

    // Undo / redo of the resize are what export sees.
    store.undo(&sid).expect("undo resize");
    let undone = reopen(&store.export_dotwork(&sid, None, None).expect("export after undo").bytes);
    assert_eq!(hold_size(undone.bundle.skin.book.as_ref().unwrap(), 0, "left"), json!(0.14));
    store.redo(&sid).expect("redo resize");
    let redone = reopen(&store.export_dotwork(&sid, None, None).expect("export after redo").bytes);
    assert_eq!(hold_size(redone.bundle.skin.book.as_ref().unwrap(), 0, "left"), json!(0.3));
}

#[test]
fn active_book_pc_that_does_not_lower_fails_instead_of_exporting_stale_book() {
    let sky = sky_png();
    let no_scenes = r#"target dotwork/brushwork

public component Voyage {
    render Book(title: "Voyage Export") {
        Backplate sky(id: "sky", label: "Sky", role: "background", imageUrl: "backplates/sky.png", depth: 0.9, size: 1.12)
    }
}
"#;
    let (store, sid) = open(project_with(no_scenes, Some(&sky)));
    let err = store.export_dotwork(&sid, None, None).err().expect("stale book.json must not ship");
    assert!(err.contains("pc/brushwork.pc"), "error names the source: {err}");
}

#[test]
fn component_library_pc_still_exports_workspace_book() {
    let library = r#"target dotwork/brushwork

public component Gull {
    render Entity {
        style {
            kind: "sphere"
            count: 300
        }
    }
}
"#;
    let (store, sid) = open(project_with(library, None));
    let exported = reopen(&store.export_dotwork(&sid, None, None).expect("library-only fallback").bytes);
    assert_eq!(hold_size(exported.bundle.skin.book.as_ref().unwrap(), 0, "left"), json!(0.05));
}

/// A Brushwork `.pc` with `plates` (indented `Backplate` lines) above two scenes holding `left`.
fn planes_pc(plates: &str) -> String {
    format!(
        r#"target dotwork/brushwork

public component Gull {{
    render Entity {{
        style {{
            kind: "sphere"
            count: 300
        }}
    }}
}}

public component Voyage {{
    render Book(title: "Voyage Export") {{
{plates}        Scene living {{
            Gull gullLeft(id: "left", at: [0.25, 0.5], size: 0.14)
        }}
        Scene calm {{
            Gull calmLeft(id: "left", at: [0.25, 0.5], size: 0.14)
        }}
    }}
}}
"#
    )
}

const SKY_PLATE: &str =
    "        Backplate sky(id: \"sky\", role: \"background\", imageUrl: \"backplates/sky.png\", depth: 0.9, size: 1.12)\n";
const HILLS_PLATE: &str =
    "        Backplate hills(id: \"hills\", role: \"far\", imageUrl: \"backplates/hills.png\", depth: 0.6, size: 1.12)\n";

/// A `.dotproj` with an optional active `brushwork.pc`, `assets/book.json` and workspace images.
fn project_from(pc: Option<&str>, book: &Value, images: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut archive = DotprojArchive::new("voyage-export", "Voyage Export");
    archive.manifest.engine = Some("particle".to_string());
    if let Some(pc) = pc {
        archive.manifest.pc_entries = vec![PcEntrypoint {
            id: "brushwork".to_string(),
            path: "brushwork.pc".to_string(),
            target: "dotwork/brushwork".to_string(),
            label: "Voyage".to_string(),
            active: true,
        }];
        archive.pc_files.insert("brushwork.pc".to_string(), pc.to_string());
    }
    archive
        .assets
        .insert("book.json".to_string(), serde_json::to_vec(book).expect("book json"));
    for (rel, bytes) in images {
        archive.assets.insert((*rel).to_string(), bytes.clone());
    }
    archive.to_bytes().expect("pack .dotproj")
}

fn exported_book(store: &SessionStore, sid: &str, what: &str) -> Value {
    let bytes = store.export_dotwork(sid, None, None).unwrap_or_else(|e| panic!("{what}: {e}")).bytes;
    reopen(&bytes).bundle.skin.book.unwrap_or_else(|| panic!("{what}: skin.book"))
}

fn workspace_book(store: &SessionStore, sid: &str) -> Value {
    serde_json::from_slice(&store.get_asset(sid, "book.json").expect("read").expect("book.json exists"))
        .expect("parse book.json")
}

fn plate_ids(book: &Value) -> Vec<String> {
    book["backplates"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["id"].as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn layer_ids(book: &Value) -> Vec<String> {
    book["layeredManifest"]["layers"]
        .as_array()
        .map(|a| a.iter().filter_map(|l| l["id"].as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// What a session left in `assets/book.json` before the `.pc` lost planes: the old planes (one
/// never in this `.pc`), a layered manifest listing them plus a live actor and a gone one.
fn stale_planes_book() -> Value {
    json!({
        "entities": {},
        "scenes": [],
        "backplates": [
            { "id": "sky", "role": "background", "imageUrl": "backplates/sky.png", "depth": 0.9, "size": 1.12 },
            { "id": "hills", "role": "far", "imageUrl": "backplates/hills.png", "depth": 0.6, "size": 1.12 },
            { "id": "ghost", "role": "mid", "imageUrl": "backplates/ghost.png", "depth": 0.5, "size": 1.12 }
        ],
        "layeredManifest": {
            "version": 1,
            "source": "hero-peel",
            "layers": [
                { "id": "sky", "renderMode": "plane", "url": "assets/backplates/sky.png" },
                { "id": "hills", "renderMode": "plane", "url": "assets/backplates/hills.png" },
                { "id": "ghost", "renderMode": "plane", "url": "assets/backplates/ghost.png" },
                { "id": "left", "renderMode": "particles", "rig": "bird" },
                { "id": "gone_actor", "renderMode": "particles" }
            ]
        },
        "paintings": { "gull.main": { "dots": [[0.1, 0.2, 0.01]] } }
    })
}

#[test]
fn deleted_planes_stay_deleted_through_relower_export_and_reopen() {
    let images = [("backplates/sky.png", sky_png()), ("backplates/hills.png", sky_png())];
    let (store, sid) = open(project_from(
        Some(&planes_pc(&format!("{SKY_PLATE}{HILLS_PLATE}"))),
        &stale_planes_book(),
        &images,
    ));

    // The `.pc` decides the planes; the manifest keeps only surviving layers and its metadata.
    let opened = exported_book(&store, &sid, "opened");
    assert_eq!(plate_ids(&opened), ["sky", "hills"], "stale `ghost` must not ship: {opened}");
    assert_eq!(layer_ids(&opened), ["sky", "hills", "left"]);
    assert_eq!(opened["layeredManifest"]["source"], "hero-peel");
    assert_eq!(opened["paintings"]["gull.main"]["dots"].as_array().map(Vec::len), Some(1));

    // Partial deletion.
    store.write_pc_file(&sid, "brushwork.pc", &planes_pc(SKY_PLATE), "designer").expect("delete hills");
    let partial = exported_book(&store, &sid, "after deleting hills");
    assert_eq!(plate_ids(&partial), ["sky"]);
    assert_eq!(layer_ids(&partial), ["sky", "left"]);
    assert_eq!(plate_ids(&workspace_book(&store, &sid)), ["sky"], "re-lowered book.json");

    // Deleting the last plane: none come back from book.json, in the export, the workspace or live.
    store.write_pc_file(&sid, "brushwork.pc", &planes_pc(""), "designer").expect("delete sky");
    let none = exported_book(&store, &sid, "after deleting the last plane");
    assert!(plate_ids(&none).is_empty(), "last deleted plane resurrected: {none}");
    assert_eq!(layer_ids(&none), ["left"], "only the live actor's layer survives");
    assert_eq!(hold_size(&none, 0, "left"), json!(0.14), "holds untouched");
    assert!(plate_ids(&workspace_book(&store, &sid)).is_empty(), "re-lowered book.json");
    let live = store.compile_pc_engine(&sid, "brushwork.pc").expect("compile brushwork.pc");
    assert!(plate_ids(&live["payload"]).is_empty(), "live payload: {}", live["payload"]);

    // Save, reopen, export and re-lower again: still no planes.
    let saved = store.export_dotproj(&sid, None).expect("export .dotproj");
    let (store2, sid2) = open(saved);
    assert!(plate_ids(&exported_book(&store2, &sid2, "reopened")).is_empty());
    store2.write_pc_file(&sid2, "brushwork.pc", &planes_pc(""), "designer").expect("re-lower after reopen");
    assert!(plate_ids(&workspace_book(&store2, &sid2)).is_empty());
    assert!(plate_ids(&exported_book(&store2, &sid2, "re-lowered after reopen")).is_empty());
}

#[test]
fn legacy_book_without_pc_keeps_its_image_only_backplates() {
    let sky = sky_png();
    let mut legacy = stale_planes_book();
    legacy["entities"] = json!({ "left": { "kind": "sphere", "count": 300 } });
    legacy["scenes"] = json!([{ "name": "dawn", "holds": { "left": { "at": [0.25, 0.5], "size": 0.05 } } }]);
    let (store, sid) = open(project_from(None, &legacy, &[("backplates/sky.png", sky.clone())]));
    let packed = reopen(&store.export_dotwork(&sid, None, None).expect("legacy export").bytes);
    let book = packed.bundle.skin.book.as_ref().expect("skin.book");
    assert_eq!(plate_ids(book), ["sky", "hills", "ghost"], "a raw Book is its own structure");
    assert_eq!(layer_ids(book), ["sky", "hills", "ghost", "left", "gone_actor"]);
    let key = book["backplates"][0]["asset"].as_str().expect("baked sky");
    assert_eq!(packed.assets.get(key), Some(&sky));
    // Image-only planes (no `painting:` binding) stay web-only: no painted entity is derived.
    let entities: Vec<&String> = book["entities"].as_object().unwrap().keys().collect();
    assert_eq!(entities, ["left"]);
}

fn layer_painting(cx: f64, brush: f64) -> Value {
    let xs: Vec<f64> = (0..24).map(|i| cx - 12.0 + f64::from(i)).collect();
    let ys: Vec<f64> = (0..24).map(|i| 40.0 + f64::from(i % 6) * 4.0).collect();
    json!({ "width": 100, "height": 100, "palette": ["#e8c47a"], "x": xs, "y": ys, "brush": brush })
}

/// Instances each entity id emitted in one frame of scene `to` (fully arrived).
fn emitted(rt: &mut dotwork_brushwork::brushwork::BrushworkEngine, to: usize, calm: bool) -> std::collections::BTreeMap<String, u32> {
    let from = (to + 1) % rt.scene_names().len();
    let _ = rt.step_between(2.0, 1.0 / 60.0, 800.0, 600.0, from, to, 1.0, calm);
    rt.entity_ranges()
        .iter()
        .map(|r| (rt.entity_id(r.entity_index as usize).unwrap().to_string(), r.count))
        .collect()
}

#[test]
fn bound_backplates_export_nested_painted_planes_and_skip_missing_bindings() {
    let plates = "        Backplate sky(id: \"sky\", role: \"background\", imageUrl: \"backplates/sky.png\", painting: \"missing_paint\", depth: 0.9, size: 1.12)\n        Backplate hills(id: \"hills\", label: \"Hills\", role: \"mid\", imageUrl: \"backplates/hills.png\", painting: \"hills_paint\", depth: 0.6, size: 1.2) {\n            Backplate lamp(id: \"lamp\", role: \"light\", imageUrl: \"backplates/lamp.png\", painting: \"lamp_paint\", depth: 0.55, size: 0.5)\n        }\n";
    // The workspace's book.json also holds a stale `lamp` entity + top-level hold from an older
    // generator: neither may reach the export (only the `.pc` decides structure).
    let book = json!({
        "entities": { "lamp": { "forms": { "main": { "painting": "lamp_paint" } } } },
        "scenes": [{ "name": "living", "holds": { "lamp": { "as": "main", "size": 9.0 } } }],
        "paintings": { "hills_paint": layer_painting(50.0, 0.8), "lamp_paint": layer_painting(55.0, 0.42) }
    });
    let img = sky_png();
    let images = [
        ("backplates/sky.png", img.clone()),
        ("backplates/hills.png", img.clone()),
        ("backplates/lamp.png", img),
    ];
    let (store, sid) = open(project_from(Some(&planes_pc(plates)), &book, &images));

    let check = |b: &Value, hills_size: f64, what: &str| {
        assert_eq!(plate_ids(b), ["sky", "hills", "lamp"], "{what}: web planes unchanged");
        assert!(b["entities"].get("sky").is_none(), "{what}: missing painting -> web-only plane");
        assert_eq!(b["entities"]["hills"]["forms"]["main"]["painting"], "hills_paint", "{what}: {b}");
        assert_eq!(b["entities"]["hills"]["label"], "Hills");
        assert_eq!(b["entities"]["hills"]["brush"], json!(0.8), "{what}: painting brush hint");
        assert_eq!(b["entities"]["lamp"]["forms"]["main"]["painting"], "lamp_paint");
        for scene in 0..2 {
            let holds = &b["scenes"][scene]["holds"];
            assert!(holds.get("lamp").is_none(), "{what}: lamp nested, not top-level: {holds}");
            assert!((holds["hills"]["size"].as_f64().unwrap() - hills_size).abs() < 1e-9, "{what}: {holds}");
            assert_eq!(holds["hills"]["depth"], json!(0.6));
            assert_eq!(holds["hills"]["children"]["lamp"]["size"], json!(0.5), "{what}: relative child size");
            assert_eq!(holds["hills"]["children"]["lamp"]["depth"], json!(0.55));
            assert_eq!(holds["left"]["size"], json!(0.14), "{what}: authored hold untouched");
        }
    };
    let rust_widths = |b: &Value, packed: &PackedBundle| {
        let mut rt = dotwork_brushwork::brushwork::BrushworkEngine::from_book_with_assets(
            b,
            |k| packed.assets.get(k).map(Vec::as_slice),
            65_536,
        )
        .expect("export loads into the Rust Brushwork runtime");
        for (scene, calm) in [(1, true), (0, false)] {
            let counts = emitted(&mut rt, scene, calm);
            for id in ["hills", "lamp"] {
                assert!(counts.get(id).copied().unwrap_or(0) > 0, "scene {scene}: `{id}` emits: {counts:?}");
            }
        }
        let width = |id: &str| {
            let idx = rt.entity_index_of(id).unwrap();
            let bounds = rt.entity_bounds().iter().find(|e| e.entity_index as usize == idx).unwrap();
            bounds.max_x - bounds.min_x
        };
        width("lamp")
    };

    let packed = reopen(&store.export_dotwork(&sid, None, None).expect("export").bytes);
    let b = packed.bundle.skin.book.clone().expect("skin.book");
    check(&b, 1.2, "opened");
    let lamp_width = rust_widths(&b, &packed);

    // Studio's live payload draws each plane once, from its Backplate: no derived plane entity.
    let live = store.compile_pc_engine(&sid, "brushwork.pc").expect("compile")["payload"].clone();
    assert_eq!(plate_ids(&live), ["sky", "hills", "lamp"]);
    for id in ["hills", "lamp"] {
        assert!(live["entities"].get(id).is_none(), "live payload must not also hold plane `{id}`: {live}");
    }

    // Resizing the parent plane in `.pc` carries the nested light in the next export.
    store
        .dispatch_command(
            &sid,
            "brushwork.entity.transform",
            &json!({ "path": "pc/brushwork.pc", "backplateId": "hills", "size": 1.44 }),
            "designer",
            None,
        )
        .expect("resize hills");
    let packed = reopen(&store.export_dotwork(&sid, None, None).expect("export after resize").bytes);
    let resized = packed.bundle.skin.book.clone().expect("skin.book");
    check(&resized, 1.44, "after resize");
    assert!(workspace_book(&store, &sid)["entities"].get("lamp").is_none(), "re-lowered book.json has no plane entity");
    let ratio = rust_widths(&resized, &packed) / lamp_width.max(1e-3);
    assert!((1.1..1.3).contains(&ratio), "nested lamp follows the 1.2x parent resize: {ratio}");
}

#[test]
fn missing_or_invalid_backplate_image_fails_fresh_pc_export() {
    let (store, sid) = open(project_with(&brushwork_pc(0.14), None));
    let err = store.export_dotwork(&sid, None, None).err().expect("missing image must not ship");
    assert!(err.contains("backplates/sky.png"), "error names the image: {err}");

    let (store, sid) = open(project_with(&brushwork_pc(0.14), Some(&b"not an image"[..])));
    let err = store.export_dotwork(&sid, None, None).err().expect("invalid image must not ship");
    assert!(err.contains("assets/backplates/sky.png"), "error names the image: {err}");
}
