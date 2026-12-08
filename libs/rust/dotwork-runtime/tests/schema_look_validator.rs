//! LookValidatorTests.swift and the look.check cases of CLITests.swift, ported: the same problems, in
//! the same order, with the same sentences.

mod common;

use std::path::PathBuf;

use dotwork_runtime::schema::{
    detect_unknown_keys, look_check_with, Curve, DialSpec, GraphNode, GraphSpec, GraphWire, Look, LookOutput, LookValidator,
    OutputKind, SizePreset,
};
use serde_json::{json, Value};

/// The example look from docs/CONTRACT.md.
const CONTRACT_LOOK: &str = r##"{
  "format": "dotwork.look",
  "version": 1,
  "name": "Flux",
  "about": "Striped riso posters from one winding path.",
  "outputs": [
    { "kind": "web", "entry": "outputs/web/index.html" },
    { "kind": "metal", "entry": "outputs/metal/look.metal", "spices": ["hash", "noise"] }
  ],
  "dials": [
    { "id": "stripes", "label": "Stripes", "type": "number", "min": 2, "max": 80, "step": 1,
      "default": 24, "sweet": [12, 40], "group": "Field" },
    { "id": "ink1", "label": "Ink 1", "type": "color", "default": "#1d3fbb",
      "sweet": ["#1d3fbb", "#ff48b0", "#00a95c"] },
    { "id": "press", "type": "bool", "default": true },
    { "id": "mode", "type": "choice", "options": ["in", "out"], "default": "in" },
    { "id": "seed", "type": "seed", "default": "a1" },
    { "id": "spacing", "type": "number", "min": 0, "max": 1, "default": 0.5, "cost": "rebake" }
  ],
  "inputs": [ { "id": "photo", "kind": "image", "optional": true } ],
  "states": [],
  "transitions": [],
  "presets": ["4:5", "1:1"]
}"##;

/// A dial written the way look.json writes it.
fn dial(value: Value) -> DialSpec {
    serde_json::from_value(value).expect("dial")
}

/// A look with these dials and one Metal output (`look(_:outputs:)` in the Swift tests).
fn look(dials: Vec<DialSpec>) -> Look {
    Look::new("Test", vec![LookOutput::new(OutputKind::Metal, "look.metal")], dials)
}

fn problems(look: &Look) -> Vec<String> {
    LookValidator::problems(look, None)
}

#[test]
fn contract_example_has_no_problems() {
    let look = Look::from_json(CONTRACT_LOOK).unwrap();
    assert_eq!(look.sizes, Some(vec!["4:5".to_string(), "1:1".to_string()]));
    assert_eq!(problems(&look), Vec::<String>::new());
}

#[test]
fn finds_duplicate_and_bad_ids() {
    let ids = ["a", "a", "my-dial", "2fast", "", "café", "half", "_ok_9", "uint"];
    let dials = ids.iter().enumerate().map(|(i, id)| dial(json!({ "id": id, "type": "bool", "default": i != 1 }))).collect();
    assert_eq!(
        problems(&look(dials)),
        [
            "Dial id \"a\" is used 2 times; ids must be unique.",
            "Dial id \"my-dial\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
            "Dial id \"2fast\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
            "Dial id \"\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
            "Dial id \"café\" isn't a valid identifier: use letters, digits and _, and don't start with a digit.",
            "Dial id \"half\" is a Metal keyword, so the generated FlatDials struct won't compile. Rename it.",
        ]
    );
}

