//! The Metal assembler against the example looks in `examples/` and the spice drawer in `libs/spices`.
//! Each look's real `look.json` and Metal entry file are built, and each build is compiled by this
//! Mac's MTLDevice (see `common::metal_verifier`), which must find the two functions LayerThing's
//! pipeline looks up.

mod common;

use common::{folders_with, metal_available, metal_compile, read_json, read_text, repo, spices_dir};
use dotwork_shader::{LookView, MetalBuild, MetalSource, OutputView, ShaderError, SpiceNameProblem};

/// The functions `MetalCanvasHost` makes its pipeline from.
const LOOK_FUNCTIONS: [&str; 2] = [MetalBuild::VERTEX_FUNCTION, MetalBuild::FRAGMENT_FUNCTION];

fn metal_output(entry: &str, spices: &[&str]) -> OutputView {
    OutputView {
        kind: "metal".to_string(),
        entry: entry.to_string(),
        spices: spices.iter().map(|name| name.to_string()).collect(),
    }
}

#[test]
fn every_example_look_with_a_metal_output_builds_and_compiles() {
    let drawer = spices_dir();
    let mut built = Vec::new();
    for (name, dir) in folders_with(&repo().join("examples"), "look.json") {
        let look = read_json(&dir.join("look.json"));
        let view = LookView::from_json(&look).unwrap_or_else(|error| panic!("{name}: {error}"));
        let Some(output) = view.output("metal") else {
            let error = MetalSource::build_json(&look, "metal", &dir, Some(&drawer)).unwrap_err();
            assert_eq!(error.to_string(), "The look has no \"metal\" output.", "{name}");
            continue;
        };
        let build = MetalSource::build(&view, output, &dir, Some(&drawer)).unwrap_or_else(|error| panic!("{name}: {error}"));

        // Prelude, then LTDials, then each spice once from the drawer in listed order, then the look.
        let head = format!("{}\n{}\n", MetalSource::PRELUDE, MetalSource::dials_struct(&view.dials));
        assert!(build.source.starts_with(&head), "{name}: the prelude and LTDials come first");
        let mut at = head.len();
        let mut seen = Vec::new();
        for spice in &output.spices {
            if seen.contains(spice) {
                continue;
            }
            seen.push(spice.clone());
            let label = drawer.join(format!("metal/{spice}.metal")).display().to_string();
            let marker = format!("// spice: {spice}\n#line 1 \"{label}\"\n");
            let found = build.source[at..].find(&marker).unwrap_or_else(|| panic!("{name}: no {marker:?} after byte {at}"));
            at += found + marker.len();
        }
        let look_marker = format!("// look: {0}\n#line 1 \"{0}\"\n", output.entry);
        assert!(build.source[at..].contains(&look_marker), "{name}: the look file comes last");
        assert!(build.source.ends_with(&read_text(&dir.join(&output.entry))), "{name}: the look file is pasted whole");
        assert_eq!(build.spices.len(), seen.len(), "{name}");
        assert_eq!(build.dial_slots.len(), view.dials.len(), "{name}");
        assert_eq!(build.dials_size, view.dials.len().max(1) * 16, "{name}");
        assert!(build.source.contains("fragment float4 look_main("), "{name}: the look defines look_main");

        // The typed look from dotwork-schema gives the same view, so the same build.
        let typed = dotwork_schema::Look::load(&dir).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(LookView::from_look(&typed), view, "{name}: the schema's look and the raw file disagree");

        if metal_available() {
            metal_compile(&build.source, &LOOK_FUNCTIONS)
                .unwrap_or_else(|error| panic!("{name} doesn't compile as Metal:\n{error}"));
        }
        built.push(name);
    }
    for expected in ["screen", "specks", "tide"] {
        assert!(built.iter().any(|name| name == expected), "examples/{expected} should have a metal output; built {built:?}");
    }
}

#[test]
fn spices_listed_twice_are_pasted_once_in_order() {
    let dir = repo().join("examples/specks");
    let view = LookView::from_json(&read_json(&dir.join("look.json"))).unwrap();
    let output = metal_output("outputs/metal/look.metal", &["hash", "noise", "hash"]);
    let build = MetalSource::build(&view, &output, &dir, Some(&spices_dir())).unwrap();
    let names: Vec<&str> = build.spices.iter().map(|spice| spice.name.as_str()).collect();
    assert_eq!(names, ["hash", "noise"]);
    assert_eq!(build.source.matches("// spice: hash\n").count(), 1);
    let order: Vec<usize> = ["struct LTVertexOut", "struct LTDials", "// spice: hash", "// spice: noise", "// look: "]
        .iter()
        .map(|marker| build.source.find(marker).unwrap_or_else(|| panic!("no {marker}")))
        .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
}

