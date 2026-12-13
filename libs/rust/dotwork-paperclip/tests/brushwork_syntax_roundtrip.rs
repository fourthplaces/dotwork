//! `book_to_pc` -> `serialize_document` -> parse + schema-validate -> `lower_book` must keep a
//! book's meaning: typed entity / hold Enter-Exit-Change overrides, named motion presets (incl. a
//! non-identifier key), sprite variant poses (incl. a hyphenated hold id), and every declared
//! `Backplate` field (incl. a hyphenated id). Compares lowered values, never emitted text.

use dotwork_paperclip::{
    book_theme_to_pc, book_to_pc, dotwork_schema_registry, lower_book, lower_book_with_paintings,
};
use dotwork_runtime::schema::book::{
    BookBackplate, BookDocument, NodeTransitionConfig, PhaseTransitionKind, WindMode,
};
use paperclip::{serialize_document, validate_graph, DiagnosticSeverity, MemoryFileLoader, PcGraph};
use serde_json::{json, Value};

fn original() -> BookDocument {
    let book = json!({
        "title": "Night Ferry",
        "change": "drift",
        "changes": {
            "drift": { "kind": "fade", "duration": 1.2 },
            "slow-wind": { "kind": "wind", "windMode": "tide", "duration": 2.5 }
        },
        "backplates": [
            {
                "id": "far-hills",
                "label": "Far hills",
                "role": "background",
                "imageUrl": "layers/far-hills.png",
                "depth": 0.8,
                "size": 1.2,
                "parallax": [0.1, 0.05],
                "parallaxDuration": 6.5,
                "drift": [0.02, 0.0],
                "wrap": true,
                "sway": [0.03, 1.6, 0.9],
                "pulse": [0.25, 1.0, 8.0],
                "opacity": 0.9,
                "visible": false
            },
            { "id": "sky", "color": "#102030", "depth": 1.0, "size": 1.0 }
        ],
        "entities": {
            "boat": {
                "label": "Boat",
                "forms": {
                    "main": { "painting": { "shape": "boat" }, "stroke": 0.5 },
                    "sailing": { "painting": { "shape": "boat" }, "stroke": 0.9 }
                },
                "transition": {
                    "enter": { "kind": "wind", "windMode": "starry", "duration": 1.8, "delay": 0.2 },
                    "exit": { "kind": "fade", "duration": 1.1 },
                    "change": { "kind": "River", "values": { "strength": 0.4 } }
                }
            },
            "gull": {
                "label": "Gull",
                "forms": { "main": { "painting": { "shape": "gull" } } }
            }
        },
        "scenes": [
            {
                "name": "Harbor",
                "holds": {
                    "boat": { "at": [0.5, 0.6], "size": 0.3, "as": "main" },
                    "gull": {
                        "at": [0.2, 0.2],
                        "size": 0.1,
                        "transition": {
                            "enter": { "kind": "cut", "delay": 0.5 },
                            "change": { "kind": "Whirl", "values": { "turns": 2.5 } }
                        }
                    }
                }
            },
            {
                "name": "Open Sea",
                "change": "slow-wind",
                "holds": {
                    "boat": {
                        "at": [0.4, 0.5],
                        "size": 0.35,
                        "as": "sailing",
                        "transition": { "exit": { "kind": "wind", "windMode": "tide", "duration": 0.4 } }
                    },
                    "boat-twin": { "of": "boat", "at": [0.7, 0.5], "size": 0.2, "as": "sailing" }
                }
            }
        ]
    });
    BookDocument::from_json(&book.to_string()).expect("parse original book")
}

/// Export, serialize, re-parse, validate against the Brushwork schema, and lower again.
fn roundtrip(book: &BookDocument) -> (String, BookDocument) {
    let theme_pc = serialize_document(&book_theme_to_pc(book));
    let bw_pc = serialize_document(&book_to_pc(book));
    let loader = MemoryFileLoader::default()
        .with_file("theme.pc", &theme_pc)
        .with_file("brushwork.pc", &bw_pc);
    let graph = PcGraph::load("brushwork.pc", &loader)
        .unwrap_or_else(|e| panic!("reparse generated brushwork.pc: {e:?}\n{bw_pc}"));
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    let errors: Vec<_> = diags.iter().filter(|d| d.severity == DiagnosticSeverity::Error).collect();
    assert!(errors.is_empty(), "schema errors: {errors:?}\n{bw_pc}");
    let lowered = lower_book(&graph, None).unwrap_or_else(|e| panic!("lower: {e}\n{bw_pc}"));
    (bw_pc, lowered)
}