#[test]
fn finds_number_problems() {
    let dials = vec![
        dial(json!({ "id": "high", "type": "number", "min": 0, "max": 10, "default": 12 })),
        dial(json!({ "id": "low", "type": "number", "min": 0, "max": 10, "default": -1 })),
        dial(json!({ "id": "text", "type": "number", "min": 0, "max": 10, "default": "5" })),
        dial(json!({ "id": "flipped", "type": "number", "min": 10, "max": 0, "default": 5 })),
        dial(json!({ "id": "wide", "type": "number", "min": 0, "max": 10, "default": 5, "sweet": [-2, 12] })),
        dial(json!({ "id": "backwards", "type": "number", "min": 0, "max": 10, "default": 5, "sweet": [8, 2] })),
        dial(json!({ "id": "few", "type": "number", "min": 0, "max": 10, "default": 5, "sweet": [3] })),
        dial(json!({ "id": "fine", "type": "number", "min": 0, "max": 1, "default": 0.25, "sweet": [0.1, 0.9] })),
        dial(json!({ "id": "open", "type": "number", "default": 1e6 })),
    ];
    assert_eq!(
        problems(&look(dials)),
        [
            "Dial \"high\": default 12 is above max 10.",
            "Dial \"low\": default -1 is below min 0.",
            "Dial \"text\": default \"5\" should be a number.",
            "Dial \"flipped\": min 10 is above max 0.",
            "Dial \"flipped\": default 5 is below min 10.",
            "Dial \"wide\": sweet spot [-2, 12] goes below min 0.",
            "Dial \"wide\": sweet spot [-2, 12] goes past max 10.",
            "Dial \"backwards\": sweet spot [8, 2] runs high to low.",
            "Dial \"few\": sweet should be [low, high], not [3].",
        ]
    );
}

#[test]
fn finds_color_bool_choice_and_seed_problems() {
    let dials = vec![
        dial(json!({ "id": "ink", "type": "color", "default": "blue", "sweet": ["#ff48b0", "#zzzzzz", "00a95c"] })),
        dial(json!({ "id": "ink2", "type": "color", "default": "#1d3fbb80" })),
        dial(json!({ "id": "press", "type": "bool", "default": 1 })),
        dial(json!({ "id": "mode", "type": "choice", "default": "sideways", "sweet": ["in", "up"], "options": ["in", "out"] })),
        dial(json!({ "id": "mode2", "type": "choice", "default": 0, "options": ["in", "out"] })),
        dial(json!({ "id": "empty", "type": "choice", "default": "x" })),
        dial(json!({ "id": "seed", "type": "seed", "default": 7 })),
    ];
    assert_eq!(
        problems(&look(dials)),
        [
            "Dial \"ink\": default \"blue\" isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
            "Dial \"ink\": sweet colour \"#zzzzzz\" isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
            "Dial \"ink\": sweet colour \"00a95c\" isn't a colour; use \"#rrggbb\" or \"#rrggbbaa\".",
            "Dial \"press\": default 1 should be true or false.",
            "Dial \"mode\": default \"sideways\" isn't one of its options (in, out).",
            "Dial \"mode\": sweet option \"up\" isn't one of its options (in, out).",
            "Dial \"mode2\": default 0 should be one of its options (in, out).",
            "Dial \"empty\" is a choice with no options.",
            "Dial \"seed\": default 7 should be a string, like \"a1\".",
        ]
    );
}

#[test]
fn finds_output_problems() {
    let none = Look::new("Test", vec![], vec![]);
    assert_eq!(problems(&none), ["The look has no outputs, so no canvas can draw it."]);
    let blank = Look::new("Test", vec![LookOutput::new(OutputKind::Web, " ")], vec![]);
    assert_eq!(problems(&blank), ["The web output has no entry file."]);
}

#[test]
fn the_metal_name_lists_are_the_apps() {
    // `metalReservedWordsReallyBreakTheStruct` needs a Metal device; here only the lists' edges, as
    // LookValidator.swift has them.
    for word in ["half", "kernel", "constant", "xor_eq", "threadgroup_imageblock"] {
        assert!(LookValidator::METAL_RESERVED.contains(&word), "{word}");
    }
    for word in ["FLT_MAX", "BFLT_DIG", "INFINITY", "MAXHALF"] {
        assert!(LookValidator::METAL_MACROS.contains(&word), "{word}");
    }
    // float4 is its own check (it only breaks the struct when another dial follows it), in neither list.
    assert!(!LookValidator::METAL_RESERVED.contains(&"float4"));
    assert!(!LookValidator::METAL_MACROS.contains(&"float4"));
    for word in ["uint", "texture", "sampler", "float2", "time", "uv", "seed", "in", "out", "d", "M_PI", "NULL", "DBL_MAX"] {
        assert!(!LookValidator::METAL_RESERVED.contains(&word), "{word} compiles as a field");
        assert!(!LookValidator::METAL_MACROS.contains(&word), "{word} compiles as a field");
    }
}

