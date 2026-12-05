//! End-to-end integration tests proving all three Paperclip targets (`html`, `dotwork/skin`,
//! `dotwork/brushwork`), shared untargeted theme imports, collaborative AST mutations,
//! `.pc` round-trip serialization, real `.dotwork` GPU bundle compilation (Metal + GLSL + SPIR-V),
//! and typed TS/Swift/Kotlin binding generation!

use std::path::{Path, PathBuf};

use dotwork_pc::{
    apply_mutation, emit_html_preview, emit_react_tsx, lower_book, lower_html_css, lower_skin,
    parse_document, serialize_document, skin_to_pc, Expr, MutationOp, PcGraph,
};

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is `libs/rust/dotwork-pc`
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn html_css_benchmark_and_react_codegen_end_to_end() {
    let card_path = repo_root().join("examples/paperclip/card.pc");
    let graph = PcGraph::load_fs(&card_path).expect("load card.pc + midnight.pc");
    assert_eq!(graph.documents.len(), 2, "should load entry + shared theme");

    let lowered = lower_html_css(&graph).expect("lower HTML/CSS");
    assert_eq!(lowered.components.len(), 1);
    assert_eq!(lowered.frames.len(), 1);

    // `@frame` extracted purely from docco comment (zero leakage into CSS)
    let frame = lowered.components[0]
        .frame
        .as_ref()
        .expect("HeroCard @frame bounds");
    assert_eq!(frame.width, 480.0);
    assert_eq!(frame.height, 240.0);
    assert!(!lowered.css.contains("@frame"));

    // CSS acceptance checks: Grid `[line-name]`, `calc(...)`, `:hover`, `@media`, spring `linear(...)`, scroll timeline
    assert!(
        lowered
            .css
            .contains("grid-template-columns: [sidebar] 140px [main] 1fr;"),
        "Grid line names preserved:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("width: calc(100% - 32px);"),
        "calc() preserved:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains(":hover"),
        ":hover trigger preserved:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (max-width: 640px)"),
        "@media trigger preserved:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("linear("),
        "PhysicalSpring compiled to CSS linear():\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("animation-timeline: scroll();"),
        "scroll blend compiled to animation-timeline:\n{}",
        lowered.css
    );
    // Explicit override `override body.heading { style { color: #ff5a93 } }` resolved via imported theme token
    assert!(
        lowered.css.contains("color: #ff5a93;"),
        "explicit ancestor override + imported token resolved:\n{}",
        lowered.css
    );

    // One-way React TSX codegen
    let tsx = emit_react_tsx(&lowered, "./card.css");
    assert!(tsx.contains("export interface HeroCardProps"));
    assert!(tsx.contains("mood?: \"calm\" | \"stirred\";"));
    assert!(tsx.contains("export function HeroCard(props: HeroCardProps)"));
    assert!(tsx.contains("{props.children}"));

    // Self-contained HTML preview
    let html = emit_html_preview(&lowered, "HeroCard Preview");
    assert!(html.contains("<!doctype html>"));
    assert!(html.contains("Currents — Paperclip"));
}

