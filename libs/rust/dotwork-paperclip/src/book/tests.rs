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

    // 6. Stage A5 regressions:
    //    - `Book { style { ground: #fff, paper: 0.4, glow: 0.2 } }` writes ONLY to `book.look` (zero root keys!).
    //    - Inline `Entity { style { at, size, depth, shape, color: #fff, material, pinBottom } }` keeps
    //      placement off `Entity`/`painting` (zero double-size), expands `#fff` -> `#ffffff`, keeps
    //      `material`/`pinBottom` at entity root.
    //    - `Scene` declared BEFORE `Entity` works via two-pass lowering; `Scene extends` preserves `dots`/`brush`.
    let a5_src = r##"
target dotwork/brushwork
public component A5Book {
  render Book(title: "A5") {
    style {
      ground: #fff
      paper: 0.4
      glow: 0.2
    }
    Scene s1(name: "One") {
      Hold late_orb(at: [0.3, 0.4], size: 0.25)
      Entity actor {
        style {
          shape: "sphere"
          color: #fff
          material: "solid"
          pinBottom: true
          at: [0.5, 0.5]
          size: 0.4
          depth: 0.2
        }
      }
    }
    Scene s2 extends s1(name: "Two") {
      Entity actor(dots: 300, brush: 0.9)
    }
    Entity late_orb(shape: "sphere", color: #0f8)
  }
}
"##;
    let a5_loader = MemoryFileLoader::default().with_file("a5.pc", a5_src);
    let a5_graph = PcGraph::load("a5.pc", &a5_loader).expect("parse a5 pc");
    let a5_book = lower_book(&a5_graph, None).expect("compile a5 book");
    assert!(a5_book.unknown.get("ground").is_none(), "Book style must NOT mirror onto book root");
    assert!(a5_book.unknown.get("paper").is_none(), "Book style must NOT mirror onto book root");
    assert!(a5_book.unknown.get("glow").is_none(), "Book style must NOT mirror onto book root");
    assert_eq!(a5_book.unknown["look"]["ground"], serde_json::json!([255, 255, 255]));
    assert_eq!(a5_book.unknown["look"]["paper"], serde_json::json!(0.4));

    let actor = a5_book.entities.get("actor").expect("actor");
    assert!(actor.unknown.get("at").is_none(), "style at must not leak onto entity");
    assert!(actor.unknown.get("depth").is_none(), "style depth must not leak onto entity");
    assert_eq!(actor.unknown.get("material"), Some(&serde_json::json!("solid")));
    assert_eq!(actor.unknown.get("pinBottom"), Some(&serde_json::json!(true)));
    let actor_main = actor.unknown["forms"]["main"].as_object().expect("actor main form");
    assert!(actor_main.get("material").is_none(), "material stays at entity root for JS bookOf");
    assert!(actor_main.get("pinBottom").is_none(), "pinBottom stays at entity root for JS bookOf");
    assert!(actor_main["painting"].get("size").is_none(), "hold style size must not double-apply to painting");
    assert_eq!(actor_main["painting"]["colours"], serde_json::json!(["#ffffff"]));

    let s1_actor = a5_book.scenes[0].hold("actor").expect("s1 actor hold");
    assert_eq!(s1_actor.size, Some(0.4));
    assert_eq!(s1_actor.depth, Some(0.2));
    let s2_actor = a5_book.scenes[1].hold("actor").expect("s2 actor hold");
    assert_eq!(s2_actor.unknown.get("dots"), Some(&serde_json::json!(300)));
    assert_eq!(s2_actor.unknown.get("brush"), Some(&serde_json::json!(0.9)));

    let a5_val = serde_json::to_value(&a5_book).expect("a5 value");
    let a5_gaps = dotwork_brushwork::native_gaps(&a5_val, |_| None);
    assert!(a5_gaps.is_empty(), "A5 native book must have 0 gaps, got: {a5_gaps:?}");

    // Unknown `Hold` target must fail closed instead of minting a phantom entity.
    let bad_hold_src = r##"
target dotwork/brushwork
public component BadHold {
  render Book(title: "Bad") {
    Scene s1 { Hold nonexistent(at: [0.5, 0.5], size: 0.3) }
  }
}
"##;
    let bh_loader = MemoryFileLoader::default().with_file("bad.pc", bad_hold_src);
    let bh_graph = PcGraph::load("bad.pc", &bh_loader).expect("parse bad hold");
    assert!(lower_book(&bh_graph, None).is_err(), "unknown Hold must fail lowering");

    // Unknown `Hold` carrying an `override` block must STILL fail closed (never bypass via structural override).
    let bad_hold_ov_src = r##"
target dotwork/brushwork
public component BadHoldOv {
  render Book(title: "BadOv") {
    Scene s1 {
      Hold nonexistent(at: [0.5, 0.5], size: 0.3) {
        override body { style { alpha: 0.5 } }
      }
    }
  }
}
"##;
    let bhov_loader = MemoryFileLoader::default().with_file("bad_ov.pc", bad_hold_ov_src);
    let bhov_graph = PcGraph::load("bad_ov.pc", &bhov_loader).expect("parse bad hold ov");
    assert!(lower_book(&bhov_graph, None).is_err(), "unknown Hold with override must fail lowering");

    // `book_to_pc` round-trips root `transparent: true`, `roleDefaults`, and `tokenBindings` cleanly!
    let mut tr_book = a5_book.clone();
    tr_book.unknown.insert("transparent".to_string(), serde_json::json!(true));
    tr_book.unknown.insert(
        "roleDefaults".to_string(),
        serde_json::json!({ "accent": "#e8c47a", "sky": "#1b2845" }),
    );
    tr_book.unknown.insert(
        "tokenBindings".to_string(),
        serde_json::json!({ "accent": "palette-gold" }),
    );
    let emitted_pc = paperclip::serialize_document(&super::book_to_pc(&tr_book));
    let rt_loader = MemoryFileLoader::default().with_file("rt.pc", emitted_pc);
    let rt_graph = PcGraph::load("rt.pc", &rt_loader).expect("parse emitted pc");
    let rt_book = lower_book(&rt_graph, None).expect("re-lower emitted pc");
    assert_eq!(rt_book.unknown.get("transparent"), Some(&serde_json::json!(true)));
    assert!(
        rt_book.unknown.get("look").and_then(|v| v.get("transparent")).is_none(),
        "transparent must stay on book root, not book.look"
    );
    assert_eq!(
        rt_book.unknown.get("roleDefaults").and_then(|v| v.get("accent")),
        Some(&serde_json::json!("#e8c47a")),
        "roleDefaults must survive book_to_pc -> lower_book round-trip"
    );
    assert_eq!(
        rt_book.unknown.get("roleDefaults").and_then(|v| v.get("sky")),
        Some(&serde_json::json!("#1b2845"))
    );
    assert_eq!(
        rt_book.unknown.get("tokenBindings").and_then(|v| v.get("accent")),
        Some(&serde_json::json!("palette-gold")),
        "canonical tokenBindings must survive book_to_pc -> lower_book round-trip idempotently"
    );
}
