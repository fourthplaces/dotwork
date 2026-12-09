//! End-to-end integration tests proving Paperclip v2 across all three targets (`html`,
//! `dotwork/skin`, `dotwork/brushwork`), shared untargeted namespaces, true DNF triggers,
//! pluggable `TargetSchema` validation, cross-target mounting (`dotwork/skin` inside `html`),
//! collaborative AST mutations, `.pc` round-trip serialization, real `.dotwork` GPU bundle
//! compilation (Metal + GLSL + SPIR-V), and typed TS/Swift/Kotlin binding generation!

use std::path::{Path, PathBuf};

use dotwork_paperclip::{
    book_theme_to_pc, book_to_pc, dotwork_mount_codegen_for_graph, dotwork_schema_registry,
    lower_book, lower_book_with_paintings, lower_skin, prepare_virtual_skin_entries,
    skin_from_module_json, skin_to_pc, skin_to_pc_with_theme,
};
use paperclip::{
    apply_mutation, parse_document, serialize_document, validate_graph, DiagnosticSeverity, Expr,
    MemoryFileLoader, MutationOp, PcGraph,
};
use paperclip_html::{emit_html_preview_with, emit_react_tsx_with, lower_html_css};

fn repo_root() -> PathBuf {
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
    let graph = PcGraph::load_fs(&card_path).expect("load card.pc + midnight.pc + currents.pc");
    assert_eq!(
        graph.documents.len(),
        5,
        "should load card.pc + midnight.pc + web-styles.pc + currents.pc + skin-palettes.pc"
    );

    // Zero schema errors on our v2 showcase files!
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    let errors: Vec<_> = diags
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    assert!(errors.is_empty(), "expected zero schema errors: {errors:?}");

    let lowered = lower_html_css(&graph).expect("lower HTML/CSS");
    assert_eq!(lowered.components.len(), 1);
    assert_eq!(lowered.frames.len(), 1);

    // `@frame` extracted purely from docco comment (zero leakage into CSS)
    let frame = lowered.components[0]
        .frame
        .as_ref()
        .expect("HeroCard @frame bounds");
    assert_eq!(frame.width, 520.0);
    assert_eq!(frame.height, 240.0);
    assert!(!lowered.css.contains("@frame"));

    // `:root` canonical CSS custom properties emitted for shared theme tokens (declaring identity, alias-independent)
    assert!(
        lowered.css.contains("--ink: #c9a3ea;"),
        ":root custom properties emitted:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("--cyan-ink: #a3d5ea;"),
        "nested namespace token emitted:\n{}",
        lowered.css
    );

    // CSS acceptance checks: Grid `[line-name]`, `calc(...)`, DNF OR+AND triggers, `@media`, spring `linear(...)`, scroll timeline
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
    // Mixed manual + OR-triggered combo `style variant primary + hovered, stirred`:
    // MUST preserve `.v-primary` on BOTH `:hover` AND `:focus-visible`, AND emit `.v-stirred`!
    assert!(
        lowered.css.contains(".v-primary:hover") && lowered.css.contains(".v-primary:focus-visible"),
        "mixed manual + OR DNF trigger compiled cleanly:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains(".v-stirred"),
        "OR branch `stirred` preserved:\n{}",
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
    // Instance-scoped override (`._pc_inst_... ._pc_HeroCard_h2_...`) with canonical CSS var fallback
    assert!(
        lowered.css.contains("._pc_inst_") && lowered.css.contains("var(--hot2, #ff5a93);"),
        "instance-scoped override + CSS custom property fallback:\n{}",
        lowered.css
    );

    // One-way React TSX codegen with dynamic prop bindings AND real @dotwork/player <DotworkCanvas />!
    let mc = dotwork_mount_codegen_for_graph(&graph);
    let tsx = emit_react_tsx_with(&lowered, "./card.css", &mc);
    assert!(tsx.contains("import { DotworkCanvas } from \"@dotwork/player/react\";"), "{tsx}");
    assert!(tsx.contains("new URL(\"./currents.dotwork\", import.meta.url).href"), "Vite-safe bundle URL:\n{tsx}");
    assert!(tsx.contains("export type BaseHeroCardProps = {"), "{tsx}");
    assert!(tsx.contains("export type HeroCardProps = BaseHeroCardProps;"), "{tsx}");
    assert!(tsx.contains("primary?: boolean;"), "{tsx}");
    assert!(tsx.contains("{props.title ?? \"Currents\"}"), "dynamic prop binding:\n{tsx}");
    assert!(tsx.contains("<DotworkCanvas") && tsx.contains("src={_mount_src_"), "cross-target mount:\n{tsx}");
    assert!(tsx.contains("\"lines\": 148"), "namespaced prop `flow.lines` mapped cleanly via child MountInterface:\n{tsx}");
    assert!(tsx.contains("\"ink\": \"var(--hot2)\""), "token-bound role prop emits live CSS var:\n{tsx}");
    assert!(tsx.contains("scene=\"cyanWake\""), "pinned scene variant mapped cleanly:\n{tsx}");

    // Self-contained HTML preview
    let html = emit_html_preview_with(&lowered, "HeroCard Preview", &mc);
    assert!(html.contains("<!doctype html>"));
    assert!(html.contains("<dotwork-canvas"));
    assert!(html.contains("src=\"./currents.dotwork\""));
    assert!(html.contains("roles=\"ink:var(--hot2)\""));
    assert!(html.contains("Currents — Paperclip"));
}

#[test]
fn currents_pc_compiles_to_real_dotwork_bundle_and_typed_bindings() {
    let pc_path = repo_root().join("examples/paperclip/currents.pc");
    let graph = PcGraph::load_fs(&pc_path).expect("load currents.pc + midnight.pc");

    let diags = validate_graph(&graph, &dotwork_schema_registry());
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "currents.pc schema diagnostics: {diags:?}"
    );

    // 1. Lower v2 `.pc` (with `namespace`, inferred types, `range: a..b`, pure Paperclip `variant`) -> canonical Skin
    let skin = lower_skin(&graph, None).expect("lower currents.pc to canonical Skin");
    assert_eq!(skin.id, "currents-pc");
    assert_eq!(skin.name, "Currents (Paperclip)");
    assert_eq!(skin.params.len(), 31, "all 31 Currents WGSL params present");
    assert_eq!(skin.layers.len(), 1);
    assert_eq!(skin.states.len(), 2);
    assert_eq!(skin.scenes.len(), 2, "cyanWake & amberDusk scenes lowered");
    assert_eq!(skin.transitions.len(), 2);
    assert_eq!(skin.passes.len(), 1);

    // Verify `namespace camera` -> group `"Camera"` and `bind: "ballX"` -> param id `"ballX"`
    let tilt_param = skin.params.iter().find(|p| p.id == "tilt").unwrap();
    assert_eq!(tilt_param.group.as_deref(), Some("Camera"));
    assert_eq!(tilt_param.min, Some(25.0));
    assert_eq!(tilt_param.max, Some(80.0));
    let ball_x = skin.params.iter().find(|p| p.id == "ballX").unwrap();
    assert_eq!(ball_x.group.as_deref(), Some("Ball"));

    // Shared nested namespace tokens resolved into param defaults & scene overrides
    let ink_param = skin.params.iter().find(|p| p.id == "ink").unwrap();
    assert_eq!(ink_param.default, serde_json::json!("#c9a3ea"));
    let cyan_scene = skin.scenes.iter().find(|s| s.id == "cyanWake").unwrap();
    assert_eq!(
        cyan_scene.params.get("ink"),
        Some(&serde_json::json!("#a3d5ea"))
    );
    assert_eq!(
        cyan_scene.params.get("lines"),
        Some(&serde_json::json!(132))
    );

    // 2. Compile through real `dotwork-export` into a REAL `.dotwork` bundle (Metal MSL + GLSL ES 3.00 + SPIR-V)!
    let pc_dir = pc_path.parent().unwrap();
    let (virtual_skin, remapped) = prepare_virtual_skin_entries(pc_dir, &skin);
    let skin_json = serde_json::to_vec_pretty(&virtual_skin).expect("serialize skin.json");
    let virtual_skin_path = pc_dir.join("skin.json");
    let spices_dir = repo_root().join("libs/spices");

    let (packed, _report) = dotwork_compiler::export::bundle_from_skin_source_with_remix(
        pc_dir,
        &|p: &Path| {
            if p == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target = remapped.get(p).map(PathBuf::as_path).unwrap_or(p);
                std::fs::read(target).map_err(|e| dotwork_compiler::export::ExportError::Io {
                    path: target.to_path_buf(),
                    message: e.to_string(),
                })
            }
        },
        Some(&spices_dir),
        &dotwork_compiler::export::BuildOptions {
            platforms: vec![
                dotwork_runtime::schema::Platform::Web,
                dotwork_runtime::schema::Platform::Ios,
                dotwork_runtime::schema::Platform::Android,
            ],
            ..dotwork_compiler::export::BuildOptions::default()
        },
        &dotwork_compiler::export::Remix::default(),
        dotwork_compiler::export::Runners::default(),
    )
    .expect("compile lowered currents.pc Skin into real .dotwork bundle");

    assert_eq!(packed.bundle.skin.document.id, "doc-currents-pc");
    let compiled = packed.bundle.baked.shaders.values().next().unwrap();
    assert!(compiled.targets.wgsl.is_some(), "WGSL compiled");
    assert!(compiled.targets.glsl_es300.is_some(), "WebGL2 GLSL ES 3.00 compiled");
    assert!(compiled.targets.metal_msl.is_some(), "Apple Metal MSL compiled");
    assert!(compiled.targets.spirv.is_some(), "Android Vulkan SPIR-V compiled");

    // 3. Emit typed TypeScript, Swift, and Kotlin consumer wrappers straight from the `.pc`-compiled bundle!
    let ts_decl = dotwork_compiler::export::typescript(&packed.bundle, "Currents").expect("TS bindings");
    let swift_decl = dotwork_compiler::export::swift(&packed.bundle, "Currents").expect("Swift bindings");
    let kt_decl = dotwork_compiler::export::kotlin(&packed.bundle, "Currents", Some("com.dotwork.currents"))
        .expect("Kotlin bindings");
    assert!(ts_decl.contains("cyanWake") && ts_decl.contains("calm"));
    assert!(swift_decl.contains("enum") || swift_decl.contains("struct"));
    assert!(kt_decl.contains("enum") || kt_decl.contains("object") || kt_decl.contains("class"));

    // 4. Reverse round-trip: `Skin` -> v2 `.pc` AST (grouped `namespace` blocks!) -> formatted `.pc` -> re-parse!
    let emitted_doc = skin_to_pc(&skin);
    let emitted_src = serialize_document(&emitted_doc);
    assert!(emitted_src.contains("namespace camera {"), "{emitted_src}");
    assert!(emitted_src.contains("range: 25..80"), "{emitted_src}");
    assert!(emitted_src.contains("Pass main("), "{emitted_src}");
    let reparsed = parse_document(&emitted_src, "roundtrip.pc").expect("re-parse emitted .pc");
    assert_eq!(reparsed.effective_target(), "dotwork/skin");
    assert_eq!(reparsed.components[0].all_props().len(), 31);
}