#[test]
fn a_looks_own_spice_comes_before_the_drawer() {
    // `libs/` holds `spices/metal/hash.metal`, so as a look folder its copy is the local one.
    let look_dir = repo().join("libs");
    let view = LookView { name: None, dials: Vec::new(), outputs: Vec::new() };
    let output = metal_output("spices/metal/color.metal", &["hash"]);
    let build = MetalSource::build(&view, &output, &look_dir, Some(&spices_dir())).unwrap();
    assert!(build.spices[0].local);
    assert_eq!(build.spices[0].label, "spices/metal/hash.metal");
    assert!(build.source.contains("// spice: hash\n#line 1 \"spices/metal/hash.metal\"\n"));
    assert!(build.source.contains("struct LTDials {\n    float4 _unused;\n};\n"));
    assert_eq!(build.dials_size, 16);
}

#[test]
fn a_missing_spice_names_both_places() {
    let dir = repo().join("examples/specks");
    let view = LookView::from_json(&read_json(&dir.join("look.json"))).unwrap();
    let output = metal_output("outputs/metal/look.metal", &["grain"]);
    let error = MetalSource::build(&view, &output, &dir, Some(&spices_dir())).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "No spice \"grain\": looked for {} or {}.",
            dir.join("spices/metal/grain.metal").display(),
            spices_dir().join("metal/grain.metal").display()
        )
    );
    let error = MetalSource::build(&view, &output, &dir, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "No spice \"grain\": looked for {} (no spice drawer given).",
            dir.join("spices/metal/grain.metal").display()
        )
    );
}

#[test]
fn spice_names_are_not_paths() {
    let dir = repo().join("examples/specks");
    let view = LookView::from_json(&read_json(&dir.join("look.json"))).unwrap();
    let error = MetalSource::build(&view, &metal_output("outputs/metal/look.metal", &["../hash"]), &dir, Some(&spices_dir()))
        .unwrap_err();
    assert_eq!(error.to_string(), "Spice names can't contain \"..\": \"../hash\".");
    let error = MetalSource::build(&view, &metal_output("outputs/metal/look.metal", &["/hash"]), &dir, Some(&spices_dir()))
        .unwrap_err();
    assert!(matches!(error, ShaderError::SpiceName { problem: SpiceNameProblem::Absolute, .. }), "{error}");
}

#[test]
fn the_entry_must_be_a_readable_file_inside_the_look() {
    let dir = repo().join("examples/specks");
    let view = LookView::from_json(&read_json(&dir.join("look.json"))).unwrap();
    let error = MetalSource::build(&view, &metal_output("outputs/metal/missing.metal", &[]), &dir, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("Couldn't read the Metal entry file {}.", dir.join("outputs/metal/missing.metal").display())
    );
    let error =
        MetalSource::build(&view, &metal_output("../tide/outputs/metal/look.metal", &[]), &dir, None).unwrap_err();
    assert_eq!(error.kind(), "entry_path");
}

#[test]
fn build_json_reports_the_dial_slots() {
    let dir = repo().join("examples/specks");
    let look = read_json(&dir.join("look.json"));
    let build = MetalSource::build_json(&look, "metal", &dir, Some(&spices_dir())).unwrap();
    let json = build.to_json();
    assert_eq!(json["fragment_function"], "look_main");
    assert_eq!(json["vertex_function"], "lt_vertex");
    let ids: Vec<&str> = json["dials"].as_array().unwrap().iter().map(|dial| dial["id"].as_str().unwrap()).collect();
    let expected: Vec<&str> = look["dials"].as_array().unwrap().iter().map(|dial| dial["id"].as_str().unwrap()).collect();
    assert_eq!(ids, expected);
    assert_eq!(json["dials"][1]["offset"], 16);
}

#[test]
fn every_metal_spice_compiles_in_dependency_order() {
    if !metal_available() {
        return;
    }
    // noise needs hash; paper needs hash and noise (their headers say so).
    let dir = repo().join("examples/specks");
    let view = LookView::from_json(&read_json(&dir.join("look.json"))).unwrap();
    let output =
        metal_output("outputs/metal/look.metal", &["hash", "noise", "paper", "color", "dither", "halftone", "blend"]);
    let build = MetalSource::build(&view, &output, &dir, Some(&spices_dir())).unwrap();
    assert_eq!(build.spices.len(), 7);
    metal_compile(&build.source, &LOOK_FUNCTIONS)
        .unwrap_or_else(|error| panic!("the Metal spices don't compile together:\n{error}"));
}

#[test]
fn the_metal_check_catches_broken_source_and_missing_functions() {
    if !metal_available() {
        return;
    }
    // Proof the check isn't vacuous: a type error fails, and so does a library without look_main.
    let dir = repo().join("examples/specks");
    let view = LookView::from_json(&read_json(&dir.join("look.json"))).unwrap();
    let output = view.output("metal").unwrap().clone();
    let build = MetalSource::build(&view, &output, &dir, Some(&spices_dir())).unwrap();
    let broken = format!("{}\nfloat3 broken_on_purpose() {{ return float2(0.0); }}\n", build.source);
    assert!(metal_compile(&broken, &LOOK_FUNCTIONS).is_err(), "a type error compiled");
    if matches!(common::metal_verifier(), Some(common::MetalVerifier::Runtime(_))) {
        let renamed = build.source.replace("fragment float4 look_main(", "fragment float4 look_main_renamed(");
        let error = metal_compile(&renamed, &LOOK_FUNCTIONS).unwrap_err();
        assert!(error.contains("look_main"), "{error}");
    }
}