fn f64s(v: &Value) -> Vec<f64> {
    v.as_array()
        .unwrap_or_else(|| panic!("array: {v}"))
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn phases(cfg: &NodeTransitionConfig) -> NodeTransitionConfig {
    // Compare only the semantic phases (no UI `split`, no open extras).
    NodeTransitionConfig {
        enter: cfg.enter.clone(),
        exit: cfg.exit.clone(),
        split: None,
        change: None,
        unknown: Default::default(),
    }
}

#[test]
fn entity_lifecycle_and_change_overrides_survive() {
    let orig = original();
    let (pc, back) = roundtrip(&orig);
    let src = orig.entity("boat").unwrap().transition.as_ref().unwrap();
    let got = back
        .entity("boat")
        .and_then(|e| e.transition.as_ref())
        .unwrap_or_else(|| panic!("boat transition dropped\n{pc}"));
    assert_eq!(phases(got), phases(src), "\n{pc}");
    let enter = got.enter.as_ref().unwrap();
    assert_eq!(enter.kind, PhaseTransitionKind::Wind);
    assert_eq!(enter.wind_mode, Some(WindMode::Starry));
    assert_eq!((enter.duration, enter.delay), (Some(1.8), Some(0.2)));

    let ch = got.change.as_ref().unwrap_or_else(|| panic!("entity change dropped\n{pc}"));
    assert_eq!(ch.kind, "River");
    assert_eq!(ch.values.get("strength").and_then(Value::as_f64), Some(0.4));

    // A cast member with no override stays without one.
    assert!(back.entity("gull").unwrap().transition.is_none());
}

#[test]
fn hold_overrides_survive_per_scene() {
    let (pc, back) = roundtrip(&original());

    let gull = back.scenes[0].hold("gull").unwrap();
    let tr = gull.transition.as_ref().unwrap_or_else(|| panic!("gull hold transition\n{pc}"));
    let enter = tr.enter.as_ref().unwrap();
    assert_eq!(enter.kind, PhaseTransitionKind::Cut);
    assert_eq!((enter.duration, enter.delay), (None, Some(0.5)));
    assert!(tr.exit.is_none());
    let ch = tr.change.as_ref().unwrap();
    assert_eq!(ch.kind, "Whirl");
    assert_eq!(ch.values.get("turns").and_then(Value::as_f64), Some(2.5));

    let boat = back.scenes[1].hold("boat").unwrap();
    let exit = boat.transition.as_ref().and_then(|t| t.exit.as_ref()).unwrap();
    assert_eq!(exit.kind, PhaseTransitionKind::Wind);
    assert_eq!(exit.wind_mode, Some(WindMode::Tide));
    assert_eq!(exit.duration, Some(0.4));

    // A hold without an override does not inherit one from a sibling scene.
    assert!(back.scenes[0].hold("boat").unwrap().transition.is_none());
}

#[test]
fn named_presets_and_aliases_survive() {
    let (pc, back) = roundtrip(&original());
    assert_eq!(back.unknown.get("change"), Some(&json!("drift")), "\n{pc}");
    let changes = back.unknown["changes"].as_object().unwrap();
    assert_eq!(changes["drift"]["kind"], json!("fade"));
    assert_eq!(changes["drift"]["duration"].as_f64(), Some(1.2));
    // Non-identifier preset key keeps its canonical id through the sanitized alias.
    assert_eq!(changes["slow-wind"]["windMode"], json!("tide"), "\n{pc}");
    assert_eq!(changes["slow-wind"]["duration"].as_f64(), Some(2.5));
    assert_eq!(back.scenes[1].unknown.get("change"), Some(&json!("slow-wind")), "\n{pc}");
}

#[test]
fn sprite_variant_poses_survive() {
    let (pc, back) = roundtrip(&original());
    let forms = back.entity("boat").unwrap().unknown["forms"].as_object().unwrap().clone();
    assert_eq!(forms["main"]["stroke"].as_f64(), Some(0.5), "\n{pc}");
    assert_eq!(forms["sailing"]["stroke"].as_f64(), Some(0.9), "\n{pc}");

    let pose = |scene: usize, id: &str| {
        back.scenes[scene]
            .hold(id)
            .unwrap_or_else(|| panic!("hold {id}\n{pc}"))
            .unknown
            .get("as")
            .cloned()
    };
    assert_eq!(pose(0, "boat"), Some(json!("main")));
    assert_eq!(pose(1, "boat"), Some(json!("sailing")));
    // Hyphenated hold id keeps its key, its cast link, and its pose.
    assert_eq!(pose(1, "boat-twin"), Some(json!("sailing")));
    let twin = back.scenes[1].hold("boat-twin").unwrap();
    assert_eq!(twin.unknown.get("of"), Some(&json!("boat")));
    assert_eq!(twin.at, Some([0.7, 0.5]));
}

#[test]
fn backplate_identity_and_motion_fields_survive() {
    let orig = original();
    let (pc, back) = roundtrip(&orig);
    let plates = back.backplates.as_ref().unwrap_or_else(|| panic!("backplates dropped\n{pc}"));
    let ids: Vec<&str> = plates.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["far-hills", "sky"], "stable ids and order\n{pc}");

    let src: &BookBackplate = &orig.backplates.as_ref().unwrap()[0];
    let got = &plates[0];
    assert_eq!(got.label, src.label);
    assert_eq!(got.role.as_deref(), Some("background"));
    assert_eq!(got.image_url.as_deref(), Some("layers/far-hills.png"));
    assert_eq!((got.depth, got.size), (0.8, 1.2));
    assert_eq!(got.parallax, Some([0.1, 0.05]));
    assert_eq!(got.parallax_duration, Some(6.5));
    assert_eq!(got.drift, Some([0.02, 0.0]));
    assert_eq!(got.wrap, Some(true));
    assert_eq!(got.opacity, Some(0.9));
    assert_eq!(got.visible, Some(false));
    assert_eq!(f64s(&got.unknown["sway"]), [0.03, 1.6, 0.9], "\n{pc}");
    assert_eq!(f64s(&got.unknown["pulse"]), [0.25, 1.0, 8.0], "\n{pc}");

    let sky = &plates[1];
    assert_eq!(sky.color.as_deref().map(str::to_ascii_lowercase), Some("#102030".to_string()));
    assert_eq!((sky.depth, sky.size), (1.0, 1.0));
    assert!(sky.role.is_none() && sky.image_url.is_none() && sky.visible.is_none());
}