#[test]
fn finds_metal_names_steps_sizes_outputs_and_inputs() {
    let look = Look::from_json(
        r#"{
      "name": "More",
      "outputs": [{ "kind": "metal", "entry": "a.metal" }, { "kind": "web", "entry": "index.html" },
                  { "kind": "metal", "entry": "b.metal" }],
      "dials": [
        { "id": "FLT_MAX", "type": "number", "default": 0 },
        { "id": "float4", "type": "number", "default": 0 },
        { "id": "flat", "type": "number", "min": 0, "max": 1, "step": 0, "default": 0 },
        { "id": "back", "type": "number", "min": 0, "max": 1, "step": -0.1, "default": 0 }
      ],
      "inputs": [
        { "id": "photo", "kind": "image" },
        { "id": "slide", "kind": "slider" },
        { "id": "theme", "kind": "choice" },
        { "id": "mood", "kind": "choice", "options": [] },
        { "id": "scroll", "kind": "number", "min": 1, "max": 0 }
      ],
      "sizes": ["4:5", "b5"]
    }"#,
    )
    .unwrap();
    let presets = SizePreset::ALL.iter().map(|preset| preset.id).collect::<Vec<_>>().join(", ");
    assert_eq!(
        problems(&look),
        [
            "Dial id \"FLT_MAX\" is a Metal macro, so the generated FlatDials struct won't compile. Rename it.".to_string(),
            "Dial id \"float4\" is the type of every FlatDials field, so the struct won't compile once another dial follows it. Rename it.".to_string(),
            "Dial \"flat\": step 0 should be above 0.".to_string(),
            "Dial \"back\": step -0.1 should be above 0.".to_string(),
            "The look has 2 metal outputs; a canvas only ever uses the first.".to_string(),
            format!("Size \"b5\" isn't a size preset; use {presets}."),
            "Input \"slide\" has kind \"slider\"; use image, number, choice, trigger, bool.".to_string(),
            "Input \"theme\" is a choice with no options.".to_string(),
            "Input \"mood\" is a choice with no options.".to_string(),
            "Input \"scroll\": min 1 is above max 0.".to_string(),
        ]
    );
}

