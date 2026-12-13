//! The multi-file voyage passage (`examples/paperclip/boat-voyage/pc/passage.pc`): cross-file
//! component reuse, scene-local instance names that repeat to continue an actor (distinct source
//! ids per call site), shared palette tokens and local overrides, explicit `id:` still honoured,
//! and no lost instances. Shares its compile path with `examples/voyage_layers.rs`.

#[path = "../examples/voyage_layers.rs"]
mod voyage_layers;

use std::path::PathBuf;

use dotwork_paperclip::LoweredBook;
use serde_json::{json, Value};
use voyage_layers::{compile_voyage, voyage_root};

const GULL_PALETTE: [&str; 8] = [
    "#434e5a", "#d0d2dc", "#8998ac", "#6e8094", "#282f37", "#a77f29", "#576a7d", "#adb6c5",
];
const MATE_PALETTE: [&str; 8] = [
    "#282f37", "#d0d2dc", "#adb6c5", "#8998ac", "#434e5a", "#a77f29", "#6e8094", "#576a7d",
];

fn passage() -> (paperclip::PcGraph, LoweredBook) {
    let root = voyage_root();
    compile_voyage(&root, &root.join("pc/passage.pc")).expect("compile passage.pc")
}

fn hexes(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("expected palette array, got {v}"))
        .iter()
        .map(|c| c.as_str().expect("hex string").to_ascii_lowercase())
        .collect()
}

/// The gull entity's own palette, wherever the lowerer keeps it (entity or its main form).
fn entity_palette(lowered: &LoweredBook, id: &str) -> Vec<String> {
    let ent = lowered.book.entity(id).unwrap_or_else(|| panic!("entity {id}"));
    let v = ent
        .unknown
        .get("palette")
        .or_else(|| ent.unknown.get("forms").and_then(|f| f.get("main")).and_then(|m| m.get("palette")))
        .unwrap_or_else(|| panic!("{id} has no palette: {:?}", ent.unknown));
    hexes(v)
}

fn hold_palette(lowered: &LoweredBook, scene: usize, hold: &str) -> Vec<String> {
    let h = lowered.book.scenes[scene].hold(hold).unwrap_or_else(|| panic!("hold {hold}"));
    hexes(h.palette.as_ref().unwrap_or_else(|| panic!("{hold} has no palette")))
}

fn scene_index(lowered: &LoweredBook, name: &str) -> usize {
    lowered
        .book
        .scenes
        .iter()
        .position(|s| s.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("scene {name}"))
}

fn hold_keys(lowered: &LoweredBook, scene: usize) -> Vec<String> {
    lowered.book.scenes[scene]
        .holds
        .as_ref()
        .map(|h| h.iter().map(|(k, _)| k.to_string()).collect())
        .unwrap_or_default()
}

#[test]
fn passage_has_named_scenes_and_every_instance_survives() {
    let (_, lowered) = passage();
    let names: Vec<_> = lowered.book.scenes.iter().map(|s| s.name.clone().unwrap_or_default()).collect();
    assert_eq!(names, ["Boat", "Seagull", "Galaxy"]);

    // Every `.pc` instance call site lands as a hold, in order: nothing is silently dropped.
    let expected: [&[&str]; 3] = [
        &["sky", "clouds", "wave_far", "wave_mid", "wave_near", "boat", "her"],
        &["sky", "clouds", "her", "mate"],
        &["stars", "galaxy_far", "galaxy", "boat", "her"],
    ];
    for (i, want) in expected.iter().enumerate() {
        assert_eq!(hold_keys(&lowered, i), *want, "scene {i} holds");
        for key in *want {
            assert!(
                lowered.hold_source_ids.contains_key(&(i, key.to_string())),
                "scene {i} hold {key} has no source id"
            );
        }
    }
    assert_eq!(lowered.hold_source_ids.len(), 16, "one source id per instance");

    // Every hold points at an entity that exists (directly or through `of`).
    for scene in &lowered.book.scenes {
        for (key, hold) in scene.holds.as_ref().unwrap().iter() {
            let ent = hold.unknown.get("of").and_then(Value::as_str).unwrap_or(key);
            assert!(lowered.book.entity(ent).is_some(), "hold {key} -> missing entity {ent}");
        }
    }

    // The real sampled paintings travel with the book.
    let paintings = lowered.book.unknown["paintings"].as_object().expect("paintings");
    for key in ["bird.starry", "boat.v135", "boat.v180", "starry.sky", "galaxy.galaxy", "galaxy.stars"] {
        assert!(paintings.contains_key(key), "painting {key} missing");
    }
}

