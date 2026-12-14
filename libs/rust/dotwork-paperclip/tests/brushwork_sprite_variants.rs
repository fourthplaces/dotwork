//! Brushwork sprite variants (poses) through the real pipeline: `PcGraph` load + schema
//! validation -> `lower_book_with_source_map` (with the boat-voyage sampled paintings) -> the Rust
//! `BrushworkEngine`'s rendered instances.
//!
//! Pose rules under test (no new syntax, existing compiler AST only):
//! - an omitted exclusive group (`variant look = calm | storm [default storm]`) shows the group's
//!   `initial` (explicit `default`, else the first state); boolean-only components show `main`;
//! - explicit choices (`v180: true`, `look: "calm"`, `as:` arg or inline style) and render-root
//!   `override` variants win, and must agree with each other;
//! - a `Scene extends` placement tweak (incl. nested children) that omits the pose keeps the
//!   inherited pose;
//! - simultaneous pose choices (two flags, two root override variants, several exclusive groups
//!   with none chosen, unknown states) are rejected with a diagnostic instead of "last wins".

#[path = "../examples/voyage_layers.rs"]
mod voyage_layers;

use std::path::PathBuf;

use dotwork_paperclip::LoweredBook;
use serde_json::{json, Value};
use voyage_layers::{compile_voyage, voyage_root};

// ---------------------------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------------------------

/// Compile `entry_src` as `entry.pc` in a scratch `pc/` dir next to an untouched copy of the real
/// `boat-voyage/pc/brushwork.pc` (importable as `./brushwork.pc`), with the project's paintings.
fn compile(entry_src: &str) -> Result<LoweredBook, String> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = voyage_root();
    let scratch: PathBuf =
        std::env::temp_dir().join(format!("dw-sprite-variants-{}-{n}", std::process::id()));
    let pc = scratch.join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    let ocean = std::fs::read_to_string(root.join("pc/brushwork.pc")).unwrap();
    std::fs::write(pc.join("brushwork.pc"), ocean).unwrap();
    std::fs::write(pc.join("entry.pc"), entry_src).unwrap();
    let out = compile_voyage(&root, &pc.join("entry.pc")).map(|(_, lowered)| lowered);
    let _ = std::fs::remove_dir_all(&scratch);
    out
}

fn compile_ok(entry_src: &str) -> LoweredBook {
    compile(entry_src).unwrap_or_else(|e| panic!("compile failed: {e}\n---\n{entry_src}"))
}

fn compile_err(entry_src: &str) -> String {
    match compile(entry_src) {
        Ok(l) => panic!("expected a lowering error, got book {}", l.book.to_json()),
        Err(e) => e,
    }
}

fn book_json(lowered: &LoweredBook) -> Value {
    serde_json::from_str(&lowered.book.to_json()).unwrap()
}

fn hold(lowered: &LoweredBook, scene: usize, id: &str) -> Value {
    let json = book_json(lowered);
    let h = json["scenes"][scene]["holds"][id].clone();
    assert!(h.is_object(), "scene {scene} has no hold {id}: {}", json["scenes"][scene]);
    h
}

fn pose(lowered: &LoweredBook, scene: usize, id: &str) -> Value {
    hold(lowered, scene, id)["as"].clone()
}

/// Raw instance bytes drawn for hold `id` after one runtime step at `time` in `scene`.
fn rendered(lowered: &LoweredBook, scene: usize, id: &str, time: f64) -> Vec<u8> {
    use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES as S};
    let json = book_json(lowered);
    let mut eng = BrushworkEngine::from_book_value(&json, 1 << 20).expect("runtime loads book");
    let last = lowered.book.scenes.len().saturating_sub(1).max(1);
    eng.step(time, 1.0 / 60.0, 960.0, 720.0, None, Some(scene as f64 / last as f64), false);
    let idx = eng.entity_index_of(id).unwrap_or_else(|| panic!("{id} is an instance")) as u32;
    let bytes = eng.instance_bytes();
    let out: Vec<u8> = eng
        .entity_ranges()
        .iter()
        .filter(|r| r.entity_index == idx)
        .flat_map(|r| bytes[r.first as usize * S..(r.first + r.count) as usize * S].iter().copied())
        .collect();
    assert!(!out.is_empty(), "{id} draws nothing in scene {scene}");
    out
}