#[test]
fn finds_state_problems() {
    let look = Look::from_json(
        r##"{
      "name": "Broken states",
      "outputs": [{ "kind": "metal", "entry": "look.metal" }],
      "dials": [
        { "id": "bloom", "type": "number", "min": 0, "max": 1, "default": 0 },
        { "id": "drift", "type": "number", "min": 0, "max": 1, "default": 0 },
        { "id": "ink", "type": "color", "default": "#000000" },
        { "id": "mode", "type": "choice", "options": ["in", "out"], "default": "in" }
      ],
      "inputs": [
        { "id": "tap", "kind": "trigger" },
        { "id": "theme", "kind": "choice", "options": ["purple", "green"] },
        { "id": "scroll", "kind": "number" }
      ],
      "states": [
        { "id": "closed", "layer": "motion", "values": { "bloom": 0 } },
        { "id": "open", "layer": "motion", "values": { "bloom": 1, "drift": 1, "glow": 1, "mode": "sideways" } },
        { "id": "top", "layer": "scroll", "values": { "drift": 0 } },
        { "id": "loose", "values": { "bloom": 1, "ink": "red" } },
        { "id": "lost", "layer": "nowhere", "values": {} }
      ],
      "transitions": [
        { "from": "closed", "to": "open", "layer": "motion", "when": "tap", "duration": 1, "curve": "boing" },
        { "from": "open", "to": "shut", "layer": "motion", "when": "tapp" },
        { "from": "*", "to": "open", "layer": "motion", "when": "theme == pruple" },
        { "from": "open", "to": "closed", "layer": "motion", "when": "tap == true", "duration": -1 },
        { "from": "top", "to": "closed", "layer": "motion", "when": "two words" },
        { "from": "top", "to": "top", "layer": "scroll", "curve": "spring(0.3)" },
        { "from": "closed", "to": "open", "layer": "ghost" }
      ],
      "layers": [
        { "id": "motion", "dials": ["bloom", "sparkle"], "initial": "top" },
        { "id": "scroll", "dials": ["drift", "bloom"], "initial": "nope",
          "blend": { "input": "tap", "stops": [[0, "top"], [1, "closed"], ["x"]] } }
      ]
    }"##,
    )
    .unwrap();
    assert_eq!(
        problems(&look),
        [
            "Layer \"motion\" owns \"sparkle\", which isn't a dial.",
            "Layer \"motion\" starts in \"top\", but that state is on layer \"scroll\".",
            "Dial \"bloom\" is owned by two layers, \"motion\" and \"scroll\"; it can belong to one.",
            "Layer \"scroll\" starts in \"nope\", which isn't a state.",
            "Layer \"scroll\" blends on input \"tap\", which is a trigger, not a number.",
            "Layer \"scroll\" has a blend stop at 1 for \"closed\", but that state is on layer \"motion\".",
            "Layer \"scroll\" has a blend stop [\"x\"]; use [position, \"state\"].",
            "State \"open\" is on layer \"motion\" but sets \"drift\", which layer \"scroll\" owns.",
            "State \"open\" sets \"glow\", which isn't a dial.",
            "State \"open\" is on layer \"motion\" but sets \"mode\", which that layer doesn't own.",
            "State \"open\" sets \"mode\" to \"sideways\", which isn't one of its options (in, out).",
            "State \"loose\" has no layer but sets \"bloom\", which layer \"motion\" owns.",
            "State \"loose\" sets \"ink\" to \"red\", which isn't a \"#rrggbb\" or \"#rrggbbaa\" colour.",
            "State \"lost\" is on layer \"nowhere\", which isn't declared in layers.",
            "Transition from \"closed\" to \"open\" has curve \"boing\"; use linear, easeIn, easeOut, easeInOut, cubic(x1, y1, x2, y2) or spring(bounce).",
            "Transition from \"open\" to \"shut\": there's no state \"shut\".",
            "Transition from \"open\" to \"shut\" waits on input \"tapp\", which isn't declared in inputs.",
            "Transition from \"*\" to \"open\" compares \"theme\" with \"pruple\", which isn't one of its options (purple, green).",
            "Transition from \"open\" to \"closed\" has a negative duration.",
            "Transition from \"open\" to \"closed\" compares trigger \"tap\"; a trigger only fires, so use when \"tap\".",
            "Transition from \"top\" to \"closed\" is on layer \"motion\", but state \"top\" is on layer \"scroll\".",
            "Transition from \"top\" to \"closed\" has when \"two words\", which can't be read; use an input id, or a comparison like \"theme == purple\".",
            "Transition from \"top\" to \"top\" is on layer \"scroll\", which follows a blend, so it never runs.",
            "Transition from \"closed\" to \"open\" is on layer \"ghost\", which isn't declared in layers.",
        ]
    );
}

#[test]
fn finds_duplicate_state_model_ids() {
    let look = Look::from_json(
        r#"{
      "name": "Twice", "outputs": [{ "kind": "web", "entry": "index.html" }],
      "dials": [{ "id": "a", "type": "number", "default": 0 }],
      "inputs": [{ "id": "tap", "kind": "trigger" }, { "id": "tap", "kind": "trigger" }],
      "states": [{ "id": "s", "values": {} }, { "id": "s", "values": {} }],
      "layers": [{ "id": "l", "dials": [] }, { "id": "l", "dials": [] }]
    }"#,
    )
    .unwrap();
    assert_eq!(
        problems(&look),
        [
            "Input id \"tap\" is used 2 times; ids must be unique.",
            "Layer id \"l\" is used 2 times; ids must be unique.",
            "State id \"s\" is used 2 times; ids must be unique.",
        ]
    );
}