#[test]
fn shared_gull_and_galaxy_are_reused_across_files_and_scenes() {
    let (graph, lowered) = passage();
    let book = &lowered.book;

    // One `gull` entity, from `cast.pc`, held as `her` in all three scenes and as `mate` once.
    let gull_entities: Vec<_> = book
        .entities
        .iter()
        .filter(|(k, _)| k.starts_with("gull"))
        .map(|(k, _)| k.to_string())
        .collect();
    assert_eq!(gull_entities, ["gull"], "the gull must not be duplicated");
    for i in 0..3 {
        let her = book.scenes[i].hold("her").expect("her in every scene");
        assert_eq!(her.unknown.get("of"), Some(&json!("gull")), "scene {i}");
    }
    let gull = book.entity("gull").unwrap();
    let parts: Vec<_> = gull.unknown["forms"]["main"]["swing"]
        .as_array()
        .unwrap_or_else(|| panic!("gull swing: {:?}", gull.unknown))
        .iter()
        .map(|b| b["part"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(parts, ["left", "right"], "flapping wings");
    assert_eq!(gull.unknown["forms"]["main"]["painting"], json!("bird.starry"));
    let mate = book.scenes[1].hold("mate").expect("mate");
    assert_eq!(mate.unknown.get("of"), Some(&json!("gull")));

    // Two galaxies, one definition; each keeps its own tilt.
    let galaxy_entities: Vec<_> = book
        .entities
        .iter()
        .filter(|(k, _)| k.starts_with("galaxy"))
        .map(|(k, _)| k.to_string())
        .collect();
    assert_eq!(galaxy_entities, ["galaxy"]);
    let g = scene_index(&lowered, "Galaxy");
    let far = book.scenes[g].hold("galaxy_far").unwrap();
    assert_eq!(far.unknown.get("of"), Some(&json!("galaxy")));
    assert_eq!(far.unknown["turn"][0]["angle"], json!(0.7));
    assert_eq!(book.scenes[g].hold("galaxy").unwrap().unknown["turn"][1]["angle"], json!(0.18));
    let swirls = book.entity("galaxy").unwrap().unknown["forms"]["main"]["arrows"]
        .as_array()
        .expect("galaxy arrows")
        .iter()
        .map(|a| a["speed"].as_f64().unwrap())
        .collect::<Vec<_>>();
    assert!(swirls.len() >= 2 && swirls.windows(2).all(|w| w[0] > w[1]), "differential swirl: {swirls:?}");

    // The boat (from the existing `brushwork.pc`) is in Boat and Galaxy, not Seagull.
    assert!(book.scenes[0].hold("boat").is_some());
    assert!(book.scenes[1].hold("boat").is_none());
    assert!(book.scenes[g].hold("boat").is_some());

    // Entity source ids point into the defining files, not the entry.
    let cast = graph.documents.keys().find(|k| k.ends_with("cast.pc")).expect("cast.pc loaded").clone();
    let cast_doc = &graph.documents[&cast];
    let gull_render = cast_doc.components.iter().find(|c| c.name == "Gull").unwrap().render.as_ref().unwrap();
    assert_eq!(lowered.entity_source_ids.get("gull"), Some(&gull_render.id));
    let ocean = graph.documents.keys().find(|k| k.ends_with("brushwork.pc")).expect("brushwork.pc loaded");
    let boat_render = graph.documents[ocean].components.iter().find(|c| c.name == "TheBoat").unwrap();
    assert_eq!(lowered.entity_source_ids.get("boat"), Some(&boat_render.render.as_ref().unwrap().id));
}

#[test]
fn source_ids_are_distinct_per_scene() {
    let (graph, lowered) = passage();
    assert_eq!(lowered.scene_source_ids.len(), 3);
    let mut scene_ids = lowered.scene_source_ids.clone();
    scene_ids.sort();
    scene_ids.dedup();
    assert_eq!(scene_ids.len(), 3);

    let her: Vec<_> = (0..3).map(|i| lowered.hold_source_ids[&(i, "her".to_string())].clone()).collect();
    assert!(her[0] != her[1] && her[1] != her[2] && her[0] != her[2], "her call sites: {her:?}");
    assert_ne!(lowered.hold_source_ids[&(1, "mate".to_string())], her[1]);

    // The call-site ids live in the entry file.
    let entry_doc = &graph.documents[&graph.entry];
    let src = format!("{entry_doc:?}");
    for id in her.iter().chain(lowered.scene_source_ids.iter()) {
        assert!(src.contains(id.as_str()), "id {id} not in passage.pc");
    }
}

#[test]
fn instance_names_are_scene_local_and_repeat_to_continue_an_actor() {
    use paperclip::ast::ChildNode;
    let (graph, lowered) = passage();
    let doc = &graph.documents[&graph.entry];
    let book = doc.components.iter().find(|c| c.name == "Passage").unwrap().render.as_ref().unwrap();
    let mut per_scene: Vec<Vec<String>> = Vec::new();
    let mut her_sites = Vec::new();
    for ch in &book.children {
        let ChildNode::Element(sc) = ch else { continue };
        assert_eq!(sc.tag, "Scene");
        let scene = per_scene.len();
        let mut names = Vec::new();
        for ch in &sc.children {
            let ChildNode::Element(inst) = ch else { continue };
            let name = inst.name.clone().expect("every instance is named");
            // No mandatory explicit id: the local name is the continuity key.
            assert!(inst.args.iter().all(|(k, _)| k != "id"), "{name} carries an explicit id");
            assert_eq!(lowered.hold_source_ids.get(&(scene, name.clone())), Some(&inst.id), "{name}");
            if name == "her" {
                her_sites.push(inst.id.clone());
            }
            names.push(name);
        }
        // Unique inside a scene.
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "scene {scene} names repeat: {names:?}");
        assert_eq!(hold_keys(&lowered, scene), names, "scene {scene} hold keys are the local names");
        per_scene.push(names);
    }
    assert_eq!(per_scene.len(), 3);

    // Independent between scenes: the same name recurs, each with its own call-site source id.
    assert_eq!(her_sites.len(), 3);
    assert!(her_sites[0] != her_sites[1] && her_sites[1] != her_sites[2] && her_sites[0] != her_sites[2]);
    for shared in ["sky", "clouds", "boat", "her"] {
        let scenes: Vec<_> = (0..3).filter(|&i| per_scene[i].iter().any(|n| n == shared)).collect();
        assert!(scenes.len() >= 2, "{shared} continues across scenes: {scenes:?}");
    }

    // Local placement changes per scene without touching the others.
    let at = |i: usize| lowered.book.scenes[i].hold("her").unwrap().at;
    assert_eq!(at(0), Some([0.26, -0.24]));
    assert_eq!(at(1), Some([0.0, -0.05]));
    assert_eq!(at(2), Some([0.3, -0.3]));
    let (b0, b2) = (lowered.book.scenes[0].hold("boat").unwrap(), lowered.book.scenes[2].hold("boat").unwrap());
    assert_ne!(b0.at, b2.at);
    assert_ne!(b0.size, b2.size);

    // `mate` is a separate actor sharing `her`'s definition.
    let mate = lowered.book.scenes[1].hold("mate").unwrap();
    let her = lowered.book.scenes[1].hold("her").unwrap();
    assert_eq!(mate.unknown.get("of"), her.unknown.get("of"));
    assert_ne!(lowered.hold_source_ids[&(1, "mate".to_string())], lowered.hold_source_ids[&(1, "her".to_string())]);
}

/// Colours drawn by `id` after the runtime steps to `scene` of the compiled book.
fn rendered_rgb(lowered: &LoweredBook, scene: usize, id: &str) -> std::collections::BTreeSet<[u8; 3]> {
    use dotwork_runtime::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES as S};
    let json: Value = serde_json::from_str(&lowered.book.to_json()).unwrap();
    let mut eng = BrushworkEngine::from_book_value(&json, 1 << 20).expect("runtime loads voyage");
    // The storyboard runs 0..1 across the book: scene `i` of `n` sits at `i / (n - 1)`.
    let last = lowered.book.scenes.len().saturating_sub(1).max(1);
    eng.step(0.0, 1.0 / 60.0, 960.0, 720.0, None, Some(scene as f64 / last as f64), false);
    let idx = eng.entity_index_of(id).unwrap_or_else(|| panic!("{id} is an instance")) as u32;
    let bytes = eng.instance_bytes();
    eng.entity_ranges()
        .iter()
        .filter(|r| r.entity_index == idx)
        .flat_map(|r| (r.first as usize..(r.first + r.count) as usize).map(move |k| k * S))
        .map(|o| [bytes[o + 24], bytes[o + 25], bytes[o + 26]])
        .collect()
}

