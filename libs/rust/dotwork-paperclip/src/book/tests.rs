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