/// A small sprite library over the real boat paintings plus one `Book` with `scenes`.
fn book_with(scenes: &str) -> String {
    format!(
        r#"target dotwork/brushwork

import "./brushwork.pc" as ocean

/**
 * @id("vessel")
 */
public component Craft {{
  variant look = calm | storm default storm

  render Entity hull(label: "craft") {{
    style {{
      density: 4
      painting: asset("paintings/boat.v135.json")
    }}
    style variant storm {{
      painting: asset("paintings/boat.v180.json")
    }}
  }}
}}

public component Skiff {{
  variant look = calm | storm

  render Entity hull(label: "skiff") {{
    style {{
      density: 4
      painting: asset("paintings/boat.v135.json")
    }}
    style variant storm {{
      painting: asset("paintings/boat.v180.json")
    }}
  }}
}}

public component Twin {{
  variant look = calm | storm
  variant sea = flat | rough

  render Entity(label: "twin") {{
    style {{
      density: 4
      painting: asset("paintings/boat.v135.json")
    }}
    style variant rough {{
      painting: asset("paintings/boat.v180.json")
    }}
  }}
}}

public component Show {{
  render Book(title: "Show") {{
{scenes}
  }}
}}
"#
    )
}

// ---------------------------------------------------------------------------------------------
// Exclusive groups: explicit `default` and implicit first state
// ---------------------------------------------------------------------------------------------

#[test]
fn omitted_exclusive_group_with_explicit_default_shows_that_default() {
    let implicit = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(at: [0, 0], size: 0.6)
    }"#,
    ));
    let explicit = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "storm", at: [0, 0], size: 0.6)
    }"#,
    ));
    let calm = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "calm", at: [0, 0], size: 0.6)
    }"#,
    ));

    assert_eq!(pose(&implicit, 0, "craft"), json!("storm"), "`default storm` wins over first state");
    assert_eq!(pose(&calm, 0, "craft"), json!("calm"));
    // Canonical identity: `@id("vessel")` -> shared entity via `of`; each state is a named form.
    assert_eq!(hold(&implicit, 0, "craft")["of"], json!("vessel"));
    let forms = &book_json(&implicit)["entities"]["vessel"]["forms"];
    assert_eq!(forms["storm"]["painting"], json!("boat.v180"));
    assert_eq!(forms["calm"]["painting"], json!("boat.v135"));

    // Same compiled book and same pixels as the explicit choice; different from the other state.
    assert_eq!(book_json(&implicit), book_json(&explicit));
    assert_eq!(rendered(&implicit, 0, "craft", 0.0), rendered(&explicit, 0, "craft", 0.0));
    assert_ne!(rendered(&implicit, 0, "craft", 0.0), rendered(&calm, 0, "craft", 0.0));
    // No internal marker leaks into the book.
    assert!(!implicit.book.to_json().contains("implicitPose"));
}

#[test]
fn omitted_exclusive_group_without_default_shows_first_state() {
    let implicit = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Skiff skiff(at: [0, 0], size: 0.6)
    }"#,
    ));
    let calm = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Skiff skiff(look: "calm", at: [0, 0], size: 0.6)
    }"#,
    ));
    let storm = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Skiff skiff(look: "storm", at: [0, 0], size: 0.6)
    }"#,
    ));
    assert_eq!(pose(&implicit, 0, "skiff"), json!("calm"));
    assert_eq!(pose(&storm, 0, "skiff"), json!("storm"));
    assert_eq!(book_json(&implicit), book_json(&calm));
    assert_eq!(rendered(&implicit, 0, "skiff", 0.0), rendered(&calm, 0, "skiff", 0.0));
    assert_ne!(rendered(&implicit, 0, "skiff", 0.0), rendered(&storm, 0, "skiff", 0.0));
}

