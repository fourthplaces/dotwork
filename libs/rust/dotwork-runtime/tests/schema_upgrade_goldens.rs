//! `upgrade_legacy_module_json` against the runtime's old upgrade (`upgradeLegacyModuleJson` in the
//! checked-in libs/render-host/wasm/pkg-studio build), for every module in
//! libs/render-host/assets/modules. tests/golden/upgrade/<module>.json holds the old upgrade's output,
//! written by tests/golden/upgrade_goldens.mjs.
//!
//! The comparison is of the exact JSON shape a host receives: every key on both sides, with the same
//! kind of value. A missing key, `null`, `[]` and `{}` are all different (hosts call `.find` on lists the
//! old upgrade always wrote). Only two things are not compared: the order of an object's keys, and how
//! a number is written (`3` and `3.0` are the same number; the value must be exactly equal). The old
//! output repeats some keys (serde's flattened maps); as JSON parsers do, the last one counts.

mod common;

use std::path::{Path, PathBuf};

use dotwork_runtime::schema::{upgrade_legacy_module_json, upgrade_project_json};
use serde_json::{json, Value};

/// The command that writes the goldens, from the repository root.
const GENERATE: &str = "node libs/rust/dotwork-schema/tests/golden/upgrade_goldens.mjs";

/// The module folders checked in under libs/render-host/assets/modules: v2 and v1 manifests.
const MODULES: [&str; 8] = [
    "currents-wgsl",
    "omono-icon-wgsl",
    "pop",
    "poster",
    "riso-print",
    "screen-wgsl",
    "specks-wgsl",
    "tide-wgsl",
];

fn golden_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/upgrade"))
}

fn folder_of(module: &Path) -> String {
    module.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// An integer as itself; a decimal as the integer it equals exactly, if it does.
fn exact_integer(number: &serde_json::Number) -> Option<i128> {
    if let Some(n) = number.as_u64() {
        return Some(i128::from(n));
    }
    if let Some(n) = number.as_i64() {
        return Some(i128::from(n));
    }
    let n = number.as_f64()?;
    // Every f64 of magnitude at least 2^53 is whole; below 2^127 the cast is exact.
    (n.is_finite() && n.fract() == 0.0 && n.abs() < 1.7e38).then_some(n as i128)
}

/// The same numeric value, however it is written: integers exactly, a whole decimal against an
/// integer exactly, two decimals bit for bit.
fn same_number(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    match (a.is_f64(), b.is_f64()) {
        (false, false) => exact_integer(a) == exact_integer(b),
        (true, true) => a.as_f64() == b.as_f64(),
        _ => exact_integer(a).is_some() && exact_integer(a) == exact_integer(b),
    }
}

/// `null`, a list, an object, ...: what a host's `typeof` / `Array.isArray` would tell apart.
fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a bool",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

fn shown(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 160 {
        format!("{}…", text.chars().take(160).collect::<String>())
    } else {
        text
    }
}

fn child_path(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// Every place `ours` differs from `theirs` in shape or value, one line each.
fn differences(ours: &Value, theirs: &Value, path: &str, out: &mut Vec<String>) {
    let here = if path.is_empty() { "(top)" } else { path };
    match (ours, theirs) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let at = child_path(path, key);
                match (a.get(key), b.get(key)) {
                    (Some(x), Some(y)) => differences(x, y, &at, out),
                    (Some(x), None) => out.push(format!("{at}: only ours has {}", shown(x))),
                    (None, Some(y)) => out.push(format!("{at}: missing; the old upgrade has {}", shown(y))),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                differences(x, y, &format!("{path}[{index}]"), out);
            }
            if a.len() != b.len() {
                out.push(format!("{here}: {} items; the old upgrade has {}", a.len(), b.len()));
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            if !same_number(x, y) {
                out.push(format!("{here}: ours is {x}; the old upgrade has {y}"));
            }
        }
        _ if ours == theirs => {}
        _ if kind_of(ours) != kind_of(theirs) => out.push(format!(
            "{here}: ours is {} ({}); the old upgrade has {} ({})",
            kind_of(ours),
            shown(ours),
            kind_of(theirs),
            shown(theirs)
        )),
        _ => out.push(format!("{here}: ours is {}; the old upgrade has {}", shown(ours), shown(theirs))),
    }
}

#[test]
fn the_eight_modules_each_have_a_golden() {
    let folders: Vec<String> = common::module_files().iter().map(|path| folder_of(path)).collect();
    assert_eq!(folders, MODULES, "the checked-in modules changed: update MODULES and run `{GENERATE}`");

    let missing: Vec<&str> =
        MODULES.iter().copied().filter(|module| !golden_dir().join(format!("{module}.json")).is_file()).collect();
    assert!(
        missing.is_empty(),
        "no old-upgrade output for {missing:?}: from the repository root, run `{GENERATE}` and check in tests/golden/upgrade/"
    );
    let mut stale: Vec<String> = std::fs::read_dir(golden_dir())
        .expect("golden folder")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".json") && !MODULES.contains(&name.trim_end_matches(".json")))
        .collect();
    stale.sort();
    assert!(stale.is_empty(), "goldens with no module: {stale:?}");
}

#[test]
fn every_module_upgrades_the_way_the_old_runtime_did() {
    let mut report = Vec::new();
    let mut compared = 0;
    for module in common::module_files() {
        let folder = folder_of(&module);
        let golden = golden_dir().join(format!("{folder}.json"));
        if !golden.is_file() {
            report.push(format!("{folder}: no golden; from the repository root, run `{GENERATE}`"));
            continue;
        }
        let theirs = common::read_value(&golden);
        let ours = match upgrade_legacy_module_json(&common::read(&module)) {
            Ok(text) => serde_json::from_str::<Value>(&text).expect("the upgrade writes JSON"),
            Err(error) => {
                report.push(format!("{folder}: refused: {error}"));
                continue;
            }
        };
        let mut found = Vec::new();
        differences(&ours, &theirs, "", &mut found);
        compared += 1;
        if !found.is_empty() {
            report.push(format!("{folder} ({} differences):\n  {}", found.len(), found.join("\n  ")));
        }
    }
    assert!(report.is_empty(), "the upgrade differs from the old runtime's:\n{}", report.join("\n"));
    assert_eq!(compared, MODULES.len());
}

