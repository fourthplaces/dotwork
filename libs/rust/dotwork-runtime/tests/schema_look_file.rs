//! LookFileTests.swift, ported: how `look.json` reads and writes.

mod common;

use dotwork_runtime::schema::{InputKind, InputSpec, Look, SizePreset, LOOK_FORMAT};
use serde_json::{json, Value};

#[test]
fn looks_may_leave_out_format_and_version() {
    let look = Look::from_json(r#"{"name": "Bare", "outputs": [], "dials": []}"#).unwrap();
    assert_eq!(look.format, LOOK_FORMAT);
    assert_eq!(look.version, 1);
    assert!(look.unknown.is_empty());

    // `null` reads as missing, as Swift's decodeIfPresent does.
    let nulls = Look::from_json(r#"{"format": null, "version": null, "name": "N", "outputs": [], "dials": [], "about": null}"#)
        .unwrap();
    assert_eq!(nulls.format, LOOK_FORMAT);
    assert_eq!(nulls.version, 1);
    assert_eq!(nulls.about, None);
}

#[test]
fn size_presets_read_from_sizes_or_presets() {
    let new = Look::from_json(r#"{"name": "A", "outputs": [], "dials": [], "sizes": ["4:5", "1:1"]}"#).unwrap();
    assert_eq!(new.sizes, Some(vec!["4:5".to_string(), "1:1".to_string()]));
    let old = Look::from_json(r#"{"name": "A", "outputs": [], "dials": [], "presets": ["og"]}"#).unwrap();
    assert_eq!(old.sizes, Some(vec!["og".to_string()]));
    assert!(old.unknown.is_empty());
    let both =
        Look::from_json(r#"{"name": "A", "outputs": [], "dials": [], "sizes": ["1:1"], "presets": ["og"]}"#).unwrap();
    assert_eq!(both.sizes, Some(vec!["1:1".to_string()]));
    // The app ignores `presets` when `sizes` is there; here it's an unknown key, kept as written.
    assert_eq!(both.unknown.get("presets"), Some(&json!(["og"])));
    let none = Look::from_json(r#"{"name": "A", "outputs": [], "dials": []}"#).unwrap();
    assert_eq!(none.sizes, None);

    // Written under the new name, and read back the same.
    let text = new.to_json();
    assert!(text.contains("\"sizes\"") && !text.contains("\"presets\""), "{text}");
    assert_eq!(Look::from_json(&text).unwrap(), new);
    let text = old.to_json();
    assert!(text.contains("\"sizes\"") && !text.contains("\"presets\""), "{text}");
}

#[test]
fn input_kinds_keep_their_strings_on_disk() {
    let inputs: Vec<InputSpec> =
        serde_json::from_str(r#"[{"id": "tap", "kind": "trigger"}, {"id": "mic", "kind": "audio"}]"#).unwrap();
    let kinds: Vec<InputKind> = inputs.iter().map(|input| input.kind.clone()).collect();
    assert_eq!(kinds, vec![InputKind::Trigger, InputKind::Other("audio".to_string())]);
    let written = serde_json::to_value(&inputs).unwrap();
    let texts: Vec<&str> = written.as_array().unwrap().iter().filter_map(|input| input["kind"].as_str()).collect();
    assert_eq!(texts, ["trigger", "audio"]);
    assert_eq!(InputKind::KNOWN, ["image", "number", "choice", "trigger", "bool"]);
}

#[test]
fn unknown_keys_survive_at_every_level() {
    let text = r##"{
      "name": "Kept",
      "outputs": [{ "kind": "web", "entry": "web/index.html", "cache": "none" }],
      "dials": [{ "id": "ink", "type": "color", "default": "#ff0000", "swatch": [1, 2] }],
      "inputs": [{ "id": "tap", "kind": "trigger", "haptic": true }],
      "states": [{ "id": "rest", "values": { "ink": "#000000" }, "mood": "calm" }],
      "transitions": [{ "from": "*", "to": "rest", "spring": { "mass": 2 } }],
      "layers": [{ "id": "base", "dials": ["ink"], "blend": { "input": "s", "stops": [[0, "rest"]], "ease": 1 }, "z": 3 }],
      "author": { "name": "Somebody" }
    }"##;
    let look = Look::from_json(text).unwrap();
    assert_eq!(look.unknown.get("author"), Some(&json!({ "name": "Somebody" })));
    assert_eq!(look.outputs[0].unknown.get("cache"), Some(&json!("none")));
    assert_eq!(look.dials[0].unknown.get("swatch"), Some(&json!([1, 2])));
    assert_eq!(look.inputs.as_ref().unwrap()[0].unknown.get("haptic"), Some(&json!(true)));
    assert_eq!(look.states.as_ref().unwrap()[0].unknown.get("mood"), Some(&json!("calm")));
    assert_eq!(look.transitions.as_ref().unwrap()[0].unknown.get("spring"), Some(&json!({ "mass": 2 })));
    let layer = &look.layers.as_ref().unwrap()[0];
    assert_eq!(layer.unknown.get("z"), Some(&json!(3)));
    assert_eq!(layer.blend.as_ref().unwrap().unknown.get("ease"), Some(&json!(1)));

    let raw: Value = serde_json::from_str(text).unwrap();
    let mut expected = raw.clone();
    expected["format"] = json!(LOOK_FORMAT);
    expected["version"] = json!(1);
    common::assert_same_json(&look.to_value(), &expected);
    assert_eq!(Look::from_json(&look.to_json()).unwrap(), look);
}

#[test]
fn missing_required_keys_name_the_key() {
    let error = Look::from_json(r#"{"outputs": [], "dials": []}"#).unwrap_err().to_string();
    assert!(error.contains("name"), "{error}");
    assert!(Look::from_json("{ nope").is_err());
    assert!(Look::from_json(r#"{"name": "A", "outputs": [], "dials": [{"id": "x", "type": "slider", "default": 0}]}"#).is_err());
}

#[test]
fn the_size_presets_are_the_apps() {
    assert_eq!(SizePreset::ALL.len(), 13);
    let ids: Vec<&str> = SizePreset::ALL.iter().map(|preset| preset.id).collect();
    assert_eq!(
        ids,
        ["1:1", "4:5", "9:16", "16:9", "3:2", "2:3", "iphone", "iphone-se", "og", "a4", "a3", "letter", "tabloid"]
    );
    let portrait = SizePreset::named("4:5").unwrap();
    assert_eq!((portrait.width, portrait.height), (1080.0, 1350.0));
    assert_eq!(SizePreset::named("poster"), None);
}

#[test]
fn labels_come_from_ids_in_sentence_case() {
    assert_eq!(dotwork_runtime::schema::label_from_id("scroll"), "Scroll");
    assert_eq!(dotwork_runtime::schema::label_from_id("ink_weight"), "Ink weight");
    assert_eq!(dotwork_runtime::schema::label_from_id(""), "");
}