#[test]
fn finds_graph_problems() {
    let look = Look::from_json(CONTRACT_LOOK).unwrap();
    let mut field = GraphNode::new("field", "Field");
    field.dials = vec!["stripes".into(), "seed".into(), "glow".into()];
    let mut inks = GraphNode::new("inks", "Inks");
    inks.dials = vec!["ink1".into(), "seed".into(), "ink1".into()];
    inks.position = Some(vec![10.0]);
    let graph = GraphSpec::new(
        vec![field, inks, GraphNode::new("inks", "Inks again")],
        vec![GraphWire::new("field", "print"), GraphWire::new("ghost", "ghost"), GraphWire::new("field", "inks")],
    );
    assert_eq!(
        LookValidator::graph_problems(&graph, &look),
        [
            "Graph node id \"inks\" is used 2 times; ids must be unique.",
            "Graph node \"field\" shows \"glow\", which isn't a dial.",
            "Dial \"seed\" is on two graph nodes, \"field\" and \"inks\"; it can be on one.",
            "Graph node \"inks\" has position [10]; use [x, y].",
            "Graph wire from \"field\" to \"print\": there's no node \"print\".",
            "Graph wire from \"ghost\" to \"ghost\": there's no node \"ghost\".",
        ]
    );
    assert_eq!(LookValidator::problems(&look, Some(&graph)).len(), 6);
}

#[test]
fn curve_names_parse_or_not() {
    assert_eq!(Curve::parse(""), Some(Curve::Linear));
    assert_eq!(Curve::parse("linear"), Some(Curve::Linear));
    assert_eq!(Curve::parse("ease In"), Some(Curve::Cubic(0.42, 0.0, 1.0, 1.0)));
    assert_eq!(Curve::parse("cubic(0.2, 0, 0.2, 1)"), Some(Curve::Cubic(0.2, 0.0, 0.2, 1.0)));
    assert_eq!(Curve::parse("spring(0.3)"), Some(Curve::Spring { bounce: 0.3 }));
    assert_eq!(Curve::parse("boing"), None);
    assert_eq!(Curve::parse("cubic(1, 2)"), None);
    assert_eq!(Curve::parse_or_linear(Some("boing")), Curve::Linear);
    assert_eq!(Curve::parse_or_linear(None), Curve::Linear);
}

// MARK: - look.check (CLITests.swift)

/// A scratch folder under Cargo's per-crate test directory (inside the build's target folder).
fn scratch(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dotwork-schema-look-check").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("scratch folder");
    folder
}

/// Writes a small synthetic look folder; `dial_extra` lands in the first dial's JSON (`writeLook`).
fn write_look(folder: &std::path::Path, dial_extra: &str, graph: Option<&str>) {
    let look = format!(
        r#"{{
  "name": "Check",
  "outputs": [{{"kind": "web", "entry": "index.html"}}],
  "dials": [{{"id": "size", "type": "number", "min": 0, "max": 1, "default": 0.5{dial_extra}}}]
}}"#
    );
    std::fs::write(folder.join("look.json"), look).expect("look.json");
    if let Some(graph) = graph {
        std::fs::write(folder.join("graph.json"), graph).expect("graph.json");
    }
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