#[test]
fn currents_pc_compiles_to_real_dotwork_bundle_and_typed_bindings() {
    let pc_path = repo_root().join("examples/paperclip/currents.pc");
    let graph = PcGraph::load_fs(&pc_path).expect("load currents.pc + midnight.pc");

    // 1. Lower `.pc` -> validated canonical `dotwork.skin/v1` IR
    let skin = lower_skin(&graph, None).expect("lower currents.pc to canonical Skin");
    assert_eq!(skin.id, "currents-pc");
    assert_eq!(skin.name, "Currents (Paperclip)");
    assert_eq!(skin.params.len(), 31, "all 31 Currents WGSL params present");
    assert_eq!(skin.layers.len(), 1);
    assert_eq!(skin.layers[0].id, "water");
    assert_eq!(skin.layers[0].initial.as_deref(), Some("stirred"));
    assert_eq!(skin.states.len(), 2);
    assert_eq!(skin.scenes.len(), 2, "cyanWake & amberDusk scenes lowered");
    assert_eq!(skin.transitions.len(), 2);
    assert_eq!(skin.passes.len(), 1);
    // Shared midnight theme tokens resolved into param defaults & scene overrides
    let ink_param = skin.params.iter().find(|p| p.id == "ink").unwrap();
    assert_eq!(ink_param.default, serde_json::json!("#c9a3ea"));
    let cyan_scene = skin.scenes.iter().find(|s| s.id == "cyanWake").unwrap();
    assert_eq!(
        cyan_scene.params.get("ink"),
        Some(&serde_json::json!("#a3d5ea"))
    );

    // 2. Compile through real `dotwork-export` into a REAL `.dotwork` bundle (Metal MSL + GLSL ES 3.00 + SPIR-V)!
    let pc_dir = pc_path.parent().unwrap();
    let (virtual_skin, remapped) = dotwork_pc::prepare_virtual_skin_entries(pc_dir, &skin);
    let skin_json = serde_json::to_vec_pretty(&virtual_skin).expect("serialize skin.json");
    let virtual_skin_path = pc_dir.join("skin.json");
    let spices_dir = repo_root().join("libs/spices");

    let (packed, _report) = dotwork_export::bundle_from_skin_source_with_remix(
        pc_dir,
        &|p: &Path| {
            if p == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target = remapped.get(p).map(PathBuf::as_path).unwrap_or(p);
                std::fs::read(target).map_err(|e| dotwork_export::ExportError::Io {
                    path: target.to_path_buf(),
                    message: e.to_string(),
                })
            }
        },
        Some(&spices_dir),
        &dotwork_export::BuildOptions {
            platforms: vec![
                dotwork_schema::Platform::Web,
                dotwork_schema::Platform::Ios,
                dotwork_schema::Platform::Android,
            ],
            ..dotwork_export::BuildOptions::default()
        },
        &dotwork_export::Remix::default(),
        dotwork_export::Runners::default(),
    )
    .expect("compile lowered currents.pc Skin into real .dotwork bundle");

    assert_eq!(packed.bundle.skin.document.id, "doc-currents-pc");
    assert!(
        !packed.bundle.baked.shaders.is_empty(),
        "compiled .dotwork bundle should contain real shader target bundles (WGSL/GLSL/MSL/SPIR-V)"
    );
    let compiled = packed.bundle.baked.shaders.values().next().unwrap();
    assert!(compiled.targets.wgsl.is_some(), "WGSL compiled");
    assert!(compiled.targets.glsl_es300.is_some(), "WebGL2 GLSL ES 3.00 compiled");
    assert!(compiled.targets.metal_msl.is_some(), "Apple Metal MSL compiled");
    assert!(compiled.targets.spirv.is_some(), "Android Vulkan SPIR-V compiled");

    // 3. Emit typed TypeScript, Swift, and Kotlin consumer wrappers straight from the `.pc`-compiled bundle!
    let ts_decl = dotwork_export::typescript(&packed.bundle, "Currents").expect("TS bindings");
    let swift_decl = dotwork_export::swift(&packed.bundle, "Currents").expect("Swift bindings");
    let kt_decl = dotwork_export::kotlin(&packed.bundle, "Currents", Some("com.dotwork.currents"))
        .expect("Kotlin bindings");
    assert!(ts_decl.contains("cyanWake") && ts_decl.contains("stirred"));
    assert!(swift_decl.contains("enum") || swift_decl.contains("struct"));
    assert!(kt_decl.contains("enum") || kt_decl.contains("object") || kt_decl.contains("class"));

    // 4. Reverse round-trip: `Skin` -> `.pc` AST -> formatted `.pc` source -> re-parse -> re-lower!
    let emitted_doc = skin_to_pc(&skin);
    let emitted_src = serialize_document(&emitted_doc);
    let reparsed = parse_document(&emitted_src, "roundtrip.pc").expect("re-parse emitted .pc");
    assert_eq!(reparsed.effective_target(), "dotwork/skin");
    assert_eq!(reparsed.components[0].props.len(), 31);
}