/// Two holds of one canonical entity (`of: "vessel"`) keep independent poses.
#[test]
fn aliases_of_one_entity_keep_their_own_poses() {
    let lowered = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft lead(at: [-0.25, 0], size: 0.5)
      Craft wing(look: "calm", at: [0.25, 0], size: 0.5)
    }"#,
    ));
    let (lead, wing) = (hold(&lowered, 0, "lead"), hold(&lowered, 0, "wing"));
    assert_eq!(lead["of"], json!("vessel"));
    assert_eq!(wing["of"], json!("vessel"));
    assert_eq!(lead["as"], json!("storm"));
    assert_eq!(wing["as"], json!("calm"));
    let ids: Vec<String> = lowered.book.entities.iter().map(|(k, _)| k.to_string()).collect();
    assert_eq!(ids, ["vessel"], "one shared definition");
    assert!(!rendered(&lowered, 0, "lead", 0.0).is_empty());
    assert!(!rendered(&lowered, 0, "wing", 0.0).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Boolean controls and root override
// ---------------------------------------------------------------------------------------------

#[test]
fn boolean_only_component_falls_back_to_main_and_flags_select_named_forms() {
    let main = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(at: [0, 0], size: 0.6)
    }"#,
    ));
    let v180 = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(v180: true, at: [0, 0], size: 0.6)
    }"#,
    ));
    let stormy = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(stormy: true, at: [0, 0], size: 0.6)
    }"#,
    ));
    assert_eq!(pose(&main, 0, "boat"), json!("main"));
    assert_eq!(pose(&v180, 0, "boat"), json!("v180"));
    assert_eq!(pose(&stormy, 0, "boat"), json!("stormy"));

    let r_main = rendered(&main, 0, "boat", 0.0);
    assert_ne!(r_main, rendered(&v180, 0, "boat", 0.0), "v180 paints boat.v180");
    // `stormy` declares no overrides: it inherits the base painting and bones.
    assert_eq!(r_main, rendered(&stormy, 0, "boat", 0.0));
}

#[test]
fn render_root_override_selects_the_pose() {
    let lowered = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(at: [0, 0], size: 0.6) {
        override hull {
          variant calm
        }
      }
    }"#,
    ));
    assert_eq!(pose(&lowered, 0, "craft"), json!("calm"), "root override beats the group default");
    assert!(!rendered(&lowered, 0, "craft", 0.0).is_empty());

    // An explicit choice that agrees with the root override lowers; a disagreeing one is rejected.
    let agree = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "calm", at: [0, 0], size: 0.6) {
        override hull {
          variant calm
        }
      }
    }"#,
    ));
    assert_eq!(pose(&agree, 0, "craft"), json!("calm"));
    let clash = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "storm", at: [0, 0], size: 0.6) {
        override hull {
          variant calm
        }
      }
    }"#,
    ));
    assert!(clash.contains("\"storm\"") && clash.contains("\"calm\""), "{clash}");
}

// ---------------------------------------------------------------------------------------------
// Explicit `as:` (instance arg or inline style)
// ---------------------------------------------------------------------------------------------

#[test]
fn explicit_as_selects_the_pose_instead_of_main() {
    let bird = |body: &str| {
        compile_ok(&book_with(&format!(
            r#"    Scene a(name: "a") {{
      {body}
    }}"#
        )))
    };
    let flag = bird(r#"ocean.TheBird her(lifting: true, at: [0, 0], size: 0.7)"#);
    let arg = bird(r#"ocean.TheBird her(as: "lifting", at: [0, 0], size: 0.7)"#);
    let styled = bird(
        r#"ocean.TheBird her(at: [0, 0], size: 0.7) {
        style {
          as: "lifting"
        }
      }"#,
    );
    let same = bird(r#"ocean.TheBird her(as: "lifting", lifting: true, at: [0, 0], size: 0.7)"#);
    for l in [&arg, &styled, &same] {
        assert_eq!(pose(l, 0, "her"), json!("lifting"), "not dropped to `main`");
        assert_eq!(book_json(l), book_json(&flag));
    }
    assert_eq!(rendered(&arg, 0, "her", 0.3), rendered(&flag, 0, "her", 0.3));

    let clash = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBird her(as: "lifting", gliding: true)
    }"#,
    ));
    assert!(clash.contains("multiple variant poses"), "{clash}");
    assert!(clash.contains("`as: \"lifting\"`") && clash.contains("`gliding: true`"), "{clash}");
}

