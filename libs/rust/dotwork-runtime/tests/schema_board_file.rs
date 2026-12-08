//! BoardFileTests.swift, ported: boards read, write byte for byte as the app writes them, and settle.

mod common;

use dotwork_runtime::schema::{format_board_json, Board, CanvasSpec, SchemaError, Viewport, BOARD_FORMAT};
use serde_json::{json, Map, Value};

/// A board written by hand in the style of the ones in examples/, with a few keys this build doesn't know.
const HAND_WRITTEN_BOARD: &str = r##"{
  "format": "dotwork.board",
  "version": 1,
  "canvases": [
    { "id": "c1", "look": "../flux", "output": "web", "size": [1080, 1350], "position": [0, 0] },
    {
      "id": "c2",
      "name": "Night dots",
      "look": "../riso-dots",
      "output": "metal",
      "size": [1080, 1080],
      "position": [1180, 135.5],
      "dials": { "bloom": 0.25, "ink": "#ff48b0", "seed": "riso" },
      "locked": ["ink"],
      "pinned": true
    },
    { "id": "c3", "url": "http://localhost:5173/", "size": [1200, 630], "position": [-1300, 0] }
  ],
  "viewport": { "center": [1130, 675], "zoom": 0.4 },
  "notes": { "by": "The designer", "tags": ["warm", "print"] }
}
"##;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        other => panic!("not an object: {other}"),
    }
}