#[test]
fn brushwork_voyage_pc_lowers_to_canonical_book_document() {
    let pc_path = repo_root().join("examples/paperclip/voyage.pc");
    let graph = PcGraph::load_fs(&pc_path).expect("load voyage.pc + midnight.pc");

    let diags = validate_graph(&graph, &dotwork_schema_registry());
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "voyage.pc schema diagnostics: {diags:?}"
    );

    let book = lower_book(&graph, None).expect("lower voyage.pc to BookDocument");
    assert_eq!(book.name.as_deref(), Some("Night Voyage"));
    assert!(book.palette.as_ref().is_some_and(|p| p.contains_key("ink")));

    // Backplate named via classic Paperclip `Backplate nightSky(...)`
    let backplates = book.backplates.as_ref().expect("backplates");
    assert_eq!(backplates.len(), 1);
    assert_eq!(backplates[0].id, "nightSky");
    assert_eq!(backplates[0].color.as_deref(), Some("#0a0410"));

    // Normalized cast entities by classic `Tag name(...)`
    assert!(book.entity("moon").is_some(), "PlanetSphere normalized as `moon`");
    assert!(book.entity("galaxy").is_some(), "SpiralGalaxy normalized as `galaxy`");
    assert!(book.entity("sea").is_some(), "DeepSea normalized as `sea`");
    assert!(book.entity("her").is_some(), "Her normalized as `her`");

    let sea = book.entity("sea").unwrap();
    assert!(sea.unknown.contains_key("flows"), "DeepSea flows lowered");
    assert!(sea.unknown.contains_key("arrows"), "DeepSea arrow path lowered");

    // Her has classic boolean variants `standing` and `walking` lowered to `forms`
    let her = book.entity("her").unwrap();
    let forms = her.unknown.get("forms").and_then(|v| v.as_object()).unwrap();
    assert!(forms.contains_key("standing"));
    assert!(forms.contains_key("walking"));
    let her_tr = her.transition.as_ref().expect("Her entity transition");
    assert!(her_tr.enter.is_some());
    assert_eq!(her_tr.change.as_ref().unwrap().kind, "River");

    // `Scene act2 extends act1` inherited galaxy + sea and flipped `Her her(standing: true, ...)`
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

    let json = book.to_json();
    let reparsed = dotwork_runtime::schema::book::BookDocument::from_json(&json).expect("BookDocument JSON roundtrip");
    assert_eq!(reparsed.scenes.len(), 2);
}

