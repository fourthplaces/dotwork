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
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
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
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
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
    assert!(caps.capabilities.iter().any(|c| c.as_str() == "brushwork-gpu"));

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

#[test]
fn missing_or_invalid_backplate_image_fails_fresh_pc_export() {
    let (store, sid) = open(project_with(&brushwork_pc(0.14), None));
    let err = store.export_dotwork(&sid, None, None).err().expect("missing image must not ship");
    assert!(err.contains("backplates/sky.png"), "error names the image: {err}");

    let (store, sid) = open(project_with(&brushwork_pc(0.14), Some(&b"not an image"[..])));
    let err = store.export_dotwork(&sid, None, None).err().expect("invalid image must not ship");
    assert!(err.contains("assets/backplates/sky.png"), "error names the image: {err}");
}