/// The Boat waves flow only along their signed Arrow guides (far +, mid -, near +): no hold-level
/// returning slide pulls them back and forth against that flow.
#[test]
fn boat_waves_flow_by_signed_arrows_without_returning_slides() {
    let (_, lowered) = passage();
    let json: Value = serde_json::from_str(&lowered.book.to_json()).unwrap();
    let b = scene_index(&lowered, "Boat");
    for (key, sign) in [("wave_far", 1.0), ("wave_mid", -1.0), ("wave_near", 1.0)] {
        let hold = &json["scenes"][b]["holds"][key];
        assert!(hold.is_object(), "Boat hold {key}: {hold}");
        let effects = hold.get("effects").and_then(Value::as_array).cloned().unwrap_or_default();
        let returning_move =
            |fx: &Value| fx.get("move").is_some() && fx.get("returns") == Some(&Value::Bool(true));
        assert!(!effects.iter().any(returning_move), "{key} keeps a returning slide: {hold}");

        let ent = hold.get("of").and_then(Value::as_str).unwrap_or(key);
        let arrows = json["entities"][ent]["forms"]["main"]["arrows"]
            .as_array()
            .unwrap_or_else(|| panic!("{ent} arrows: {}", json["entities"][ent]));
        assert_eq!(arrows.len(), 1, "{ent} has one guide");
        let speed = arrows[0]["speed"].as_f64().expect("arrow speed");
        assert!(speed * sign > 0.0, "{ent} speed {speed} must have sign {sign}");
        let path = arrows[0]["path"].as_array().expect("arrow path");
        let x = |p: &Value| p[0].as_f64().unwrap();
        assert!(x(&path[0]) < x(path.last().unwrap()), "{ent} path runs left to right");
    }
}

