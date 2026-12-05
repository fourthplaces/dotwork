//! End-to-end integration tests proving Paperclip v2 across all three targets (`html`,
//! `dotwork/skin`, `dotwork/brushwork`), shared untargeted namespaces, true DNF triggers,
//! pluggable `TargetSchema` validation, cross-target mounting (`dotwork/skin` inside `html`),
//! collaborative AST mutations, `.pc` round-trip serialization, real `.dotwork` GPU bundle
//! compilation (Metal + GLSL + SPIR-V), and typed TS/Swift/Kotlin binding generation!

use std::path::{Path, PathBuf};

use dotwork_paperclip::{
    dotwork_mount_codegen, dotwork_schema_registry, lower_book, lower_book_with_paintings,
    lower_skin, prepare_virtual_skin_entries, skin_to_pc,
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

    // `:root` CSS custom properties emitted for shared theme tokens
    assert!(
        lowered.css.contains("--midnight-ink: #c9a3ea;"),
        ":root custom properties emitted:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("--midnight-cyan-ink: #a3d5ea;"),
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
    // Instance-scoped override (`._pc_inst_... ._pc_HeroCard_h2_...`) with CSS var fallback
    assert!(
        lowered.css.contains("._pc_inst_") && lowered.css.contains("var(--midnight-hot2, #ff5a93);"),
        "instance-scoped override + CSS custom property fallback:\n{}",
        lowered.css
    );

    // One-way React TSX codegen with dynamic prop bindings AND cross-target <DotworkCanvas />!
    let tsx = emit_react_tsx_with(&lowered, "./card.css", &dotwork_mount_codegen());
    assert!(tsx.contains("import { DotworkCanvas } from \"@dotwork/player/react\";"), "{tsx}");
    assert!(tsx.contains("export type BaseHeroCardProps = {"), "{tsx}");
    assert!(tsx.contains("export type HeroCardProps = BaseHeroCardProps;"), "{tsx}");
    assert!(tsx.contains("primary?: boolean;"), "{tsx}");
    assert!(tsx.contains("{props.title ?? \"Currents\"}"), "dynamic prop binding:\n{tsx}");
    assert!(tsx.contains("<DotworkCanvas") && tsx.contains("design=\"Currents\""), "cross-target mount:\n{tsx}");
    assert!(tsx.contains("\"lines\":148"), "namespaced prop `flow.lines` mapped cleanly:\n{tsx}");
    assert!(tsx.contains("\"cyanWake\":true"), "variant flag passed to mounted skin:\n{tsx}");

    // Self-contained HTML preview
    let html = emit_html_preview_with(&lowered, "HeroCard Preview", &dotwork_mount_codegen());
    assert!(html.contains("<!doctype html>"));
    assert!(html.contains("<dotwork-canvas"));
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
    let reparsed = dotwork_schema::book::BookDocument::from_json(&json).expect("BookDocument JSON roundtrip");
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
