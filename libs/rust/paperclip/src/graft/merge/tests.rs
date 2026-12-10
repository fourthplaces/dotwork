use super::*;
use crate::parser::parse_document;
use crate::serialize::serialize_document;

#[test]
fn merges_concurrent_designer_and_ai_edits_inside_same_component_algebraically() {
    let base_src = r#"
target html

/**
 * @frame(x: 40, y: 40, width: 420, height: 280)
 */
public component PlateCard {
  prop title: string = "Kyoto Pavilion"
  variant mood = daylight | nocturne
  transition daylight <-> nocturne {
duration: 280ms
  }

  render section root {
style {
  display: flex
  flexDirection: column
  padding: 16px
  background: #f6f2ea
}
header masthead {
  style {
    display: flex
    padding: 12px
    color: #171614
  }
  text title
}
div body {
  style {
    padding: 16px
  }
  text "Architectural study"
}
  }
}
"#;
    let designer_src = r#"
target html

/**
 * @frame(x: 40, y: 40, width: 420, height: 280)
 */
public component PlateCard {
  prop title: string = "Kyoto Pavilion"
  prop subtitle: string = "Plate I"
  variant mood = daylight | nocturne
  transition daylight <-> nocturne {
duration: 280ms
  }

  render section root {
style {
  display: flex
  flexDirection: column
  padding: 16px
  background: #f6f2ea
}
header masthead {
  style {
    display: flex
    padding: 24px
    color: #171614
  }
  text title
}
div body {
  style {
    padding: 20px
  }
  text "Architectural study"
}
  }
}
"#;
    let ai_src = r#"
target html

/**
 * @frame(x: 40, y: 40, width: 420, height: 280)
 */
public component PlateCard {
  prop title: string = "Kyoto Pavilion"
  prop badge: string = "Edition 04"
  variant mood = daylight | nocturne
  transition daylight <-> nocturne {
duration: 280ms
  }

  render section root {
style {
  display: flex
  flexDirection: column
  padding: 16px
  background: #f6f2ea
}
header masthead {
  style {
    display: flex
    padding: 12px
    color: #b83724
    borderBottomWidth: 1px
  }
  text title
}
div body {
  style {
    padding: 16px
  }
  text "Architectural study"
}
footer colophon {
  style {
    padding: 8px
  }
  text badge
}
  }
}
"#;

    let base = parse_document(base_src, "plate.pc").unwrap();
    let designer = parse_document(designer_src, "plate.pc").unwrap();
    let ai = parse_document(ai_src, "plate.pc").unwrap();

    let res = merge_pc_documents(&base, &designer, &ai);
    assert!(res.conflicts.is_empty(), "expected 0 conflicts, got: {:?}", res.conflicts);

    let serialized = serialize_document(&res.merged);
    assert!(serialized.contains("prop subtitle: string = \"Plate I\""), "{serialized}");
    assert!(serialized.contains("prop badge: string = \"Edition 04\""), "{serialized}");
    assert!(serialized.contains("padding: 24px"), "lost Designer padding:\n{serialized}");
    assert!(serialized.contains("color: #b83724"), "lost AI color:\n{serialized}");
    assert!(serialized.contains("borderBottomWidth: 1px"), "lost AI border:\n{serialized}");
    assert!(serialized.contains("padding: 20px"), "lost Designer body padding:\n{serialized}");
    assert!(serialized.contains("footer colophon"), "lost AI footer:\n{serialized}");
    assert!(serialized.contains("@frame(x: 40, y: 40, width: 420, height: 280)"), "lost @frame:\n{serialized}");
    assert!(serialized.contains("transition daylight <-> nocturne"), "lost transition:\n{serialized}");
    assert!(parse_document(&serialized, "merged.pc").is_ok(), "merged .pc invalid:\n{serialized}");
}

#[test]
fn resolves_same_property_collision_with_designer_winning_and_exact_conflict_path() {
    let base_src = r#"
target html
public component Hero {
  render div root {
header masthead {
  style {
    padding: 12px
    color: #171614
  }
  text "Title"
}
  }
}
"#;
    let designer_src = r#"
target html
public component Hero {
  render div root {
header masthead {
  style {
    padding: 28px
    color: #171614
  }
  text "Title"
}
  }
}
"#;
    let ai_src = r#"
target html
public component Hero {
  render div root {
header masthead {
  style {
    padding: 8px
    color: #b83724
  }
  text "Title"
}
  }
}
"#;
    let base = parse_document(base_src, "h.pc").unwrap();
    let designer = parse_document(designer_src, "h.pc").unwrap();
    let ai = parse_document(ai_src, "h.pc").unwrap();

    let res = merge_pc_documents(&base, &designer, &ai);
    assert_eq!(res.conflicts.len(), 1, "expected 1 exact conflict: {:?}", res.conflicts);
    assert_eq!(res.conflicts[0].symbol_kind, "style_decl");
    assert_eq!(res.conflicts[0].symbol_name, "Hero.root.masthead.padding");

    let serialized = serialize_document(&res.merged);
    assert!(serialized.contains("padding: 28px"), "{serialized}");
    assert!(serialized.contains("color: #b83724"), "{serialized}");
}