#[test]
fn changing_a_shared_colour_changes_the_rendered_gull_only() {
    let base = passage().1;
    let edited = passage_with_theme(|t| t.replace("beak = #a77f29", "beak = #e05a2a"));
    for id in ["her", "mate"] {
        let (b, e) = (rendered_rgb(&base, 1, id), rendered_rgb(&edited, 1, id));
        assert!(!b.is_empty(), "{id} draws in Seagull");
        assert_ne!(b, e, "{id}: the shared beak token must reach rendered colour");
    }
    let sky = rendered_rgb(&base, 1, "sky");
    assert!(!sky.is_empty(), "sky draws in Seagull");
    assert_eq!(sky, rendered_rgb(&edited, 1, "sky"), "sky is untouched");
}

#[test]
fn shared_tokens_and_local_override_resolve() {
    let (_, lowered) = passage();
    assert_eq!(entity_palette(&lowered, "gull"), GULL_PALETTE);
    assert_eq!(hold_palette(&lowered, 1, "mate"), MATE_PALETTE);
    // `her` keeps the shared definition palette (no local override).
    assert!(lowered.book.scenes[1].hold("her").unwrap().palette.is_none());
}

/// Copy the real pc files to a unique scratch dir (each passed through `edit(file, text)`), add
/// `extra` files, and compile `entry` there with the project's real paintings.
fn compile_in_scratch(
    entry: &str,
    extra: &[(&str, &str)],
    edit: impl Fn(&str, &str) -> String,
) -> (paperclip::PcGraph, LoweredBook) {
    let root = voyage_root();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let scratch: PathBuf = std::env::temp_dir().join(format!("dw-voyage-layers-{}-{n}", std::process::id()));
    let pc = scratch.join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    for f in ["passage.pc", "cast.pc", "passage-theme.pc", "brushwork.pc"] {
        let text = std::fs::read_to_string(root.join("pc").join(f)).unwrap();
        std::fs::write(pc.join(f), edit(f, &text)).unwrap();
    }
    for (f, text) in extra {
        std::fs::write(pc.join(f), text).unwrap();
    }
    let out = compile_voyage(&root, &pc.join(entry));
    let _ = std::fs::remove_dir_all(&scratch);
    out.unwrap_or_else(|e| panic!("compile scratch {entry}: {e}"))
}