/// Exporting the lowered book again is a fixed point on the same semantic fields.
#[test]
fn second_roundtrip_is_stable() {
    let (_, once) = roundtrip(&original());
    let (pc, twice) = roundtrip(&once);
    assert_eq!(once.backplates, twice.backplates, "\n{pc}");
    assert_eq!(
        once.entity("boat").unwrap().transition,
        twice.entity("boat").unwrap().transition,
        "\n{pc}"
    );
    for i in 0..2 {
        assert_eq!(once.scenes[i].holds, twice.scenes[i].holds, "scene {i}\n{pc}");
    }
}

/// Hand-written `.pc`: transition timings with units (`400ms`, `1.5s`) lower to seconds in a
/// component `a -> b` change, an entity style `enter:` map, and a hold style `exit:` map; plain
/// numbers stay as written.
#[test]
fn transition_timing_units_normalize_to_seconds() {
    let pc = r#"target dotwork/brushwork

public component TheBird {
  variant gliding
  variant lifting

  transition gliding -> lifting { duration: 400ms; delay: 1.5s }

  render Entity(label: "the bird") {
    style {
      paint: { as: "gliding", size: 0.24 }
      enter: { kind: "fade", duration: 250ms, delay: 2 }
    }
    style variant gliding {
      paint: { as: "gliding", size: 0.24 }
    }
    style variant lifting {
      paint: { as: "lifting", size: 0.24 }
    }
  }
}

public component Story {
  render Book(title: "Timing") {
    Scene sky(name: "sky") {
      TheBird her(gliding: true, at: [0, 0], size: 0.5) {
        style {
          exit: { kind: "fade", duration: 1.2s, delay: 300ms }
        }
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("brushwork.pc", pc);
    let graph = PcGraph::load("brushwork.pc", &loader).expect("parse fixture");
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    let errors: Vec<_> = diags.iter().filter(|d| d.severity == DiagnosticSeverity::Error).collect();
    assert!(errors.is_empty(), "schema errors: {errors:?}");
    let book = lower_book(&graph, None).expect("lower");
    let json = serde_json::to_value(&book).expect("book json");

    let close = |v: &Value, want: f64, what: &str| {
        let got = v.as_f64().unwrap_or_else(|| panic!("{what} not a number: {v}"));
        assert!((got - want).abs() < 1e-9, "{what}: got {got}, want {want}");
    };

    let bird = json["entities"]
        .as_object()
        .unwrap()
        .values()
        .find(|e| e["label"] == "the bird")
        .unwrap_or_else(|| panic!("bird entity: {}", json["entities"]));
    let change = &bird["transition"]["change"]["values"];
    close(&change["duration"], 0.4, "change duration 400ms");
    close(&change["delay"], 1.5, "change delay 1.5s");
    let enter = &bird["transition"]["enter"];
    close(&enter["duration"], 0.25, "entity enter duration 250ms");
    close(&enter["delay"], 2.0, "entity enter plain delay");

    let hold = json["scenes"][0]["holds"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap_or_else(|| panic!("hold: {}", json["scenes"]));
    let exit = &hold["transition"]["exit"];
    close(&exit["duration"], 1.2, "hold exit duration 1.2s");
    close(&exit["delay"], 0.3, "hold exit delay 300ms");
}

/// Hand-written `.pc`: `duration` on `Bone`/`Swing`, `Flow`, `Arrow` and `Effect` lowers to the
/// same seconds as transitions (`400ms` = `0.4s` = `0.4`), in base args, pose variant styles,
/// instance `override` attrs and `Effect` styles; so do `Scene` `duration` and `Backplate`
/// `parallaxDuration`. Other part fields keep their values.
#[test]
fn part_and_effect_durations_lower_to_seconds() {
    let pc = r#"target dotwork/brushwork

public component Moth {
  variant lift

  render Entity(label: "moth") {
    Bone wing(part: "wing", about: [0, 0], angle: 0.6, duration: 400ms) {
      style {
        power: 0.2
      }
      style variant lift {
        duration: 250ms
      }
    }
    Swing tail(part: "tail", about: [0, 0], angle: 0.2, duration: 0.4)
    Flow drift(kind: "drift", duration: 0.4s)
    Arrow trail(swirl: { at: [0, 0], size: 0.2, turns: 1.5 }, duration: 1200ms)
  }
}

public component Story {
  render Book(title: "Units") {
    Backplate hills(depth: 0.8, parallaxDuration: 6500ms)
    Backplate far(depth: 1, parallaxDuration: 4)
    Scene sky(name: "sky", duration: 4500ms) {
      Moth moth(lift: true, at: [0, 0], size: 0.5) {
        Effect bob(move: [0.1, 0], duration: 400ms, returns: true)
        Effect sink(move: [0, 0.1]) {
          style {
            duration: 2.5s
          }
        }
      }
      Moth twin(at: [0.5, 0.5], size: 0.3) {
        override wing {
          duration: 800ms
        }
      }
    }
  }
}
"#;
    let loader = MemoryFileLoader::default().with_file("brushwork.pc", pc);
    let graph = PcGraph::load("brushwork.pc", &loader).expect("parse fixture");
    let diags = validate_graph(&graph, &dotwork_schema_registry());
    let errors: Vec<_> = diags.iter().filter(|d| d.severity == DiagnosticSeverity::Error).collect();
    assert!(errors.is_empty(), "schema errors: {errors:?}");
    let book = lower_book(&graph, None).expect("lower");
    let num = |v: &Value| v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"));

    // Scene `duration` and Backplate `parallaxDuration` are timing fields too.
    assert_eq!(num(&book.scenes[0].unknown["duration"]), 4.5, "Scene 4500ms");
    let plates = book.backplates.as_ref().expect("backplates");
    assert_eq!(plates[0].parallax_duration, Some(6.5), "Backplate 6500ms");
    assert_eq!(plates[1].parallax_duration, Some(4.0), "plain parallaxDuration seconds");

    let forms = book.entity("moth").expect("moth entity").unknown["forms"].clone();
    let main = &forms["main"];
    let wing = &main["swing"][0];
    assert_eq!(num(&wing["duration"]), 0.4, "Bone 400ms: {main}");
    assert_eq!(wing["part"], json!("wing"));
    assert_eq!(num(&wing["angle"]), 0.6);
    assert_eq!(num(&wing["power"]), 0.2);
    assert_eq!(f64s(&wing["about"]), [0.0, 0.0]);
    assert_eq!(num(&main["swing"][1]["duration"]), 0.4, "plain Swing seconds: {main}");
    assert_eq!(num(&main["flows"][0]["duration"]), 0.4, "Flow 0.4s: {main}");
    assert_eq!(main["flows"][0]["kind"], json!("drift"));
    assert_eq!(num(&main["arrows"][0]["duration"]), 1.2, "Arrow 1200ms: {main}");
    assert_eq!(num(&main["arrows"][0]["swirl"]["turns"]), 1.5, "swirl map kept: {main}");

    let lift_wing = &forms["lift"]["swing"][0];
    assert_eq!(num(&lift_wing["duration"]), 0.25, "variant 250ms: {}", forms["lift"]);
    assert_eq!(num(&lift_wing["power"]), 0.2, "variant keeps base wing fields");
    assert_eq!(lift_wing["part"], json!("wing"));

    // Parsing never switches poses. Each instance selects its pose explicitly.
    let moth = book.scenes[0].hold("moth").expect("moth hold");
    assert_eq!(moth.unknown.get("as"), Some(&json!("lift")));
    let effects = moth.unknown["effects"].as_array().expect("effects");
    assert_eq!(num(&effects[0]["duration"]), 0.4, "Effect 400ms");
    assert_eq!(effects[0]["returns"], json!(true));
    assert_eq!(f64s(&effects[0]["move"]), [0.1, 0.0]);
    assert_eq!(num(&effects[1]["duration"]), 2.5, "Effect style 2.5s");

    let twin = book.scenes[0].hold("twin").expect("twin hold");
    assert_eq!(twin.unknown.get("as"), Some(&json!("main")));
    let twin_ent = twin.unknown.get("of").and_then(Value::as_str).unwrap_or("twin");
    let twin_forms = &book.entity(twin_ent).expect("twin entity").unknown["forms"];
    assert_eq!(num(&twin_forms["main"]["swing"][0]["duration"]), 0.8, "override 800ms");
    assert_eq!(num(&twin_forms["lift"]["swing"][0]["duration"]), 0.25);
}

/// Inline `paintings` authored on the `Book` survive lowering with sampled `existing_paintings`.
/// Authored keys win, sampled keys only fill gaps, and a book without inline paintings still
/// receives every sampled key.
#[test]
fn inline_paintings_merge_with_existing_paintings() {
    let inline_pc = r#"target dotwork/brushwork

public component Story {
  render Book(title: "Art") {
    style {
      paintings: { boat: { shape: "authored" }, gull: { shape: "gull" } }
    }
    Scene harbor(name: "harbor") {}
  }
}
"#;
    let legacy_pc = r#"target dotwork/brushwork

public component Story {
  render Book(title: "Art") {
    Scene harbor(name: "harbor") {}
  }
}
"#;
    let lower = |src: &str, existing: Value| {
        let loader = MemoryFileLoader::default().with_file("brushwork.pc", src);
        let graph = PcGraph::load("brushwork.pc", &loader).expect("parse fixture");
        let existing = existing.as_object().expect("existing map").clone();
        let book = lower_book_with_paintings(&graph, None, &existing).expect("lower");
        book.unknown.get("paintings").cloned()
    };

    // No sampled paintings: inline artwork is kept as authored.
    assert_eq!(
        lower(inline_pc, json!({})),
        Some(json!({ "boat": { "shape": "authored" }, "gull": { "shape": "gull" } }))
    );

    // Overlapping and disjoint keys: authored `boat` wins, sampled `sky` is added.
    assert_eq!(
        lower(
            inline_pc,
            json!({ "boat": { "shape": "sampled" }, "sky": { "dots": [1, 2] } })
        ),
        Some(json!({
            "boat": { "shape": "authored" },
            "gull": { "shape": "gull" },
            "sky": { "dots": [1, 2] }
        }))
    );

    // Existing-only (legacy) book: every sampled key is bound as before.
    let sampled = json!({ "src.boat.subject": { "dots": [3] }, "sky": { "dots": [1, 2] } });
    assert_eq!(lower(legacy_pc, sampled.clone()), Some(sampled));
    assert_eq!(lower(legacy_pc, json!({})), None);
}
