//! Numbers survive exactly: an integer no `f64` can hold (2^53 + 1 = 9007199254740993), nested in keys
//! this build doesn't know, reads and writes back digit for digit in every format; decimals read back
//! bit for bit (serde_json's `float_roundtrip`).

use dotwork_runtime::schema::{
    format_board_json, upgrade_legacy_module, Board, DotworkBundle, GraphSpec, Look, ModuleManifest,
};
use serde_json::Value;

const BIG: u64 = 9_007_199_254_740_993;
const BIG_TEXT: &str = "9007199254740993";

/// The number at `pointer`, which must be the exact integer.
#[track_caller]
fn assert_big(value: &Value, pointer: &str) {
    let found = value.pointer(pointer).unwrap_or_else(|| panic!("nothing at {pointer} in {value}"));
    assert!(found.is_u64(), "{pointer} is {found}, not an integer");
    assert_eq!(found.as_u64(), Some(BIG), "{pointer}");
}

#[test]
fn the_number_is_one_no_double_holds() {
    assert_ne!(BIG as f64 as u64, BIG);
    let parsed: Value = serde_json::from_str(BIG_TEXT).unwrap();
    assert_eq!(parsed.as_u64(), Some(BIG));
    assert_eq!(serde_json::to_string(&parsed).unwrap(), BIG_TEXT);
}

