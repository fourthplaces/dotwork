//! Brushwork books (`BookDocument`) and their per-node transition overrides (`NodeTransitionConfig`),
//! owned cleanly by peer crate `dotwork-brushwork`.

use dotwork_brushwork::book::{
    book_to_skin, BookDocument, NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride,
    WindMode,
};
use dotwork_runtime::schema::skin::PassKind;
use dotwork_runtime::schema::RuntimeClass;
use serde_json::{json, Value};

const BOOK: &str = r##"{
  "name": "The Gull",
  "palette": { "sea": "#1f3a8a", "foam": "#f4efe4" },
  "entities": {
    "sky": { "name": "Sky", "dots": 1200 },
    "gull": {
      "name": "Gull", "body": "bird",
      "transition": {
        "enter": { "kind": "wind", "windMode": "gather", "duration": 1.6, "delay": 0.2 },
        "exit": { "kind": "fade" },
        "split": true,
        "change": { "kind": "river", "values": { "speed": 0.4, "bank": "left", "loop": false } }
      }
    },
    "boat": { "name": "Boat", "transition": { "enter": { "kind": "cut", "delay": 0.5 }, "exit": { "kind": "inherit" } } }
  },
  "scenes": [
    {
      "name": "Dawn",
      "holds": {
        "sky": { "at": [0.5, 0.2], "size": 1.0, "palette": ["#f7c873", "#ffd1dc"] },
        "boat": {
          "at": [0.3, 0.7], "size": 0.2, "on": "sea",
          "children": { "gull": { "at": [0.1, -0.1], "size": 0.3, "transition": { "enter": { "kind": "fade", "duration": 0.8 } } } }
        }
      },
      "tempo": 9007199254740993
    },
    { "name": "Night", "holds": { "gull": { "at": [0.6, 0.3] } } }
  ],
  "backplates": [
    { "id": "sea", "label": "Sea", "imageUrl": "plates/sea.png", "depth": 0.9, "size": 1.2, "parallax": [0.1, 0.05],
      "parallaxDuration": 6, "wrap": true, "bbox": [0, 0.5, 1, 0.5], "grain": { "amount": 0.3 } }
  ],
  "op_log": [{ "op": "move", "at": 1 }]
}"##;

#[test]
fn books_read_as_the_brushwork_schema_types_them() {
    let book = BookDocument::from_json(BOOK).unwrap();
    assert_eq!(book.name.as_deref(), Some("The Gull"));
    // Entities and holds keep the order the book wrote them in.
    assert_eq!(book.entities.keys().collect::<Vec<_>>(), ["sky", "gull", "boat"]);
    let dawn = &book.scenes[0];
    assert_eq!(dawn.holds.as_ref().unwrap().keys().collect::<Vec<_>>(), ["sky", "boat"]);

    let gull = book.entity("gull").unwrap().transition.as_ref().unwrap();
    let enter = gull.enter.as_ref().unwrap();
    assert_eq!(enter.kind, PhaseTransitionKind::Wind);
    assert_eq!(enter.wind_mode, Some(WindMode::Gather));
    assert_eq!((enter.duration, enter.delay), (Some(1.6), Some(0.2)));
    assert_eq!(gull.exit, Some(PhaseTransitionOverride::new(PhaseTransitionKind::Fade)));
    assert_eq!(gull.split, Some(true));
    let change = gull.change.as_ref().unwrap();
    assert_eq!((change.kind.as_str(), &change.values["bank"]), ("river", &json!("left")));
    assert_eq!(book.entity("sky").unwrap().unknown["dots"], json!(1200));

    let boat = dawn.hold("boat").unwrap();
    assert_eq!((boat.at, boat.size, boat.on.as_deref()), (Some([0.3, 0.7]), Some(0.2), Some("sea")));
    assert_eq!(dawn.hold("sky").unwrap().palette, Some(json!(["#f7c873", "#ffd1dc"])));

    let plate = &book.backplates.as_ref().unwrap()[0];
    assert_eq!(plate.image_url.as_deref(), Some("plates/sea.png"));
    assert_eq!((plate.depth, plate.size, plate.parallax_duration), (0.9, 1.2, Some(6.0)));
    assert_eq!(plate.bbox, Some([0.0, 0.5, 1.0, 0.5]));
}

#[test]
fn a_hold_overrides_its_entity_and_nests() {
    let book = BookDocument::from_json(BOOK).unwrap();
    let in_dawn = book.transition_for(0, "gull").unwrap();
    assert_eq!(in_dawn.enter.as_ref().unwrap().kind, PhaseTransitionKind::Fade);
    assert_eq!(in_dawn.enter.as_ref().unwrap().duration, Some(0.8));
    let in_night = book.transition_for(1, "gull").unwrap();
    assert_eq!(in_night.enter.as_ref().unwrap().kind, PhaseTransitionKind::Wind);
    assert_eq!(book.transition_for(0, "sky"), None);
    assert_eq!(book.transition_for(9, "boat").unwrap().enter.as_ref().unwrap().kind, PhaseTransitionKind::Cut);
}

#[test]
fn books_keep_every_key_and_number_they_do_not_know() {
    let book = BookDocument::from_json(BOOK).unwrap();
    let written: Value = serde_json::from_str(&book.to_json()).unwrap();
    assert_eq!(written["scenes"][0]["tempo"].as_u64(), Some(9007199254740993));
    assert_eq!(BookDocument::from_json(&book.to_json()).unwrap(), book);

    let odd: NodeTransitionConfig =
        serde_json::from_value(json!({ "enter": { "kind": "morph", "windMode": "monsoon", "ease": 2 }, "shimmer": true }))
            .unwrap();
    let enter = odd.enter.as_ref().unwrap();
    assert_eq!(enter.kind, PhaseTransitionKind::Other("morph".into()));
    assert_eq!(enter.wind_mode, Some(WindMode::Other("monsoon".into())));
    assert_eq!(
        serde_json::to_value(&odd).unwrap(),
        json!({ "enter": { "kind": "morph", "windMode": "monsoon", "ease": 2 }, "shimmer": true })
    );

    assert!(BookDocument::from_json(r#"{ "scenes": [] }"#).unwrap_err().to_string().starts_with("missing \"entities\""));
}

#[test]
fn book_to_skin_preserves_cast_and_hold_order() {
    let book = BookDocument::from_json(BOOK).unwrap();
    let skin = book_to_skin(&book);
    assert_eq!((skin.id.as_str(), skin.name.as_str()), ("the-gull", "The Gull"));
    assert_eq!(skin.effective_runtime_class(), RuntimeClass::Brushwork);
    assert_eq!(skin.passes.len(), 1);
    assert_eq!(skin.passes[0].kind, PassKind::Brushwork);
    let cast: Vec<&str> = skin.layers.iter().map(|layer| layer.id.as_str()).collect();
    assert_eq!(cast, ["sky", "gull", "boat"]);
    assert_eq!(skin.layers[0].extra.get("dots"), Some(&json!(1200)));
    let scenes: Vec<(&str, Option<&str>)> =
        skin.scenes.iter().map(|scene| (scene.id.as_str(), scene.label.as_deref())).collect();
    assert_eq!(scenes, [("scene-1", Some("Dawn")), ("scene-2", Some("Night"))]);
    let holds = &skin.scenes[0].extra["holds"];
    assert_eq!((&holds[0][0], &holds[1][0]), (&json!("sky"), &json!("boat")));
    assert!(skin.validate().problems.is_empty());
}