/// Recompile the passage with one shared theme token changed.
fn passage_with_theme(edit: impl Fn(&str) -> String) -> LoweredBook {
    compile_in_scratch("passage.pc", &[], |f, t| if f == "passage-theme.pc" { edit(t) } else { t.to_string() }).1
}

/// The compiled sky arrows (entity `sky`, main form).
fn sky_arrows(lowered: &LoweredBook) -> Vec<Value> {
    let json: Value = serde_json::from_str(&lowered.book.to_json()).unwrap();
    json["entities"]["sky"]["forms"]["main"]["arrows"]
        .as_array()
        .unwrap_or_else(|| panic!("sky arrows: {}", json["entities"]["sky"]))
        .clone()
}

/// The `skyPaint` tokens drive TheSky's swirl speed and 1-element width profile. Changing the
/// left pair recompiles only the first arrow's `speed` and `size`; every other arrow (the other
/// swirls and the limited-reach path) stays byte-identical.
#[test]
fn sky_paint_tokens_drive_only_their_own_swirl_speed_and_width() {
    let base = sky_arrows(&passage().1);
    let swirls: Vec<&Value> = base.iter().filter(|a| a.get("swirl").is_some()).collect();
    assert_eq!(swirls.len(), 3, "three sky swirls: {base:?}");
    for a in &swirls {
        assert!(a["speed"].is_f64() && a["size"].as_array().is_some_and(|s| s.len() == 1), "swirl {a}");
    }
    assert!(base[0].get("swirl").is_some(), "first arrow is the left swirl");

    let (b_speed, b_width) = (base[0]["speed"].as_f64().unwrap(), base[0]["size"][0].as_f64().unwrap());
    let (speed, width) = if (b_speed - 0.009).abs() < 1e-9 || (b_width - 0.5).abs() < 1e-9 { (0.005, 0.65) } else { (0.009, 0.5) };
    let mut hits = std::cell::RefCell::new(Vec::new());
    let edited = sky_arrows(
        &compile_in_scratch("passage.pc", &[], |f, t| {
            if f != "brushwork.pc" {
                return t.to_string();
            }
            let line = |l: &str| match l.split_once('=') {
                Some((lhs, _)) if lhs.trim_end().ends_with("leftSpeed") => { hits.borrow_mut().push("speed"); format!("{lhs}= {speed}") }
                Some((lhs, _)) if lhs.trim_end().ends_with("leftWidth") => { hits.borrow_mut().push("width"); format!("{lhs}= {width}") }
                _ => l.to_string(),
            };
            t.lines().map(line).collect::<Vec<_>>().join("\n") + "\n"
        })
        .1,
    );
    hits.get_mut().sort();
    assert_eq!(*hits.get_mut(), ["speed", "width"], "brushwork.pc defines each token once");

    let mut want = base.clone();
    want[0]["speed"] = json!(speed);
    want[0]["size"] = json!([width]);
    assert_eq!(edited, want, "only the first swirl's speed and size move");
}

/// A second, standalone book that imports the same cast under its own alias. Naming its
/// instance `her` (no explicit id) ties it to the passage's gull.
const ENCORE_PC: &str = r#"target dotwork/brushwork

import "./cast.pc" as players

public component Encore {
  render Book(title: "Encore") {
    Scene alone(name: "Alone") {
      players.Gull her(at: [0.1, -0.1], size: 0.5)
    }
  }
}
"#;