#[test]
fn the_example_board_upgrades_to_the_project_the_old_runtime_made() {
    let golden = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/project/examples.json"));
    let theirs = common::read_value(&golden);
    let board = common::examples().join("examples.dotwork-board");
    let ours: Value = serde_json::from_str(&upgrade_project_json(&common::read(&board)).unwrap()).unwrap();
    let mut found = Vec::new();
    differences(&ours, &theirs, "", &mut found);
    assert!(found.is_empty(), "the project differs from the old runtime's:\n  {}", found.join("\n  "));
    // And a project reads back as itself.
    let again: Value = serde_json::from_str(&upgrade_project_json(&ours.to_string()).unwrap()).unwrap();
    common::assert_same_json(&again, &ours);
}

/// The comparison itself, since it decides what "the same" means for every module above.
#[test]
fn the_comparison_is_of_the_exact_shape() {
    // Key order and how a number is written don't matter.
    let mut found = Vec::new();
    differences(
        &json!({ "a": 1, "d": [1.5, { "e": "x" }], "big": 9007199254740993u64, "neg": -2 }),
        &json!({ "d": [1.5, { "e": "x" }], "a": 1.0, "big": 9007199254740993u64, "neg": -2.0 }),
        "",
        &mut found,
    );
    assert!(found.is_empty(), "{found:?}");
    // The old output's repeated keys: the last one counts, as for any JSON parser.
    let repeated: Value = serde_json::from_str(r#"{"min":0.0,"type":"number","min":0}"#).unwrap();
    differences(&json!({ "type": "number", "min": 0 }), &repeated, "", &mut found);
    assert!(found.is_empty(), "{found:?}");

    // Missing, null, [] and {} are four different things; so are a list and an object.
    differences(
        &json!({ "a": null, "b": [], "c": {}, "d": [], "list": [1, 2], "x": 1, "only": true }),
        &json!({ "a": [], "b": {}, "d": null, "list": [1], "x": "1", "theirs": [0], "e": null }),
        "",
        &mut found,
    );
    assert_eq!(
        found,
        [
            "a: ours is null (null); the old upgrade has a list ([])",
            "b: ours is a list ([]); the old upgrade has an object ({})",
            "c: only ours has {}",
            "d: ours is a list ([]); the old upgrade has null (null)",
            "e: missing; the old upgrade has null",
            "list: 2 items; the old upgrade has 1",
            "only: only ours has true",
            "theirs: missing; the old upgrade has [0]",
            "x: ours is a number (1); the old upgrade has a string (\"1\")",
        ]
    );

    // Numbers are compared exactly: past 2^53 an integer and the nearest double differ.
    found.clear();
    differences(
        &json!({ "big": 9007199254740993u64, "half": 0.5, "whole": 3 }),
        &json!({ "big": 9007199254740992.0, "half": 0.50000001, "whole": 3.5 }),
        "",
        &mut found,
    );
    assert_eq!(
        found,
        [
            "big: ours is 9007199254740993; the old upgrade has 9007199254740992.0",
            "half: ours is 0.5; the old upgrade has 0.50000001",
            "whole: ours is 3; the old upgrade has 3.5",
        ]
    );
}

/// The wire shape is only the upgrade's: saving a typed manifest still writes back what the file said.
#[test]
fn the_wire_shape_is_scoped_to_the_upgrade() {
    let raw = r#"{"schema": "render-module/v2", "id": "m", "name": "M", "temporal": "clockless",
        "targets": [{ "backend": "wgsl", "entry": "shader.wgsl" }],
        "inputs": [{ "id": "photo", "port": "surface", "kind": "image", "mood": { "x": 9007199254740993 } }],
        "params": [{ "id": "a", "type": "number", "default": 1 }], "presets": {}}"#;
    let module = dotwork_runtime::schema::ModuleManifest::from_json(raw).unwrap();
    let saved: Value = serde_json::from_str(&module.to_json()).unwrap();
    assert!(saved.get("layers").is_none() && saved.get("pipeline").is_none(), "{saved}");
    assert!(saved["inputs"][0].get("default").is_none(), "{saved}");

    let upgraded: Value = serde_json::from_str(&upgrade_legacy_module_json(raw).unwrap()).unwrap();
    for key in ["layers", "states", "transitions", "stages", "outputs"] {
        assert_eq!(upgraded[key], json!([]), "{key}");
    }
    assert_eq!((&upgraded["pipeline"], &upgraded["sizing"]), (&Value::Null, &Value::Null));
    let photo = &upgraded["inputs"][0];
    assert_eq!((&photo["default"], &photo["role"], &photo["slot"]), (&Value::Null, &Value::Null, &Value::Null));
    assert_eq!(photo["format"], json!("rgba8_unorm"));
    // An input key neither upgrade knows is kept, exactly.
    assert_eq!(photo["mood"]["x"].as_u64(), Some(9007199254740993));
    // And the upgraded JSON reads back, and upgrades again, to the same JSON.
    let again: Value = serde_json::from_str(&upgrade_legacy_module_json(&upgraded.to_string()).unwrap()).unwrap();
    let mut found = Vec::new();
    differences(&again, &upgraded, "", &mut found);
    assert!(found.is_empty(), "{found:?}");
}