#[test]
fn dnf_style_variants_target_schema_and_painting_assets_end_to_end() {
    // 1. DNF `style variant a + b, c + d, e` + `@container` + ancestor `.dark &`
    let html_src = r#"
target html
public trigger dark { ".dark &" }
public trigger wide { "@container (min-width: 400px)" }
public trigger interact {
  ":hover"
  ":focus-visible"
}
public component Chip {
  variant active
  variant dark trigger { dark }
  variant wide trigger { wide }
  variant interact trigger { interact }
  render div root {
    style variant active + interact, dark + wide {
      color: #ff5a93
    }
  }
}
"#;
    let mem = MemoryFileLoader::default().with_file("chip.pc", html_src);
    let g = PcGraph::load("chip.pc", &mem).expect("load chip.pc");
    let out = lower_html_css(&g).expect("lower chip.pc");
    assert!(out.css.contains(".v-active:hover"), "{}", out.css);
    assert!(out.css.contains(".v-active:focus-visible"), "{}", out.css);
    assert!(out.css.contains("@container (min-width: 400px)"), "{}", out.css);
    assert!(out.css.contains(".dark ._pc_Chip_div_"), "{}", out.css);

    // 2. TargetSchema catches invalid Brushwork Flow arg (`across` on `Flow`) at compile time!
    let bad_brushwork = r#"
target dotwork/brushwork
public component BadWave {
  render Entity(kind: "painting") {
    Flow(kind: "wave", across: 0.5)
  }
}
"#;
    let mem_bad = MemoryFileLoader::default().with_file("bad.pc", bad_brushwork);
    let g_bad = PcGraph::load("bad.pc", &mem_bad).expect("parse bad.pc");
    let diags = validate_graph(&g_bad, &dotwork_schema_registry());
    assert!(
        diags
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error && d.code == "pc.invalid_arg"),
        "expected pc.invalid_arg for Flow(across: 0.5): {diags:?}"
    );

    // 3. Brushwork `asset("sources/boat.png", layer: "subject")` + `omit moon` + paintings round-trip
    let asset_pc = r#"
target dotwork/brushwork
public component BoatHero {
  render Entity(kind: "painting", painting: asset("sources/boat.png", layer: "subject")) {
    Flow(kind: "wave", duration: 8.5, far: 0.008)
  }
}
public component Story {
  render Book(name: "Boat Study") {
    Scene act1(name: "Harbor") {
      BoatHero boat(at: [0, 0], size: 0.9)
      BoatHero moon(at: [0.3, -0.3], size: 0.2)
    }
    Scene act2 extends act1(name: "Open Sea") {
      omit moon
    }
  }
}
"#;
    let mem_asset = MemoryFileLoader::default().with_file("story.pc", asset_pc);
    let g_asset = PcGraph::load("story.pc", &mem_asset).expect("parse story.pc");
    let mut paintings = serde_json::Map::new();
    paintings.insert(
        "src.boat.subject".to_string(),
        serde_json::json!({ "picture": "boat.subject", "painted": 1200 }),
    );
    let book = lower_book_with_paintings(&g_asset, None, &paintings).expect("lower with paintings");
    let boat = book.entity("boat").expect("boat entity");
    assert_eq!(
        boat.unknown.get("painting"),
        Some(&serde_json::json!("src.boat.subject"))
    );
    assert!(book.unknown.contains_key("paintings"));
    assert!(book.scenes[0].hold("moon").is_some());
    assert!(book.scenes[1].hold("moon").is_none(), "`omit moon` removed moon from act2");
}