#[test]
fn a_second_entry_importing_the_cast_resolves_the_same_actor_and_definition() {
    let (_, voyage) = passage();
    let (_, encore) = compile_in_scratch("encore.pc", &[("encore.pc", ENCORE_PC)], |_, t| t.to_string());

    // The same local name `her` across files, of the shared `gull` definition.
    assert_eq!(hold_keys(&encore, 0), ["her"]);
    let hold = encore.book.scenes[0].hold("her").unwrap();
    assert_eq!(hold.unknown.get("of"), Some(&json!("gull")));
    assert_eq!(hold.at, Some([0.1, -0.1]));
    assert!(encore.hold_source_ids.contains_key(&(0, "her".to_string())));

    // Byte-for-byte the same compiled Gull definition as in the passage.
    let ids: Vec<_> = encore.book.entities.iter().map(|(k, _)| k.to_string()).collect();
    assert_eq!(ids, ["gull"]);
    assert_eq!(encore.book.entity("gull"), voyage.book.entity("gull"));
    assert_eq!(entity_palette(&encore, "gull"), GULL_PALETTE);

    // And the same compiled painting asset behind it.
    let painting = |b: &LoweredBook| b.book.unknown["paintings"]["bird.starry"].clone();
    assert!(painting(&encore).get("x").is_some(), "encore carries the real bird.starry dots");
    assert_eq!(painting(&encore), painting(&voyage));

    // It renders in the runtime under the same key.
    assert!(!rendered_rgb(&encore, 0, "her").is_empty());
}

/// Explicit `id:` stays supported: a small actors file exports a stable-key token, and a book
/// gives each instance its own local name while `id:` (literal or imported token) sets the key.
const ACTORS_PC: &str = r#"target dotwork/brushwork

/** The stable actor key of the lead gull, shared across entry files. */
public token lead = "her"
"#;

const STABLE_PC: &str = r#"target dotwork/brushwork

import "./cast.pc" as players
import "./actors.pc" as actors

public component Stable {
  render Book(title: "Stable") {
    Scene first(name: "First") {
      players.Gull departing(id: actors.lead, at: [0.2, -0.2], size: 0.3)
      players.Gull companion(id: "mate", at: [-0.3, -0.3], size: 0.16)
    }
    Scene second(name: "Second") {
      players.Gull soaring(id: actors.lead, at: [0, -0.05], size: 0.8)
    }
  }
}
"#;

#[test]
fn explicit_ids_and_cross_file_tokens_still_set_the_stable_key() {
    let (graph, stable) = compile_in_scratch(
        "stable.pc",
        &[("actors.pc", ACTORS_PC), ("stable.pc", STABLE_PC)],
        |_, t| t.to_string(),
    );
    let src = format!("{:?}", graph.documents[&graph.entry]);
    for name in ["departing", "companion", "soaring"] {
        assert!(src.contains(name), "local name {name}");
    }
    assert_eq!(hold_keys(&stable, 0), ["her", "mate"]);
    assert_eq!(hold_keys(&stable, 1), ["her"]);
    for (i, key) in [(0, "her"), (0, "mate"), (1, "her")] {
        let hold = stable.book.scenes[i].hold(key).unwrap();
        assert_eq!(hold.unknown.get("of"), Some(&json!("gull")), "{i} {key}");
    }
    let (a, b) = (&stable.hold_source_ids[&(0, "her".to_string())], &stable.hold_source_ids[&(1, "her".to_string())]);
    assert_ne!(a, b, "distinct call sites");
    assert_eq!(stable.book.scenes[1].hold("her").unwrap().at, Some([0.0, -0.05]));
}

#[test]
fn changing_a_shared_colour_updates_every_use_and_preserves_siblings() {
    let base = passage().1;
    let edited = passage_with_theme(|t| {
        assert!(t.contains("beak = #a77f29"));
        t.replace("beak = #a77f29", "beak = #e05a2a")
    });

    let (before, after) = (entity_palette(&base, "gull"), entity_palette(&edited, "gull"));
    let (mb, ma) = (hold_palette(&base, 1, "mate"), hold_palette(&edited, 1, "mate"));
    for i in 0..8 {
        if i == 5 {
            assert_eq!(after[i], "#e05a2a");
            assert_eq!(ma[i], "#e05a2a");
        } else {
            assert_eq!(after[i], before[i], "gull sibling colour {i}");
            assert_eq!(ma[i], mb[i], "mate sibling colour {i}");
        }
    }
    // Nothing else moved: same entities, same holds.
    assert_eq!(
        base.book.entities.iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>(),
        edited.book.entities.iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>()
    );
    for i in 0..3 {
        assert_eq!(hold_keys(&base, i), hold_keys(&edited, i));
    }
}

/// The compiled book as JSON (what the runtime loads).
fn book_json(lowered: &LoweredBook) -> Value {
    serde_json::from_str(&lowered.book.to_json()).unwrap()
}