#[test]
fn boards_keep_it_through_the_apps_writer() {
    let text = r#"{
      "canvases": [{
        "id": "c1", "size": [1, 1], "position": [0, 0],
        "dials": { "count": 9007199254740993, "minus": -9007199254740993 },
        "meta": { "deep": [{ "id": 9007199254740993 }] }
      }],
      "notes": { "ids": [9007199254740993, 18446744073709551615] }
    }"#;
    let board = Board::from_json(text).unwrap();
    let written = format_board_json(&board);
    assert!(written.contains(r#""count": 9007199254740993"#), "{written}");
    assert!(written.contains(r#""minus": -9007199254740993"#), "{written}");
    assert!(written.contains(r#"{ "id": 9007199254740993 }"#), "{written}");
    assert!(written.contains("[9007199254740993, 18446744073709551615]"), "{written}");
    let again = Board::from_json(&written).unwrap();
    assert_eq!(again, board);
    assert_eq!(format_board_json(&again), written);
    let value = serde_json::to_value(&again).unwrap();
    assert_big(&value, "/canvases/0/dials/count");
    assert_big(&value, "/canvases/0/meta/deep/0/id");
    assert_big(&value, "/notes/ids/0");
    assert_eq!(value.pointer("/canvases/0/dials/minus").and_then(Value::as_i64), Some(-(BIG as i64)));
    assert_eq!(value.pointer("/notes/ids/1").and_then(Value::as_u64), Some(u64::MAX));
}

#[test]
fn looks_and_graphs_keep_it() {
    let look = Look::from_json(
        r#"{
      "name": "Big", "outputs": [{ "kind": "web", "entry": "index.html", "cache": { "ttl": 9007199254740993 } }],
      "dials": [{ "id": "n", "type": "number", "default": 9007199254740993, "meta": [[9007199254740993]] }],
      "states": [{ "id": "s", "values": { "n": 9007199254740993 } }],
      "extra": { "a": { "b": { "c": 9007199254740993 } } }
    }"#,
    )
    .unwrap();
    let value = look.to_value();
    assert_big(&value, "/outputs/0/cache/ttl");
    assert_big(&value, "/dials/0/default");
    assert_big(&value, "/dials/0/meta/0/0");
    assert_big(&value, "/states/0/values/n");
    assert_big(&value, "/extra/a/b/c");
    let text = look.to_json();
    assert_eq!(text.matches(BIG_TEXT).count(), 5, "{text}");
    assert_eq!(Look::from_json(&text).unwrap(), look);

    let graph = GraphSpec::from_json(
        r#"{ "nodes": [{ "id": "n", "pin": { "at": 9007199254740993 } }], "wires": [], "seq": 9007199254740993 }"#,
    )
    .unwrap();
    let value = serde_json::to_value(&graph).unwrap();
    assert_big(&value, "/nodes/0/pin/at");
    assert_big(&value, "/seq");
}

#[test]
fn modules_and_their_upgrades_keep_it() {
    let text = r#"{
      "schema": "render-module/v2", "id": "big", "name": "Big", "temporal": "clockless",
      "targets": [{ "backend": "wgsl", "entry": "shader.wgsl", "libs": [], "budget": { "ops": 9007199254740993 } }],
      "params": [{ "id": "n", "type": "number", "default": 0, "meta": { "max_seed": 9007199254740993 } }],
      "presets": { "first": { "values": { "n": 9007199254740993 } } },
      "future": { "nested": [{ "big": 9007199254740993 }] }
    }"#;
    let module = ModuleManifest::from_json(text).unwrap();
    let value = serde_json::to_value(&module).unwrap();
    assert_big(&value, "/targets/0/budget/ops");
    assert_big(&value, "/params/0/meta/max_seed");
    assert_big(&value, "/presets/first/values/n");
    assert_big(&value, "/future/nested/0/big");
    assert_eq!(module.to_json().matches(BIG_TEXT).count(), 4);

    let upgraded = serde_json::to_value(upgrade_legacy_module(text).unwrap()).unwrap();
    assert_big(&upgraded, "/future/nested/0/big");
    assert_big(&upgraded, "/presets/first/values/n");

    // And through the v1 upgrade.
    let v1 = r#"{
      "schema": "render-module/v1", "id": "old", "name": "Old",
      "inputs": [{ "id": "src", "type": "image", "hint": { "bytes": 9007199254740993 } }],
      "params": [{ "id": "n", "type": "number", "default": 1, "validRange": [0, 2], "ledger": 9007199254740993 }],
      "targets": [{ "backend": "webgl2", "entry": "renderer.js" }],
      "shaderLibs": ["hash.glsl"],
      "build": 9007199254740993
    }"#;
    let upgraded = serde_json::to_value(upgrade_legacy_module(v1).unwrap()).unwrap();
    assert_big(&upgraded, "/inputs/0/hint/bytes");
    assert_big(&upgraded, "/params/0/ledger");
    assert_big(&upgraded, "/build");
}

#[test]
fn bundles_keep_it() {
    let text = r#"{
      "runtimeClass": "sandboxed-gpu", "skinHash": "h",
      "skin": { "document": { "id": "d", "nodes": [], "output": { "node": "x", "port": "out" }, "rev": 9007199254740993 } },
      "baked": { "assets": { "a": { "mimeType": "image/png", "hash": "h", "chunk": "a.png", "bytes": 9007199254740993 } } },
      "signature": { "chain": [{ "nonce": 9007199254740993 }] }
    }"#;
    let bundle = DotworkBundle::from_json(text).unwrap();
    assert_eq!(bundle.baked.assets["a"].bytes, Some(BIG));
    let value = serde_json::to_value(&bundle).unwrap();
    assert_big(&value, "/skin/document/rev");
    assert_big(&value, "/baked/assets/a/bytes");
    assert_big(&value, "/signature/chain/0/nonce");
    assert_eq!(DotworkBundle::from_json(&bundle.to_json()).unwrap(), bundle);
}

#[test]
fn decimals_read_back_bit_for_bit() {
    // Inputs where a fast, approximate float parser can land one ulp off.
    let decimals = [
        "0.1",
        "0.30000000000000004",
        "0.0846666667",
        "2.2250738585072011e-308",
        "2.2250738585072014e-308",
        "4.9406564584124654e-324",
        "1.7976931348623157e308",
        "9007199254740993.0",
        "1.00000000000000011102230246251565404236316680908203125",
        "7.038531e-26",
        "123456789012345.6789",
        "0.333333333333",
    ];
    for text in decimals {
        let exact: f64 = text.parse().unwrap();
        let read: f64 = serde_json::from_str(text).unwrap();
        assert_eq!(read.to_bits(), exact.to_bits(), "{text}");
        let in_value: Value = serde_json::from_str(&format!("[{text}]")).unwrap();
        assert_eq!(in_value[0].as_f64().unwrap().to_bits(), exact.to_bits(), "{text} in a Value");
        // Written back, it reads as the same double.
        let written = serde_json::to_string(&exact).unwrap();
        assert_eq!(serde_json::from_str::<f64>(&written).unwrap().to_bits(), exact.to_bits(), "{text} -> {written}");
    }
}