#[test]
fn explicit_as_conflicting_with_root_override_is_rejected() {
    let err = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(as: "storm") {
        override hull {
          variant calm
        }
      }
    }"#,
    ));
    assert!(err.contains("`override` activates \"calm\""), "{err}");
}

// ---------------------------------------------------------------------------------------------
// `Scene extends`: placement tweaks keep the inherited pose
// ---------------------------------------------------------------------------------------------

#[test]
fn scene_extends_placement_tweak_keeps_the_inherited_pose() {
    let lowered = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "calm", at: [0, 0], size: 0.6)
      ocean.TheBoat boat(v180: true, at: [-0.3, 0], size: 0.4)
      Twin twin(sea: "rough", at: [0.3, 0], size: 0.3)
    }
    Scene b extends a(name: "b") {
      Craft craft(at: [0.2, 0.1])
      ocean.TheBoat boat(size: 0.5)
      Twin twin(at: [0.35, 0])
    }
    Scene c extends b(name: "c") {
      Craft craft(look: "storm")
    }"#,
    ));
    // Scene b: pose inherited, placement merged.
    let craft_b = hold(&lowered, 1, "craft");
    assert_eq!(craft_b["as"], json!("calm"), "not reset to the `storm` default: {craft_b}");
    assert_eq!(craft_b["at"], json!([0.2, 0.1]));
    assert_eq!(craft_b["size"], json!(0.6));
    let boat_b = hold(&lowered, 1, "boat");
    assert_eq!(boat_b["as"], json!("v180"), "not reset to `main`: {boat_b}");
    assert_eq!(boat_b["size"], json!(0.5));
    // Several exclusive groups and no choice is fine when the pose is inherited.
    assert_eq!(hold(&lowered, 1, "twin")["as"], json!("rough"));
    // Scene c: an explicit choice still replaces the inherited pose.
    assert_eq!(pose(&lowered, 2, "craft"), json!("storm"));
    assert_eq!(hold(&lowered, 2, "craft")["at"], json!([0.2, 0.1]));
    assert!(!lowered.book.to_json().contains("implicitPose"));

    // Rendered: scene b's boat draws the v180 painting, like scene a.
    let a = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(v180: true, at: [-0.3, 0], size: 0.5)
    }"#,
    ));
    let main = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(at: [-0.3, 0], size: 0.5)
    }"#,
    ));
    let only_b = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(v180: true, at: [-0.3, 0], size: 0.4)
    }
    Scene b extends a(name: "b") {
      ocean.TheBoat boat(size: 0.5)
    }"#,
    ));
    assert_eq!(hold(&only_b, 1, "boat"), hold(&a, 0, "boat"));
    assert_ne!(rendered(&a, 0, "boat", 0.0), rendered(&main, 0, "boat", 0.0));
}

#[test]
fn scene_extends_placement_only_nested_child_keeps_the_inherited_pose() {
    let lowered = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "calm", at: [0, 0], size: 0.6) {
        Skiff rider(look: "storm", at: [0, 0.1], size: 0.2)
      }
    }
    Scene b extends a(name: "b") {
      Craft craft(at: [0.2, 0]) {
        Skiff rider(at: [0.05, 0.1])
      }
    }
    Scene c extends a(name: "c") {
      Craft craft(at: [0.1, 0]) {
        Skiff rider(as: "calm")
      }
    }"#,
    ));
    let craft_b = hold(&lowered, 1, "craft");
    assert_eq!(craft_b["as"], json!("calm"), "{craft_b}");
    let rider_b = &craft_b["children"]["rider"];
    assert_eq!(rider_b["as"], json!("storm"), "not reset to the `calm` first state: {rider_b}");
    assert_eq!(rider_b["at"], json!([0.05, 0.1]));
    assert_eq!(rider_b["size"], json!(0.2));
    // An explicit `as:` on the nested override replaces the inherited pose.
    assert_eq!(hold(&lowered, 2, "craft")["children"]["rider"]["as"], json!("calm"));
}