/// `Stars` enters by `transition * -> enter extends theme.motion.starlight { delay: 200ms }`: the
/// preset (declared in the imported theme) supplies kind, wind mode and `3.8s`, the local block
/// adds `200ms`, and every timing lands as numeric seconds. Scene/book `change:` refs are unmoved.
#[test]
fn stars_enter_inherits_the_imported_preset_and_applies_local_timing() {
    let (_, lowered) = passage();
    let json = book_json(&lowered);
    let tr = &json["entities"]["stars"]["transition"];
    assert_eq!(tr["enter"], json!({ "kind": "wind", "windMode": "starry", "duration": 3.8, "delay": 0.2 }), "{tr}");
    assert_eq!(tr["exit"], json!({ "kind": "fade", "duration": 2.6 }), "{tr}");

    // Direct scene swaps still name the same presets (Boat -> Seagull -> Galaxy).
    let book_change = json["change"].as_str().expect("book change").to_string();
    assert!(json["changes"].get(&book_change).is_some(), "book change {book_change} has a preset");
    for scene in &json["scenes"].as_array().unwrap()[1..] {
        let ch = scene["change"].as_str().unwrap_or_else(|| panic!("scene change: {scene}"));
        assert!(json["changes"].get(ch).is_some(), "scene change {ch} has a preset");
    }
    // The theme preset is a component-level base only; it is not a book `change`.
    assert!(json["changes"].get("starlight").is_none());
}

/// A local timing override wins over the preset's, and inheriting never mutates the preset: a
/// sibling component extending it untouched still gets exactly the preset's values.
#[test]
fn local_timing_overrides_the_preset_without_mutating_it() {
    let (_, lowered) = compile_in_scratch("passage.pc", &[], |f, t| {
        if f != "cast.pc" {
            return t.to_string();
        }
        assert!(t.contains("    delay: 200ms\n"));
        let t = t.replace("    delay: 200ms\n", "    delay: 200ms\n    duration: 900ms\n");
        let galaxy = "public component Galaxy {\n";
        assert!(t.contains(galaxy));
        t.replace(galaxy, &format!("{galaxy}  transition * -> enter extends theme.motion.starlight\n\n"))
    });
    let json = book_json(&lowered);
    assert_eq!(
        json["entities"]["stars"]["transition"]["enter"],
        json!({ "kind": "wind", "windMode": "starry", "duration": 0.9, "delay": 0.2 })
    );
    assert_eq!(
        json["entities"]["galaxy"]["transition"]["enter"],
        json!({ "kind": "wind", "windMode": "starry", "duration": 3.8 })
    );
}

/// Another entry imports the theme and cast under different aliases: a hold's `enter:` names the
/// preset through its alias, `exit:` overrides inline in `ms`, and a book-level named transition
/// written in `ms` lowers to numeric seconds under its own key.
const ALIASED_PC: &str = r#"target dotwork/brushwork

import "./passage-theme.pc" as look
import "./cast.pc" as players

transition hush {
  kind: fade
  duration: 1500ms
}

public component Aliased {
  render Book(title: "Aliased", change: hush) {
    Scene night(name: "Night") {
      players.Stars sky(size: 1.7, enter: look.motion.starlight, exit: { kind: cut, duration: 400ms })
    }
  }
}
"#;

#[test]
fn aliased_hold_override_and_named_book_change_lower_to_seconds() {
    let (_, lowered) = compile_in_scratch("aliased.pc", &[("aliased.pc", ALIASED_PC)], |_, t| t.to_string());
    let json = book_json(&lowered);

    assert_eq!(json["change"], json!("hush"));
    assert_eq!(json["changes"]["hush"], json!({ "kind": "fade", "duration": 1.5 }));

    let hold = &json["scenes"][0]["holds"]["sky"];
    assert_eq!(hold["of"], json!("stars"), "{hold}");
    assert_eq!(hold["transition"]["enter"], json!({ "kind": "wind", "windMode": "starry", "duration": 3.8 }), "{hold}");
    assert_eq!(hold["transition"]["exit"], json!({ "kind": "cut", "duration": 0.4 }), "{hold}");

    // The definition itself is the same compiled Stars as in the passage (preset + 200ms).
    assert_eq!(lowered.book.entity("stars"), passage().1.book.entity("stars"));
}