#[test]
fn collaborative_ast_mutation_round_trips_cleanly() {
    let src = r#"
target html

token accent = #c9a3ea

public component Pill {
  prop label = "Hello"
  render span root {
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
    assert!(formatted.contains("token accent = #ff5a93"), "{formatted}");
    assert!(formatted.contains("border-radius: 999px"), "{formatted}");
    assert!(formatted.contains("@frame(x: 100, y: 80, width: 200, height: 44)"), "{formatted}");

    let reparsed = parse_document(&formatted, "pill.pc").expect("re-parse mutated pill.pc");
    assert_eq!(reparsed.tokens[0].value, Expr::HexColor("#ff5a93".to_string()));
}

#[test]
fn brushwork_bones_and_joints_lower_to_swing_chains() {
    let src = r#"
target dotwork/brushwork

public component BlueMorpho {
  variant hover
  variant perched

  render Entity(kind: "painting", painting: asset("sources/butterfly.png", layer: "subject"), dots: 5200) {
    style {
      stroke: 0.34
    }
    Bone(part: "left_wing", about: [-0.04, 0], hinge: [0, 1], angle: 0.68, duration: 0.95, power: 0.28, answers: 0.032) {
      Joint(about: [-0.26, -0.02], angle: 0.32, set: 0.08, late: 0.14, soft: 0.12)
    }
    Bone(part: "right_wing", about: [0.04, 0], hinge: [0, 1], angle: -0.68, duration: 0.95, power: 0.28) {
      Joint(about: [0.26, -0.02], angle: -0.32, set: -0.08, late: 0.14, soft: 0.12)
    }
    Flow(kind: "wander", duration: 6.5, far: 0.0025)
  }
}

public component ButterflyBook {
  render Book(name: "Blue Morpho") {
    Scene act1(name: "Hover") {
      BlueMorpho butterfly(hover: true, at: [0, 0], size: 0.86)
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("butterfly.pc", src);
    let graph = PcGraph::load("butterfly.pc", &loader).expect("load butterfly.pc");
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "butterfly.pc schema diagnostics: {diags:?}"
    );

    let book = lower_book(&graph, None).expect("lower butterfly.pc to BookDocument");
    let bf = book.entity("butterfly").expect("butterfly entity");
    let swings = bf
        .unknown
        .get("swing")
        .and_then(|v| v.as_array())
        .expect("swing array lowered from Bone elements");
    assert_eq!(swings.len(), 2);
    assert_eq!(swings[0]["part"], "left_wing");
    assert_eq!(swings[0]["hinge"], serde_json::json!([0, 1]));
    assert_eq!(swings[0]["duration"], 0.95);
    let joints = swings[0]["joints"]
        .as_array()
        .expect("nested Joint lowered into joints array");
    assert_eq!(joints.len(), 1);
    assert_eq!(joints[0]["late"], 0.14);
    assert_eq!(joints[0]["soft"], 0.12);
    assert_eq!(swings[1]["part"], "right_wing");
}

#[test]
fn html_css_kitchen_sink_platform_agnostic_dsl() {
    let theme_pc = r#"
target any

public namespace palette {
  token ink  = #c9a3ea
  token hot2 = #ff5a93
  token gap  = #0a0410
}
"#;
    let card_pc = r#"
target html

import "./theme.pc" as theme

token accent = #4fd1c5

public component KitchenSinkCard {
  variant primary
  variant hovered trigger { ":hover" }

  render article {
    style {
      display: "grid"
      gridTemplateColumns: [140px, 1fr]
      alignItems: "center"
      color: theme.palette.ink
      background: linearGradient(135deg, theme.palette.gap, accent)
      padding: { x: 20px, y: 12px }
      margin: { top: 4px, right: 8px, bottom: 12px, left: 16px }
      radius: 12px
      border: { width: 1px, style: "solid", color: theme.palette.hot2 }
      shadow: [
        { x: 0, y: 2px, blur: 6px, color: #00000022 },
        { x: 0, y: 12px, blur: 32px, color: #00000044, inset: true }
      ]
      font: { family: "Inter", size: 15px, weight: 600, lineHeight: 1.4, letterSpacing: 0.02em }
      transform: { x: 4px, y: -2px, scale: 1.02, rotate: -1deg }
      width: calc(100% - 32px)
    }
    style variant primary + hovered {
      border: { width: 2px, style: "dashed", color: accent }
    }
    text "Kitchen Sink"
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("theme.pc", theme_pc)
        .with_file("card.pc", card_pc);
    let graph = PcGraph::load("card.pc", &loader).expect("load kitchen sink");
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "unexpected kitchen sink diagnostics: {diags:?}"
    );

    let out = lower_html_css(&graph).expect("lower kitchen sink HTML/CSS");
    let css = &out.css;
    assert!(css.contains("--palette-ink: #c9a3ea;"), "{css}");
    assert!(css.contains("--accent: #4fd1c5;"), "{css}");
    assert!(css.contains("display: grid;"), "{css}");
    assert!(css.contains("grid-template-columns: 140px 1fr;"), "{css}");
    assert!(css.contains("align-items: center;"), "{css}");
    assert!(css.contains("color: var(--palette-ink, #c9a3ea);"), "{css}");
    assert!(
        css.contains("background: linear-gradient(135deg, var(--palette-gap, #0a0410), var(--accent, #4fd1c5));"),
        "{css}"
    );
    assert!(css.contains("padding: 12px 20px;"), "{css}");
    assert!(css.contains("margin: 4px 8px 12px 16px;"), "{css}");
    assert!(css.contains("border-radius: 12px;"), "{css}");
    assert!(
        css.contains("border: 1px solid var(--palette-hot2, #ff5a93);"),
        "{css}"
    );
    assert!(
        css.contains("box-shadow: 0 2px 6px #00000022, inset 0 12px 32px #00000044;"),
        "{css}"
    );
    assert!(css.contains("font-family: \"Inter\";"), "{css}");
    assert!(css.contains("font-size: 15px;"), "{css}");
    assert!(css.contains("font-weight: 600;"), "{css}");
    assert!(css.contains("line-height: 1.4;"), "{css}");
    assert!(css.contains("letter-spacing: 0.02em;"), "{css}");
    assert!(
        css.contains("transform: translate(4px, -2px) scale(1.02) rotate(-1deg);"),
        "{css}"
    );
    assert!(css.contains("width: calc(100% - 32px);"), "{css}");
    assert!(
        css.contains("border: 2px dashed var(--accent, #4fd1c5);"),
        "{css}"
    );
}

#[test]
fn brushwork_kitchen_sink_book_to_pc_lossless_roundtrip() {
    let original_json = serde_json::json!({
        "title": "3D Maple & Gull Study",
        "change": "wind",
        "changes": {
            "wind": {
                "duration": 4.5,
                "river": "chance",
                "keeps": 1,
                "shows": 0.04,
                "drift": 0.3,
                "paces": { "least": 0.3, "most": 0.7, "far": 2.2, "uneven": 0.3, "gusts": 0.5 }
            },
            "morph": {
                "duration": 2.4,
                "river": "straight",
                "keeps": 0,
                "shows": 1,
                "drift": 0.1
            }
        },
        "entities": {
            "sky": {
                "label": "the sky",
                "density": 0.45,
                "forms": {
                    "night": {
                        "painting": "starry.sky",
                        "arrows": [
                            { "speed": 0.0042, "reach": 0.05, "swirl": { "at": [-0.11, -0.1275], "size": 0.2, "turns": 1.75 } }
                        ]
                    }
                }
            },
            "maple": {
                "density": 3.2,
                "forms": {
                    "is": {
                        "painting": { "shape": "maple", "dots": 90000 },
                        "stroke": 0.6,
                        "only": "leaves",
                        "spin": { "duration": 150 },
                        "flows": [
                            { "kind": "twist", "angle": 0.05, "duration": 7, "waves": 0.4 },
                            { "kind": "wander", "far": 0.005, "duration": 2.4, "grain": 6, "loose": 0.6 }
                        ]
                    }
                }
            },
            "her": {
                "label": "the bird",
                "dots": 4200,
                "forms": {
                    "lifting": {
                        "painting": "bird.lifting",
                        "swing": [
                            { "part": "wing", "about": [0, 0.225], "angle": 0.08, "duration": 1.6, "joints": [{ "about": [-0.2, 0], "angle": 0.2 }] }
                        ]
                    },
                    "gliding": {
                        "painting": "bird.gliding",
                        "density": 1.1,
                        "flows": [
                            { "kind": "wave", "far": 0.015, "duration": 2.8, "moves": "upright" }
                        ],
                        "swing": [
                            { "part": "wing", "about": [0, 0.225], "angle": 0.03, "duration": 3.2 }
                        ]
                    }
                }
            }
        },
        "scenes": [
            {
                "name": "3D Maple",
                "holds": {
                    "sky": { "as": "night", "at": [0, -0.125], "size": 1.35, "depth": 0.58 },
                    "maple": { "at": [0, -0.07], "size": 0.8, "turn": { "axis": "across", "angle": -0.16 } },
                    "her": { "as": "lifting", "at": [0.21, -0.18], "size": 0.12, "depth": 0.4 },
                    "her_twin": { "of": "her", "as": "gliding", "at": [-0.24, -0.22], "size": 0.09, "depth": 0.5 }
                }
            },
            {
                "name": "Open Water",
                "change": "morph",
                "holds": {
                    "sky": { "as": "night", "at": [0, -0.125], "size": 1.35 },
                    "her": { "as": "gliding", "at": [0.05, -0.24], "size": 0.1 }
                }
            }
        ],
        "paintings": {
            "starry.sky": { "palette": ["#0f396c", "#dfb624"], "x": [0.1], "y": [0.2], "c": [0] },
            "bird.lifting": { "palette": ["#f6f1e6", "#1d2230"], "x": [0.3], "y": [0.4], "c": [0] },
            "bird.gliding": { "palette": ["#f6f1e6", "#1d2230"], "x": [0.5], "y": [0.6], "c": [1] }
        }
    });

    let orig_book = dotwork_runtime::schema::book::BookDocument::from_json(&original_json.to_string())
        .expect("parse original book");
    let theme_pc = serialize_document(&book_theme_to_pc(&orig_book));
    let bw_pc = serialize_document(&book_to_pc(&orig_book));

    // Must be clean, idiomatic Paperclip: zero `variant is`, zero `form:`, typed `motion.wind`, typed `asset(...)`
    assert!(!bw_pc.contains("variant is"), "must not leak dummy `variant is`:\n{bw_pc}");
    assert!(!bw_pc.contains("form:"), "must not leak `form:` arg:\n{bw_pc}");
    assert!(bw_pc.contains("change: motion.wind"), "typed transition ref:\n{bw_pc}");
    assert!(bw_pc.contains("change: motion.morph"), "typed scene transition ref:\n{bw_pc}");
    assert!(bw_pc.contains("asset(\"paintings/starry.sky.json\")"), "typed asset ref:\n{bw_pc}");
    assert!(bw_pc.contains("gliding: true"), "typed boolean variant flag:\n{bw_pc}");

    let loader = MemoryFileLoader::default()
        .with_file("theme.pc", &theme_pc)
        .with_file("brushwork.pc", &bw_pc);
    let graph = PcGraph::load("brushwork.pc", &loader).expect("reparse generated brushwork.pc");
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "generated brushwork.pc schema errors: {diags:?}\n{bw_pc}"
    );

    let paintings = orig_book
        .unknown
        .get("paintings")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let lowered = lower_book_with_paintings(&graph, None, &paintings).expect("lower roundtrip book");

    // 1-to-1 structural assertions
    assert_eq!(lowered.unknown.get("title"), Some(&serde_json::json!("3D Maple & Gull Study")));
    assert_eq!(lowered.unknown.get("change"), Some(&serde_json::json!("wind")));
    assert_eq!(
        lowered.unknown["changes"]["wind"]["paces"]["gusts"],
        serde_json::json!(0.5)
    );
    assert_eq!(
        lowered.unknown["changes"]["morph"]["river"],
        serde_json::json!("straight")
    );

    let maple = lowered.entity("maple").expect("maple entity");
    assert_eq!(maple.unknown["density"], serde_json::json!(3.2));
    let maple_form = &maple.unknown["forms"]["main"];
    assert_eq!(maple_form["painting"], serde_json::json!({ "shape": "maple", "dots": 90000 }));
    assert_eq!(maple_form["stroke"], serde_json::json!(0.6));
    assert_eq!(maple_form["only"], serde_json::json!("leaves"));
    assert_eq!(maple_form["spin"], serde_json::json!({ "duration": 150 }));
    assert_eq!(maple_form["flows"].as_array().unwrap().len(), 2);
    assert_eq!(maple_form["flows"][1]["grain"], serde_json::json!(6));

    let sky = lowered.entity("sky").expect("sky entity");
    assert_eq!(sky.unknown["forms"]["main"]["painting"], serde_json::json!("starry.sky"));
    assert_eq!(
        sky.unknown["forms"]["main"]["arrows"][0]["swirl"]["turns"],
        serde_json::json!(1.75)
    );

    let her = lowered.entity("her").expect("her entity");
    assert_eq!(her.unknown["forms"]["main"]["painting"], serde_json::json!("bird.lifting"));
    assert_eq!(her.unknown["forms"]["main"]["swing"][0]["joints"][0]["angle"], serde_json::json!(0.2));
    assert_eq!(her.unknown["forms"]["gliding"]["painting"], serde_json::json!("bird.gliding"));
    assert_eq!(her.unknown["forms"]["gliding"]["density"], serde_json::json!(1.1));
    assert_eq!(her.unknown["forms"]["gliding"]["flows"][0]["moves"], serde_json::json!("upright"));
    assert_eq!(her.unknown["forms"]["gliding"]["swing"][0]["angle"], serde_json::json!(0.03));

    // Shared cast `of: "her"` preserved cleanly!
    let twin_hold = lowered.scenes[0].hold("her_twin").expect("her_twin hold");
    assert_eq!(twin_hold.unknown.get("of"), Some(&serde_json::json!("her")));
    assert_eq!(twin_hold.unknown.get("as"), Some(&serde_json::json!("gliding")));
    assert_eq!(lowered.scenes[1].unknown.get("change"), Some(&serde_json::json!("morph")));
    assert_eq!(lowered.entities.0.len(), 3, "must not duplicate `her` entity for `her_twin`");
}

#[test]
fn skin_starters_canonical_roundtrip_one_to_one() {
    let modules_root = repo_root().join("libs/render-host/assets/modules");
    let shader_starters = [
        "currents-wgsl",
        "omono-icon-wgsl",
        "screen-wgsl",
        "specks-wgsl",
        "tide-wgsl",
        "riso-print",
        "pop",
    ];

    for mod_id in shader_starters {
        let dir = modules_root.join(mod_id);
        let skin_json_path = dir.join("skin.json");
        let orig_skin: dotwork_runtime::core::skin::Skin = if skin_json_path.exists() {
            let raw = std::fs::read_to_string(&skin_json_path).expect("read skin.json");
            serde_json::from_str(&raw).expect("parse skin.json")
        } else {
            let raw = std::fs::read_to_string(dir.join("module.json")).expect("read module.json");
            let val: serde_json::Value = serde_json::from_str(&raw).expect("parse module.json");
            let compiled_wgsl = repo_root()
                .join("libs/render-host/assets/compiled")
                .join(mod_id)
                .join("shader.wgsl");
            let entry_override = compiled_wgsl
                .exists()
                .then(|| format!("../../compiled/{mod_id}/shader.wgsl"));
            skin_from_module_json(&val, entry_override.as_deref())
                .unwrap_or_else(|e| panic!("skin_from_module_json({mod_id}): {e}"))
        };

        let (theme_doc, skin_doc) = skin_to_pc_with_theme(&orig_skin);
        let theme_src = serialize_document(&theme_doc);
        let skin_src = serialize_document(&skin_doc);

        assert!(
            !skin_src.contains("var("),
            "starter {mod_id} should use bare symbol refs, not `var(...)`:\n{skin_src}"
        );

        let loader = MemoryFileLoader::default()
            .with_file("theme.pc", &theme_src)
            .with_file("skin.pc", &skin_src);
        let graph = PcGraph::load("skin.pc", &loader)
            .unwrap_or_else(|e| panic!("parse {mod_id} skin.pc: {e}\n{skin_src}"));
        let diags = validate_graph(&graph, &dotwork_schema_registry());
        assert!(
            diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
            "{mod_id} skin.pc diagnostics: {diags:?}\n{skin_src}"
        );

        let lowered = lower_skin(&graph, None)
            .unwrap_or_else(|e| panic!("lower {mod_id} skin.pc: {e}\n{skin_src}"));

        assert_eq!(lowered.id, orig_skin.id, "{mod_id} id");
        assert_eq!(lowered.params.len(), orig_skin.params.len(), "{mod_id} param count");
        assert_eq!(lowered.slots.len(), orig_skin.slots.len(), "{mod_id} slot count");
        assert_eq!(lowered.passes.len(), orig_skin.passes.len(), "{mod_id} pass count");
        assert_eq!(lowered.scenes.len(), orig_skin.scenes.len(), "{mod_id} scene/preset count");
        assert_eq!(lowered.passes[0].uses, orig_skin.passes[0].uses, "{mod_id} shader uses");
        assert_eq!(lowered.passes[0].entry, orig_skin.passes[0].entry, "{mod_id} shader entry");
    }
}

#[test]
fn brushwork_live_thread_and_effect_children_roundtrip_one_to_one() {
    let orig_json = serde_json::json!({
        "title": "Floating Orbs & Golden Thread",
        "entities": {
            "orb": {
                "label": "Floating Orb",
                "dots": 1800,
                "forms": {
                    "main": {
                        "painting": { "shape": "sphere", "dots": 1800, "colours": ["#6b4f1d", "#f2ca4e", "#fff7d6"] },
                        "flows": [{ "kind": "orbit", "duration": 24, "far": 0.08 }]
                    }
                }
            },
            "golden_thread": {
                "label": "Golden Thread",
                "dots": 900,
                "brush": 0.15,
                "forms": {
                    "main": {
                        "thread": {
                            "palette": ["#c47e16", "#f9d656", "#ffffff"],
                            "width": 0.0025,
                            "speed": 0.04,
                            "shimmer": 0.55,
                            "loop": true,
                            "sparks": true
                        }
                    },
                    "surge": {
                        "thread": {
                            "palette": ["#c47e16", "#f9d656", "#ffffff"],
                            "width": 0.0025,
                            "speed": 0.12,
                            "shimmer": 0.95,
                            "loop": true,
                            "sparks": true
                        }
                    }
                }
            }
        },
        "scenes": [
            {
                "name": "Weaving",
                "holds": {
                    "orb_a": {
                        "of": "orb",
                        "at": [-0.26, -0.14],
                        "size": 0.16,
                        "depth": -0.05,
                        "effects": [{ "move": [0.12, 0.08, 0.06], "duration": 4, "returns": true }]
                    },
                    "orb_b": {
                        "of": "orb",
                        "at": [0.22, -0.10],
                        "size": 0.18,
                        "depth": 0.04,
                        "effects": [{ "move": [-0.08, 0.14, -0.05], "duration": 3.2, "returns": true }]
                    },
                    "orb_c": {
                        "of": "orb",
                        "at": [0.04, 0.22],
                        "size": 0.15,
                        "depth": 0.02,
                        "effects": [{ "move": [0.10, -0.09, 0.08], "duration": 5, "returns": true }]
                    },
                    "golden_thread": {
                        "as": "main",
                        "follows": ["orb_a", "orb_b", "orb_c"],
                        "curve": { "kind": "cubic", "loops": 1, "loopSize": 0.045, "loopGap": 0.1, "seed": 7 },
                        "depth": 0
                    }
                }
            },
            {
                "name": "Surge",
                "holds": {
                    "orb_a": { "of": "orb", "at": [-0.28, -0.12], "size": 0.17 },
                    "orb_b": { "of": "orb", "at": [0.24, -0.08], "size": 0.19 },
                    "orb_c": { "of": "orb", "at": [0.02, 0.24], "size": 0.16 },
                    "golden_thread": {
                        "as": "surge",
                        "follows": ["orb_a", "orb_b", "orb_c"],
                        "curve": { "kind": "steer", "loops": 0, "seed": 7 },
                        "depth": 0
                    }
                }
            }
        ]
    });

    let orig_book = dotwork_runtime::schema::book::BookDocument::from_json(&orig_json.to_string())
        .expect("parse thread book");
    let theme_pc = serialize_document(&book_theme_to_pc(&orig_book));
    let bw_pc = serialize_document(&book_to_pc(&orig_book));

    // Must use first-class `Thread`, `Effect(...)` children, bare `follows: [orb_a, orb_b, orb_c]`,
    // and sparse `style variant surge` overriding only speed + shimmer!
    assert!(bw_pc.contains("render Thread("), "first-class Thread element:\n{bw_pc}");
    assert!(bw_pc.contains("Effect("), "first-class Effect child element:\n{bw_pc}");
    assert!(!bw_pc.contains("effects:"), "must not emit opaque effects array arg:\n{bw_pc}");
    assert!(bw_pc.contains("follows: [orb_a, orb_b, orb_c]"), "bare sibling refs in follows:\n{bw_pc}");

    let loader = MemoryFileLoader::default()
        .with_file("theme.pc", &theme_pc)
        .with_file("brushwork.pc", &bw_pc);
    let graph = PcGraph::load("brushwork.pc", &loader).expect("reparse thread brushwork.pc");
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    assert!(
        diags.iter().all(|d| d.severity != DiagnosticSeverity::Error),
        "thread brushwork.pc schema errors: {diags:?}\n{bw_pc}"
    );

    let lowered = lower_book(&graph, None).expect("lower thread book");
    let th = lowered.entity("golden_thread").expect("golden_thread entity");
    assert_eq!(th.unknown["dots"], serde_json::json!(900));
    assert_eq!(th.unknown["brush"], serde_json::json!(0.15));
    assert_eq!(th.unknown["forms"]["main"]["thread"]["speed"], serde_json::json!(0.04));
    assert_eq!(th.unknown["forms"]["main"]["thread"]["shimmer"], serde_json::json!(0.55));
    assert_eq!(th.unknown["forms"]["surge"]["thread"]["speed"], serde_json::json!(0.12));
    assert_eq!(th.unknown["forms"]["surge"]["thread"]["shimmer"], serde_json::json!(0.95));
    // Inherited base thread properties preserved in `surge` variant!
    assert_eq!(th.unknown["forms"]["surge"]["thread"]["width"], serde_json::json!(0.0025));
    assert_eq!(th.unknown["forms"]["surge"]["thread"]["sparks"], serde_json::json!(true));

    let orb_a = lowered.scenes[0].hold("orb_a").expect("orb_a hold");
    assert_eq!(orb_a.unknown["of"], serde_json::json!("orb"));
    assert_eq!(orb_a.unknown["effects"].as_array().unwrap().len(), 1);
    assert_eq!(orb_a.unknown["effects"][0]["duration"], serde_json::json!(4));
    let gt0 = lowered.scenes[0].hold("golden_thread").expect("gt hold");
    assert_eq!(gt0.unknown["follows"], serde_json::json!(["orb_a", "orb_b", "orb_c"]));
    assert_eq!(gt0.unknown["curve"]["kind"], serde_json::json!("cubic"));
    let gt1 = lowered.scenes[1].hold("golden_thread").expect("gt surge hold");
    assert_eq!(gt1.unknown["as"], serde_json::json!("surge"));
}

#[test]
fn brushwork_parameterized_motifs_dedupe_and_emit_real_ast_source_ids() {
    let theme_pc = r#"
target any
public token coral #e8846b
public token sky #7eb4e8
public token gold #eab95a
"#;
    let book_pc = r#"
target dotwork/brushwork
import "./theme.pc" as theme

public component Orb {
  prop tint = var(theme.gold)
  prop dots = 900
  prop speed = 0.08

  render Entity(dots: var(dots)) {
    style {
      body: { shape: "ball" }
      painting: { shape: "ball", colours: shade(var(tint)), dots: var(dots) }
    }
    Flow(kind: "wander", far: var(speed))
  }
}

public component FindingLight {
  render Book(title: "Finding Light Motifs") {
    Scene s1(name: "Take Care") {
      Orb orb_coral(tint: var(theme.coral), at: [-0.3, 0.1], size: 0.09)
      Orb orb_sky(tint: var(theme.sky), speed: 0.14, at: [0.3, -0.1], size: 0.11)
      Orb orb_default(at: [0.0, 0.0], size: 0.13)
    }
    Scene s2(name: "Echo") {
      Orb orb_coral_echo(tint: var(theme.coral), at: [-0.1, 0.2], size: 0.10)
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("theme.pc", theme_pc)
        .with_file("book.pc", book_pc);
    let graph = PcGraph::load("book.pc", &loader).expect("load parameterized book");

    let lowered = dotwork_paperclip::lower_book_with_source_map(&graph, None, &serde_json::Map::new())
        .expect("lower parameterized book");
    let book = &lowered.book;

    // 4 instances across 2 scenes, but `orb_coral` and `orb_coral_echo` have identical prop values,
    // so only 3 distinct entities are emitted (orb_coral, orb_sky, canonical orb)!
    assert_eq!(book.entities.0.len(), 3, "identical prop specializations must deduplicate");

    let coral_ent = book.entity("orb_coral").expect("orb_coral specialized entity");
    // Custom prop names (`tint`, `speed`) must NEVER leak onto BookEntity (said.js rejects unknown keys!)
    assert!(!coral_ent.unknown.contains_key("tint"));
    assert!(!coral_ent.unknown.contains_key("speed"));
    assert_eq!(coral_ent.unknown["dots"], serde_json::json!(900));
    let coral_cols = coral_ent.unknown["forms"]["main"]["painting"]["colours"]
        .as_array()
        .expect("5-stop shaded palette");
    assert_eq!(coral_cols.len(), 5);
    assert_eq!(coral_cols[2], serde_json::json!("#e8846b"));

    let sky_ent = book.entity("orb_sky").expect("orb_sky specialized entity");
    assert_eq!(sky_ent.unknown["forms"]["main"]["flows"][0]["far"], serde_json::json!(0.14));

    // Scene 2's `orb_coral_echo` shares Scene 1's `orb_coral` entity via `of`!
    let echo_hold = book.scenes[1].hold("orb_coral_echo").expect("echo hold");
    assert_eq!(echo_hold.unknown.get("of"), Some(&serde_json::json!("orb_coral")));
    assert!(!echo_hold.unknown.contains_key("tint"), "prop args must not leak onto BookHold");

    // Engine compile emits real AST `source_id`s that resolve directly in `paperclip::evaluate_node_by_id`!
    let compiled = dotwork_paperclip::dotwork_engine_registry().compile(&graph).expect("compile engine output");
    assert_eq!(compiled.nodes[0].kind, "brushwork:scene");
    let coral_node = compiled
        .nodes
        .iter()
        .flat_map(|n| std::iter::once(n).chain(n.children.iter()))
        .find(|n| n.label == "orb_coral")
        .expect("orb_coral rendered node");
    assert!(coral_node.instance_id.is_some());
    let eval_node = paperclip::evaluate_node_by_id(
        &graph,
        &coral_node.source_id,
        &paperclip::EvalContext::default(),
    )
    .expect("real AST source_id must resolve in paperclip::evaluate_node_by_id");
    assert_eq!(eval_node.tag, "Orb");
    assert_eq!(eval_node.args["tint"].value, serde_json::json!("#e8846b"));
    assert_eq!(eval_node.args["tint"].token_ref.as_deref(), Some("theme.coral"));
}

#[test]
fn brushwork_and_skin_instance_overrides_lower_and_dedupe_cleanly() {
    let book_pc = r##"
target dotwork/brushwork

public component Ship {
  variant stormy

  render Form hull(dots: 300) {
    style {
      painting: { kind: "boat", colour: #336699 }
      palette: #336699
    }
    style variant stormy {
      palette: #102030
    }
    Flow wake(far: 0.12) {
      style {
        speed: 0.4
      }
    }
  }
}

public component Voyage {
  render Book {
    Scene harbour {
      Ship hero_a(at: [0.3, 0.5], size: 0.4) {
        override hull {
          variant stormy
          dots: 650
          style {
            palette: #224466
          }
        }
        override wake {
          far: 0.28
          style {
            speed: 0.9
          }
        }
      }
      Ship hero_c(at: [0.7, 0.5], size: 0.4) {
        override hull {
          dots: 420
        }
      }
    }
    Scene open_sea {
      Ship hero_b(at: [0.5, 0.5], size: 0.45) {
        override hull {
          variant stormy
          dots: 650
          style {
            palette: #224466
          }
        }
        override wake {
          far: 0.28
          style {
            speed: 0.9
          }
        }
      }
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("voyage_ov.pc", book_pc);
    let graph = PcGraph::load("voyage_ov.pc", &loader).expect("load brushwork overrides");
    let book = dotwork_paperclip::lower_book(&graph, Some("Voyage")).expect("lower book");

    let hold_a = book.scenes[0].hold("hero_a").expect("hero_a hold");
    let hold_b = book.scenes[1].hold("hero_b").expect("hero_b hold");
    let hold_c = book.scenes[0].hold("hero_c").expect("hero_c hold");

    // `override hull { variant stormy }` sets active form `as: "stormy"` on the hold!
    assert_eq!(hold_a.unknown.get("as"), Some(&serde_json::json!("stormy")));
    assert_eq!(hold_b.unknown.get("as"), Some(&serde_json::json!("stormy")));
    assert_eq!(hold_c.unknown.get("as"), Some(&serde_json::json!("main")));

    // Identical override specs across Scene 1 and Scene 2 share the exact same entity ID (`hero_a`) for smooth morphing!
    assert_eq!(
        hold_b.unknown.get("of"),
        Some(&serde_json::json!("hero_a")),
        "identical Brushwork overrides across scenes must deduplicate entity identity"
    );

    let ent_a = book.entity("hero_a").expect("hero_a specialized entity");
    assert_eq!(ent_a.unknown["dots"], serde_json::json!(650));
    assert_eq!(
        ent_a.unknown["forms"]["main"]["flows"][0]["far"],
        serde_json::json!(0.28)
    );
    assert_eq!(
        ent_a.unknown["forms"]["main"]["flows"][0]["speed"],
        serde_json::json!(0.9)
    );

    let ent_c = book.entity("hero_c").expect("hero_c specialized entity");
    assert_eq!(ent_c.unknown["dots"], serde_json::json!(420));

    // Also verify `dotwork/skin` instance overrides via `lower_skin_with_overrides`
    let skin_pc = r#"
target dotwork/skin

public component Currents {
  prop lines = 64
  variant mood = calm | storm

  render Skin root(temporal: "continuous") {
    style variant calm {
      lines: 64
    }
    style variant storm {
      lines: 180
    }
    Pass mainPass(kind: "wgsl", entry: "currents.wgsl")
  }
}

Currents() {
  override root {
    variant storm
    lines: 128
  }
  override mainPass {
    entry: "storm_currents.wgsl"
  }
}
"#;
    let skin_loader = MemoryFileLoader::default().with_file("currents_ov.pc", skin_pc);
    let skin_graph = PcGraph::load("currents_ov.pc", &skin_loader).expect("load skin overrides");
    let inst_overrides = &skin_graph.entry_doc().unwrap().frames[0].overrides;
    let skin = dotwork_paperclip::lower_skin_with_overrides(
        &skin_graph,
        Some("Currents"),
        "currents_ov.pc",
        inst_overrides,
    )
    .expect("lower skin with overrides");
    assert_eq!(skin.params[0].default, serde_json::json!(128));
    assert_eq!(skin.layers[0].initial.as_deref(), Some("storm"));
    assert_eq!(skin.passes[0].entry.as_deref(), Some("storm_currents.wgsl"));
}