#[test]
fn looks_and_boards_may_leave_out_format_and_version() {
    let board = Board::from_json(r#"{"canvases": []}"#).unwrap();
    assert_eq!(board.format, BOARD_FORMAT);
    assert_eq!(board.version, 1);
}

#[test]
fn hand_written_boards_survive_read_and_write() {
    let board = Board::from_json(HAND_WRITTEN_BOARD).unwrap();
    let ids: Vec<&str> = board.canvases.iter().map(|canvas| canvas.id.as_str()).collect();
    assert_eq!(ids, ["c1", "c2", "c3"]);
    assert_eq!(board.canvases[1].name.as_deref(), Some("Night dots"));
    assert_eq!(board.canvases[0].name, None);
    assert_eq!(board.canvases[1].unknown, object(json!({ "pinned": true })));
    assert_eq!(board.unknown, object(json!({ "notes": { "by": "The designer", "tags": ["warm", "print"] } })));
    let written = format_board_json(&board);
    assert_eq!(written, HAND_WRITTEN_BOARD);
    assert_eq!(Board::from_json(&written).unwrap(), board);
    assert_eq!(board.to_json(), written);
}

#[test]
fn the_example_boards_write_back_unchanged() {
    let files = common::example_boards();
    assert!(!files.is_empty());
    for path in &files {
        let board = common::load_board(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let once = format_board_json(&board);
        // A board the app wrote before numbers were rounded holds 16-digit values, so the first write may
        // differ from the file. Writing must settle after that.
        let twice = format_board_json(&Board::from_json(&once).unwrap());
        assert_eq!(twice, once, "{}", path.display());
    }
}

#[test]
fn the_example_look_boards_are_already_in_the_apps_layout() {
    for name in ["pop", "poster", "screen", "tide"] {
        let path = common::examples().join(name).join(format!("{name}.dotwork-board"));
        let text = common::read(&path);
        assert_eq!(format_board_json(&Board::from_json(&text).unwrap()), text, "{}", path.display());
    }
}

#[test]
fn the_examples_board_keeps_its_pages_dials_and_locks() {
    let board = common::load_board(&common::examples().join("examples.dotwork-board")).unwrap();
    let pages: Vec<(&str, &str)> =
        board.pages.as_ref().unwrap().iter().map(|page| (page.id.as_str(), page.name.as_str())).collect();
    assert_eq!(pages, [("p1", "Looks"), ("p2", "One look, six rolls")]);
    assert_eq!(board.page.as_deref(), Some("p1"));
    assert_eq!(board.canvases.len(), 11);
    let roll6 = board.canvases.iter().find(|canvas| canvas.id == "roll6").unwrap();
    assert_eq!(roll6.locked, Some(vec!["ink1".to_string(), "ink2".to_string()]));
    let dials = roll6.dials.as_ref().unwrap();
    // Whole numbers stay integers, exactly as written.
    assert_eq!(dials.get("cell"), Some(&json!(24)));
    assert!(dials["cell"].is_u64());
    assert_eq!((roll6.width(), roll6.height(), roll6.x(), roll6.y()), (1080.0, 1080.0, 3200.0, 1180.0));
    let written = format_board_json(&board);
    assert!(
        written.contains(r##""dials": { "cell": 24, "ink1": "#1b1a1f", "ink2": "#e8452c", "screen": "round", "seed": "z8" }"##),
        "{written}"
    );
    assert!(written.contains(r#""locked": ["ink1", "ink2"]"#), "{written}");
    assert!(written.contains(r#""tooth": 0.8"#) && written.contains(r#""gain": 0.35"#), "{written}");
}

#[test]
fn boards_write_keys_in_a_fixed_order_without_float_noise() {
    let mut canvas = CanvasSpec::new("c1", vec![1080.0, 1350.0], vec![0.1 + 0.2, 1.0 / 3.0]);
    canvas.look = Some(".".to_string());
    canvas.dials = Some(object(json!({ "zeta": 1, "alpha": 0.1 + 0.2, "mid": "#00ff00" })));
    let board = Board::new(vec![canvas], Some(Viewport::new(vec![540.0, 675.0], 0.5)));
    let text = format_board_json(&board);
    assert_eq!(
        text,
        r##"{
  "format": "dotwork.board",
  "version": 1,
  "canvases": [
    {
      "id": "c1",
      "look": ".",
      "size": [1080, 1350],
      "position": [0.3, 0.333333333333],
      "dials": { "alpha": 0.3, "mid": "#00ff00", "zeta": 1 }
    }
  ],
  "viewport": { "center": [540, 675], "zoom": 0.5 }
}
"##
    );
    // StableJSON.number and StableJSON.string, through a board.
    let mut odd = CanvasSpec::new("c1", vec![1e-5, -0.0], vec![1080.0, 0.0]);
    odd.url = Some("a/b \"c\"".to_string());
    let text = format_board_json(&Board::new(vec![odd], None));
    assert!(text.contains(r#""size": [1e-05, 0]"#), "{text}");
    assert!(text.contains(r#""position": [1080, 0]"#), "{text}");
    assert!(text.contains(r#""url": "a/b \"c\"""#), "{text}");
    assert_eq!(dotwork_runtime::schema::format_number(1080.0), "1080");
}

#[test]
fn newer_boards_are_refused_with_a_plain_error() {
    let newer = r#"{"format": "dotwork.board", "version": 2, "canvases": [], "layout": "grid"}"#;
    let error = Board::from_json(newer).unwrap_err();
    assert_eq!(error, SchemaError::NewerBoard { version: "2".to_string() });
    assert_eq!(error.to_string(), "This board was saved by a newer Dotwork (board version 2). This build reads version 1.");
    // The version is checked before the rest of the board is read.
    let broken = Board::from_json(r#"{"version": 3, "canvases": "not a list"}"#).unwrap_err();
    assert_eq!(broken.to_string(), "This board was saved by a newer Dotwork (board version 3). This build reads version 1.");
    assert_eq!(Board::from_json(r#"{"version": 1, "canvases": []}"#).unwrap().version, 1);
}

#[test]
fn canvas_names_are_optional() {
    let mut named = CanvasSpec::new("c1", vec![1.0, 1.0], vec![0.0, 0.0]);
    named.name = Some("Flux at night".to_string());
    named.look = Some(".".to_string());
    let text = serde_json::to_string(&named).unwrap();
    assert_eq!(serde_json::from_str::<CanvasSpec>(&text).unwrap(), named);
    let bare: CanvasSpec = serde_json::from_str(r#"{"id": "c1", "size": [1, 1], "position": [0, 0]}"#).unwrap();
    assert_eq!(bare.name, None);
    assert!(!serde_json::to_string(&bare).unwrap().contains("name"));
}

#[test]
fn pages_are_optional_and_written_before_canvases() {
    let plain =
        Board::from_json(r#"{ "canvases": [{ "id": "c1", "url": "http://x/", "size": [1, 1], "position": [0, 0] }] }"#)
            .unwrap();
    assert_eq!(plain.pages, None);
    assert_eq!(plain.canvases[0].page, None);
    assert!(!format_board_json(&plain).contains("page"));

    let text = r#"{
      "pages": [{ "id": "p1", "name": "Posters", "viewport": { "center": [1, 2], "zoom": 0.5 }, "tint": "red" }, { "id": "p2" }],
      "page": "p2",
      "canvases": [{ "id": "c1", "page": "p2", "url": "http://x/", "size": [1, 1], "position": [0, 0] }]
    }"#;
    let board = Board::from_json(text).unwrap();
    let names: Vec<&str> = board.pages.as_ref().unwrap().iter().map(|page| page.name.as_str()).collect();
    assert_eq!(names, ["Posters", "p2"]);
    assert_eq!(board.page.as_deref(), Some("p2"));
    assert_eq!(board.canvases[0].page.as_deref(), Some("p2"));
    let written = format_board_json(&board);
    // Unknown keys on a page are kept.
    assert!(written.contains(r#""tint": "red""#), "{written}");
    let order: Vec<usize> =
        ["\"pages\"", "\"page\": \"p2\"", "\"canvases\""].iter().filter_map(|key| written.find(key)).collect();
    assert_eq!(order.len(), 3, "{written}");
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{written}");
    assert_eq!(Board::from_json(&written).unwrap(), board);
}

#[test]
fn null_reads_as_missing() {
    let board = Board::from_json(
        r#"{"format": null, "version": null, "canvases": [{ "id": "c1", "name": null, "size": [1, 1], "position": [0, 0] }], "viewport": null, "page": null}"#,
    )
    .unwrap();
    assert_eq!(board.format, BOARD_FORMAT);
    assert_eq!(board.version, 1);
    assert_eq!(board.viewport, None);
    assert_eq!(board.page, None);
    assert_eq!(board.canvases[0].name, None);
    assert!(board.unknown.is_empty());
}