// ---------------------------------------------------------------------------------------------
// Ambiguity: predictable diagnostics instead of "last wins"
// ---------------------------------------------------------------------------------------------

#[test]
fn simultaneous_pose_choices_are_rejected() {
    let two_flags = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      ocean.TheBoat boat(v180: true, stormy: true)
    }"#,
    ));
    assert!(two_flags.contains("multiple variant poses"), "{two_flags}");
    assert!(two_flags.contains("`v180: true`") && two_flags.contains("`stormy: true`"), "{two_flags}");

    let flag_and_group = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      Twin twin(look: "storm", sea: "rough")
    }"#,
    ));
    assert!(flag_and_group.contains("multiple variant poses"), "{flag_and_group}");

    let two_overrides = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(at: [0, 0]) {
        override hull {
          variant calm
          variant storm
        }
      }
    }"#,
    ));
    assert!(two_overrides.contains("via `override`"), "{two_overrides}");

    let unchosen = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      Twin twin(at: [0, 0])
    }"#,
    ));
    assert!(unchosen.contains("several exclusive variant groups"), "{unchosen}");
    assert!(unchosen.contains("`look`") && unchosen.contains("`sea`"), "{unchosen}");

    // One explicit choice on a multi-group component is a single form and lowers.
    let one = compile_ok(&book_with(
        r#"    Scene a(name: "a") {
      Twin twin(sea: "rough")
    }"#,
    ));
    assert_eq!(pose(&one, 0, "twin"), json!("rough"));
}

#[test]
fn unknown_exclusive_state_is_rejected() {
    let err = compile_err(&book_with(
        r#"    Scene a(name: "a") {
      Craft craft(look: "foggy")
    }"#,
    ));
    // Schema validation (`pc.invalid_variant_value`) or the lowerer rejects it.
    assert!(
        err.contains("pc.invalid_variant_value") || err.contains("foggy"),
        "{err}"
    );
}

// ---------------------------------------------------------------------------------------------
// The real `examples/paperclip/boat-voyage/pc/brushwork.pc`
// ---------------------------------------------------------------------------------------------

fn real_example() -> LoweredBook {
    let root = voyage_root();
    compile_voyage(&root, &root.join("pc/brushwork.pc"))
        .unwrap_or_else(|e| panic!("compile brushwork.pc: {e}"))
        .1
}

fn swing(forms: &Value, form: &str) -> Vec<(String, f64)> {
    forms[form]["swing"]
        .as_array()
        .unwrap_or_else(|| panic!("{form} swing: {}", forms[form]))
        .iter()
        .map(|b| (b["part"].as_str().unwrap_or_default().to_string(), b["angle"].as_f64().unwrap()))
        .collect()
}

#[test]
fn real_example_scenes_select_the_authored_poses() {
    let lowered = real_example();
    let names: Vec<String> =
        lowered.book.scenes.iter().map(|s| s.name.clone().unwrap_or_default()).collect();
    assert_eq!(
        names,
        ["boat", "boat, near", "gull, lifting", "gull, gliding", "gull, skimming", "both"]
    );
    assert_eq!(pose(&lowered, 0, "boat"), json!("main"));
    assert_eq!(pose(&lowered, 1, "boat"), json!("v180"));
    assert_eq!(pose(&lowered, 2, "her"), json!("lifting"));
    assert_eq!(pose(&lowered, 3, "her"), json!("gliding"));
    assert_eq!(pose(&lowered, 4, "her"), json!("skimming"));
    assert_eq!(pose(&lowered, 5, "boat"), json!("main"));
    assert_eq!(pose(&lowered, 5, "her"), json!("gliding"));
    // Stable canonical keys from `@id(...)`.
    assert!(lowered.entity_source_ids.contains_key("boat"));
    assert!(lowered.entity_source_ids.contains_key("her"));
    for (scene, id) in [(0, "boat"), (1, "boat"), (2, "her"), (3, "her"), (4, "her"), (5, "boat"), (5, "her")] {
        assert!(!rendered(&lowered, scene, id, 0.0).is_empty(), "scene {scene} {id}");
    }
}

