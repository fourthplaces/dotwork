//! Unit tests for `dotwork-paperclip::book` lowering & reverse emission.

use super::lower_book;
use paperclip::{MemoryFileLoader, PcGraph};

#[test]
fn brushwork_empty_and_partial_variants_inherit_base_form_cleanly() {
    let src = r##"
target dotwork/brushwork

public component TheBoat {
  variant stormy
  variant tintOnly
  variant badge

  render Entity {
style {
  painting: "boat.png"
  palette: ["#1e3a5f", "#f5e6c8"]
  stroke: "wet"
}
style variant tintOnly {
  palette: ["#ff5500", "#ffd166"]
}
style variant badge {
  body: { shape: "circle" }
}
  }
}

public component OceanBook {
  render Book(title: "Ocean") {
Scene open {
  TheBoat boat(at: [0.5, 0.5], size: 0.3)
}
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("main.pc", src);
    let graph = PcGraph::load("main.pc", &loader).expect("parse pc");
    let book = lower_book(&graph, None).expect("compile book");
    let boat = book.entities.get("boat").expect("boat entity");
    let forms = boat
        .unknown
        .get("forms")
        .and_then(|v| v.as_object())
        .expect("forms map");

    // 1. Base form
    let main = forms.get("main").and_then(|v| v.as_object()).expect("main form");
    assert_eq!(main.get("stroke").and_then(|v| v.as_str()), Some("wet"));
    assert!(main.contains_key("painting"));
    assert!(main.contains_key("palette"));

    // 2. Empty newly-added variant (`variant stormy`) inherits full base_form cleanly
    let stormy = forms.get("stormy").and_then(|v| v.as_object()).expect("stormy form emitted");
    assert_eq!(stormy.get("stroke").and_then(|v| v.as_str()), Some("wet"));
    assert_eq!(stormy.get("palette"), main.get("palette"));
    assert!(stormy.contains_key("painting"), "empty variant must inherit painting");

    // 3. Partial variant (`tintOnly`) inherits painting + stroke while overriding palette
    let tint_only = forms.get("tintOnly").and_then(|v| v.as_object()).expect("tintOnly form");
    assert_eq!(tint_only.get("stroke").and_then(|v| v.as_str()), Some("wet"));
    assert_ne!(tint_only.get("palette"), main.get("palette"));
    assert!(tint_only.contains_key("painting"), "partial variant must inherit painting");

    // 4. Geometry-switching variant (`badge`) swaps `painting` -> `body` cleanly without conflict
    let badge = forms.get("badge").and_then(|v| v.as_object()).expect("badge form");
    assert!(badge.contains_key("body"));
    assert!(!badge.contains_key("painting"), "body variant should drop superseded painting");
    assert_eq!(badge.get("stroke").and_then(|v| v.as_str()), Some("wet"));
}

#[test]
fn shorthand_lowering_preserves_params_converts_spin_handles_book_entity_hold_and_semantic_kinds() {
    let src = r##"
target dotwork/brushwork

public component SpinGalaxy {
  render Entity(kind: "galaxy") {
    style {
      arms: 4
      spin: { axis: [0.2, 0.9, 0.3], speed: 0.08 }
      ink: #ffd166
    }
  }
}

public component DeepSea {
  render Entity(kind: "landscape") {
    style {
      horizon: 0.68
      color: #104060
    }
  }
}

public component StageBook {
  render Book(title: "StageA4") {
    Entity orb(shape: "sphere", color: #52ffd8)
    Scene main(name: "Main") {
      Hold orb(at: [0.5, 0.5], size: 0.4)
      Entity knot(kind: "torus knot", winds: 5, loops: 7, color: #ff8844, at: [0.25, 0.5], size: 0.3)
      SpinGalaxy gal(at: [0.75, 0.25], size: 0.28)
      DeepSea sea(at: [0.5, 0.8], size: 1.0)
    }
  }
}
"##;
    let loader = MemoryFileLoader::default().with_file("main.pc", src);
    let graph = PcGraph::load("main.pc", &loader).expect("parse pc");
    let book = lower_book(&graph, None).expect("compile book");

    // 1. Book-level `Entity orb` + `Hold orb` lowers cleanly into a native sphere with 0 leaks.
    let orb = book.entities.get("orb").expect("orb entity");
    let orb_paint = orb.unknown["forms"]["main"]["painting"].as_object().expect("orb painting");
    assert_eq!(orb_paint["shape"], "ball");
    assert_eq!(orb_paint["colours"], serde_json::json!(["#52ffd8"]));
    let orb_hold = book.scenes[0].hold("orb").expect("orb hold");
    assert_eq!(orb_hold.size, Some(0.4));
    assert!(orb_hold.unknown.is_empty(), "Hold orb must not leak unknown keys: {:?}", orb_hold.unknown);

    // 2. Inline `Entity knot` preserves `winds`/`loops`, keeps `size` on hold, leaks 0 entity keys onto hold.
    let knot = book.entities.get("knot").expect("knot entity");
    let knot_paint = knot.unknown["forms"]["main"]["painting"].as_object().expect("knot painting");
    assert_eq!(knot_paint["shape"], "torus knot");
    assert_eq!(knot_paint["winds"], serde_json::json!(5));
    assert_eq!(knot_paint["loops"], serde_json::json!(7));
    assert_eq!(knot_paint["colours"], serde_json::json!(["#ff8844"]));
    let knot_hold = book.scenes[0].hold("knot").expect("knot hold");
    assert_eq!(knot_hold.size, Some(0.3));
    assert!(knot_hold.unknown.is_empty(), "inline Entity must not leak keys onto hold: {:?}", knot_hold.unknown);

    // 3. `SpinGalaxy` converts `spin.speed` -> `spin.duration` (never emits invalid JS `speed` key).
    let gal = book.entities.get("gal").expect("gal entity");
    let gal_spin = gal.unknown["forms"]["main"]["spin"].as_object().expect("gal spin");
    assert!(gal_spin.get("speed").is_none(), "spin.speed must be converted to duration");
    assert_eq!(gal_spin["duration"], serde_json::json!(20.0));
    assert_eq!(gal.unknown["forms"]["main"]["painting"]["arms"], serde_json::json!(4));

    // 4. Semantic `kind: "landscape"` does NOT fabricate an invalid `painting.shape = "landscape"`.
    let sea = book.entities.get("sea").expect("sea entity");
    assert!(sea.unknown.get("forms").is_none(), "semantic landscape must not fabricate invalid shape form");

    // 5. Native-only subset (orb + knot) has ZERO native_gaps!
    let native_only_src = r##"
target dotwork/brushwork
public component NativeBook {
  render Book(title: "Native") {
    Entity orb(shape: "sphere", color: #52ffd8)
    Scene main(name: "Main") {
      Hold orb(at: [0.5, 0.5], size: 0.4)
      Entity knot(kind: "torus knot", winds: 5, loops: 7, color: #ff8844, at: [0.25, 0.5], size: 0.3)
    }
  }
}
"##;
    let nloader = MemoryFileLoader::default().with_file("native.pc", native_only_src);
    let ngraph = PcGraph::load("native.pc", &nloader).expect("parse native pc");
    let nbook = lower_book(&ngraph, None).expect("compile native book");
    let nval = serde_json::to_value(&nbook).expect("book value");
    let gaps = dotwork_brushwork::native_gaps(&nval, |_| None);
    assert!(gaps.is_empty(), "expected 0 native_gaps, got: {gaps:?}");
}