#[test]
fn look_check_finds_unknown_keys_and_problems() {
    let good = scratch("good");
    write_look(&good, r#", "label": "Size""#, None);
    let ok = test_look_check(&good);
    assert_eq!(ok["ok"], json!(true), "{ok}");
    assert_eq!(ok["name"], json!("Check"));
    assert_eq!(ok["problems"], json!([]));
    assert_eq!(ok["unknownKeys"], json!([]));
    // A path to look.json means its folder.
    assert_eq!(test_look_check(&good.join("look.json"))["folder"], ok["folder"]);
    assert!(ok["folder"].as_str().unwrap().ends_with("dotwork-schema-look-check/good"), "{ok}");

    let typo = scratch("typo");
    write_look(
        &typo,
        r#", "lable": "Size""#,
        Some(r#"{"nodes": [{"id": "n", "title": "N", "dials": ["size"], "colour": 1}], "wires": []}"#),
    );
    let typo_result = test_look_check(&typo);
    assert_eq!(typo_result["ok"], json!(false));
    assert_eq!(strings(&typo_result["unknownKeys"]), ["look.json: dials[0].lable", "graph.json: nodes[0].colour"]);

    let bad = scratch("bad");
    write_look(&bad, r#", "step": "big""#, None);
    let bad_result = test_look_check(&bad);
    assert_eq!(bad_result["ok"], json!(false));
    assert!(strings(&bad_result["problems"])[0].starts_with("look.json: "), "{bad_result}");

    let missing = test_look_check(&good.join("../nothing"));
    assert_eq!(missing["ok"], json!(false));
    assert!(strings(&missing["problems"])[0].starts_with("No look.json in"), "{missing}");
    assert!(!missing["folder"].as_str().unwrap().contains(".."), "{missing}");
}

#[test]
fn the_example_looks_check_clean() {
    for name in common::example_looks() {
        let result = test_look_check(&common::examples().join(&name));
        assert_eq!(result["ok"], json!(true), "{name}: {result}");
    }
}

#[test]
fn unknown_keys_are_named_by_path() {
    let look = r#"{
      "name": "Check", "lable": "x",
      "outputs": [{"kind": "web", "entry": "index.html", "spice": ["hash"]}],
      "dials": [{"id": "size", "type": "number", "default": 0.5, "lable": "Size"}],
      "states": [{"id": "s", "values": {"size": 1}, "colour": "red"}],
      "layers": [{"id": "l", "dials": ["size"], "blend": {"input": "x", "stops": [], "eas": 1}}]
    }"#;
    assert_eq!(
        detect_unknown_keys(look, "look.json"),
        // Keys are walked in sorted order: "lable" comes before "layers".
        [
            "look.json: dials[0].lable",
            "look.json: lable",
            "look.json: layers[0].blend.eas",
            "look.json: outputs[0].spice",
            "look.json: states[0].colour",
        ]
    );
    // Known keys, `null` optional values and the old `presets` name aren't unknown.
    let clean = r#"{"name": "A", "about": null, "outputs": [], "dials": [], "presets": ["og"]}"#;
    assert_eq!(detect_unknown_keys(clean, "look.json"), Vec::<String>::new());
    // With both names, `presets` is ignored, so it's named.
    let both = r#"{"name": "A", "outputs": [], "dials": [], "sizes": ["1:1"], "presets": ["og"]}"#;
    assert_eq!(detect_unknown_keys(both, "look.json"), ["look.json: presets"]);
    // Graphs, by the file's last path component; other files and broken JSON have none.
    assert_eq!(
        detect_unknown_keys(r#"{"nodes": [{"id": "n", "colour": 1}], "wires": [{"from": "n", "to": "n", "w": 2}]}"#, "x/graph.json"),
        ["x/graph.json: nodes[0].colour", "x/graph.json: wires[0].w"]
    );
    assert_eq!(detect_unknown_keys(r#"{"a": 1}"#, "board.dotwork-board"), Vec::<String>::new());
    assert_eq!(detect_unknown_keys("{ nope", "look.json"), Vec::<String>::new());
}

fn test_look_check(folder: &std::path::Path) -> serde_json::Value {
    let abs = if folder.is_absolute() {
        folder.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(folder)).unwrap_or_else(|_| folder.to_path_buf())
    };
    look_check_with(&abs, &|p| std::fs::read(p).ok())
}