#[test]
fn real_example_named_forms_use_their_own_painting_and_bones() {
    let json = book_json(&real_example());

    let boat = &json["entities"]["boat"]["forms"];
    assert_eq!(boat["main"]["painting"], json!("boat.v135"));
    assert_eq!(boat["v180"]["painting"], json!("boat.v180"));
    assert_eq!(boat["stormy"]["painting"], json!("boat.v135"), "empty variant inherits base");
    assert!(!swing(boat, "main").is_empty(), "boat rocks");
    assert!(!swing(boat, "v180").is_empty(), "v180 rocks");

    let bird = &json["entities"]["her"]["forms"];
    assert_eq!(bird["gliding"]["painting"], json!("bird.starry"));
    assert_eq!(bird["lifting"]["painting"], json!("bird.starry"));
    assert_eq!(bird["skimming"]["painting"], json!("bird_side.starry"));
    let has = |form: &str, part: &str, angle: f64| {
        swing(bird, form).iter().any(|(p, a)| p == part && (a - angle).abs() < 1e-9)
    };
    assert!(has("gliding", "left", 0.24) && has("gliding", "right", -0.24), "{:?}", swing(bird, "gliding"));
    assert!(has("lifting", "left", 0.78) && has("lifting", "right", -0.78), "{:?}", swing(bird, "lifting"));
    assert!(has("skimming", "wing", 0.5), "{:?}", swing(bird, "skimming"));
    assert!(!has("gliding", "left", 0.78), "gliding must not carry lifting wings");
}

#[test]
fn real_example_poses_change_rendered_geometry_and_wing_motion() {
    let scene = |args: &str| {
        compile_ok(&book_with(&format!(
            r#"    Scene a(name: "a") {{
      ocean.TheBird her({args}at: [0, 0], size: 0.7)
    }}"#
        )))
    };
    let (gliding, lifting, skimming) = (scene("gliding: true, "), scene("lifting: true, "), scene("skimming: true, "));
    let boats = |args: &str| {
        compile_ok(&book_with(&format!(
            r#"    Scene a(name: "a") {{
      ocean.TheBoat boat({args}at: [0, 0], size: 0.6)
    }}"#
        )))
    };

    // Geometry: different paintings draw different dots.
    assert_ne!(rendered(&lifting, 0, "her", 0.0), rendered(&skimming, 0, "her", 0.0));
    assert_ne!(rendered(&boats(""), 0, "boat", 0.0), rendered(&boats("v180: true, "), 0, "boat", 0.0));

    // Wing motion: gliding and lifting share `bird.starry`, so any difference mid-flap comes
    // from their own bones; and each pose's wings actually move over time.
    let t = 0.3;
    assert_ne!(rendered(&gliding, 0, "her", t), rendered(&lifting, 0, "her", t), "pose-specific wing bones");
    assert_ne!(rendered(&lifting, 0, "her", 0.05), rendered(&lifting, 0, "her", t), "lifting wings flap");
}

// ---------------------------------------------------------------------------------------------
// Documentation: the catalog's first `pc` example compiles in the scratch boat voyage
// ---------------------------------------------------------------------------------------------

#[test]
fn catalog_first_pc_example_compiles_with_both_bird_poses() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/brushwork-paperclip-catalog.md");
    let catalog = std::fs::read_to_string(path).expect("read docs/brushwork-paperclip-catalog.md");
    let start = catalog.find("```pc\n").expect("catalog has a ```pc block") + "```pc\n".len();
    let len = catalog[start..].find("```").expect("closed ```pc block");
    let lowered = compile_ok(&catalog[start..start + len]);
    assert_eq!(pose(&lowered, 0, "her"), json!("gliding"));
    assert_eq!(pose(&lowered, 1, "her"), json!("lifting"));
    assert!(!rendered(&lowered, 0, "her", 0.0).is_empty());
    assert!(!rendered(&lowered, 1, "her", 0.0).is_empty());
}