#[test]
fn brushwork_voyage_pc_lowers_to_canonical_book_document() {
    let pc_path = repo_root().join("examples/paperclip/voyage.pc");
    let graph = PcGraph::load_fs(&pc_path).expect("load voyage.pc + midnight.pc");

    let book = lower_book(&graph, None).expect("lower voyage.pc to BookDocument");
    assert_eq!(book.name.as_deref(), Some("Night Voyage"));
    assert!(book.palette.as_ref().is_some_and(|p| p.contains_key("ink")));

    // Backplate lowered cleanly
    let backplates = book.backplates.as_ref().expect("backplates");
    assert_eq!(backplates.len(), 1);
    assert_eq!(backplates[0].id, "night-sky");
    assert_eq!(backplates[0].color.as_deref(), Some("#0a0410"));

    // Normalized cast entities by explicit `id:`
    assert!(book.entity("moon").is_some(), "PlanetSphere normalized as `moon`");
    assert!(book.entity("galaxy").is_some(), "SpiralGalaxy normalized as `galaxy`");
    assert!(book.entity("sea").is_some(), "DeepSea normalized as `sea`");
    assert!(book.entity("her").is_some(), "Her normalized as `her`");

    // DeepSea has flows + drawn arrow particle path
    let sea = book.entity("sea").unwrap();
    assert!(sea.unknown.contains_key("flows"), "DeepSea flows lowered");
    assert!(sea.unknown.contains_key("arrows"), "DeepSea arrow path lowered");

    // Her has multi-form `variant form = sitting | standing | walking` + entity Enter/Change transition
    let her = book.entity("her").unwrap();
    let forms = her.unknown.get("forms").and_then(|v| v.as_object()).unwrap();
    assert!(forms.contains_key("sitting"));
    assert!(forms.contains_key("standing"));
    assert!(forms.contains_key("walking"));
    let her_tr = her.transition.as_ref().expect("Her entity transition");
    assert!(her_tr.enter.is_some());
    assert_eq!(her_tr.change.as_ref().unwrap().kind, "River");

    // `Scene extends act1` inherited galaxy + sea and overrode `her` (with Whirl change transition) & `moon`
    assert_eq!(book.scenes.len(), 2);
    let act2 = &book.scenes[1];
    assert_eq!(act2.name.as_deref(), Some("Setting Sail"));
    assert!(act2.hold("galaxy").is_some(), "act2 inherited galaxy from act1");
    assert!(act2.hold("sea").is_some(), "act2 inherited sea from act1");
    let her_hold_2 = act2.hold("her").unwrap();
    assert_eq!(her_hold_2.at, Some([0.62, 0.69]));
    assert_eq!(
        her_hold_2.unknown.get("form"),
        Some(&serde_json::json!("standing"))
    );
    assert_eq!(
        her_hold_2
            .transition
            .as_ref()
            .unwrap()
            .change
            .as_ref()
            .unwrap()
            .kind,
        "Whirl"
    );

    // BookDocument serializes cleanly to valid JSON and round-trips through `BookDocument::from_json`
    let json = book.to_json();
    let reparsed = dotwork_schema::book::BookDocument::from_json(&json).expect("BookDocument JSON roundtrip");
    assert_eq!(reparsed.scenes.len(), 2);
}

#[test]
fn collaborative_ast_mutation_round_trips_cleanly() {
    let src = r#"
target html

token accent #c9a3ea

public component Pill {
  prop label: string = "Hello"
  render span as root {
    style {
      color: var(accent)
      padding: 4px 10px
    }
    text label
  }
}
"#;
    let mut doc = parse_document(src, "pill.pc").expect("parse pill.pc");
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetToken {
            name: "accent".to_string(),
            value: Expr::HexColor("#ff5a93".to_string()),
        }
    ));
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetElementStyleDecl {
            element_id: "root".to_string(),
            variant_combo: vec![],
            property: "border-radius".to_string(),
            value: Expr::Measurement {
                value: 999.0,
                unit: "px".to_string(),
            },
        }
    ));
    assert!(apply_mutation(
        &mut doc,
        &MutationOp::SetFrameBounds {
            target_id: "Pill".to_string(),
            x: 100.0,
            y: 80.0,
            width: 200.0,
            height: 44.0,
        }
    ));

    let formatted = serialize_document(&doc);
    assert!(formatted.contains("token accent #ff5a93"));
    assert!(formatted.contains("border-radius: 999px"));
    assert!(formatted.contains("@frame(x: 100, y: 80, width: 200, height: 44)"));

    let reparsed = parse_document(&formatted, "pill.pc").expect("re-parse mutated pill.pc");
    assert_eq!(reparsed.tokens[0].value, Expr::HexColor("#ff5a93".to_string()));
}
