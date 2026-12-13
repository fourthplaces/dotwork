//! Stable actor identity across Brushwork scenes: explicit `id:` wins over the authored
//! instance name, and duplicate names / effective hold ids within one scene are clear errors
//! (never silently merged or renamed).

use dotwork_paperclip::{lower_book, lower_book_with_source_map};
use paperclip::{MemoryFileLoader, PcGraph};
use serde_json::Map;

const PRELUDE: &str = r##"
target dotwork/brushwork

/**
 * @id("her")
 */
public component Her {
  render Entity {
    style {
      painting: "her.png"
      stroke: "wet"
    }
  }
}

public component Boat {
  render Entity {
    style {
      painting: "boat.png"
    }
  }
}
"##;

fn graph(book_body: &str) -> PcGraph {
    let src = format!(
        "{PRELUDE}\npublic component StudyBook {{\n  render Book(title: \"Study\") {{\n{book_body}\n  }}\n}}\n"
    );
    let loader = MemoryFileLoader::default().with_file("main.pc", &src);
    PcGraph::load("main.pc", &loader).expect("parse pc")
}

fn hold_ids(book: &dotwork_runtime::schema::book::BookDocument, scene: usize) -> Vec<String> {
    book.scenes[scene]
        .holds
        .as_ref()
        .map(|h| h.0.iter().map(|(id, _)| id.clone()).collect())
        .unwrap_or_default()
}

fn err_of(book_body: &str) -> String {
    lower_book(&graph(book_body), None).expect_err("expected lowering error")
}

#[test]
fn named_appearances_share_explicit_stable_id_across_scenes() {
    let g = graph(
        r#"
    Scene open {
      Her shore(id: "her", at: [0.2, 0.6], size: 0.2)
    }
    Scene later {
      Her deck(id: "her", at: [0.7, 0.4], size: 0.25)
    }
"#,
    );
    let lowered = lower_book_with_source_map(&g, None, &Map::new()).expect("compile");
    assert_eq!(hold_ids(&lowered.book, 0), vec!["her".to_string()]);
    assert_eq!(hold_ids(&lowered.book, 1), vec!["her".to_string()]);
    assert!(lowered.hold_source_ids.contains_key(&(0, "her".to_string())));
    assert!(lowered.hold_source_ids.contains_key(&(1, "her".to_string())));
    assert_ne!(
        lowered.hold_source_ids[&(0, "her".to_string())],
        lowered.hold_source_ids[&(1, "her".to_string())],
        "each scene maps to its own call site"
    );
}

#[test]
fn two_instances_of_one_annotated_component_with_distinct_ids_are_both_kept() {
    let g = graph(
        r#"
    Scene open {
      Her left(id: "her-left", at: [0.2, 0.5])
      Her right(id: "her-right", at: [0.8, 0.5])
    }
"#,
    );
    let book = lower_book(&g, None).expect("compile");
    assert_eq!(hold_ids(&book, 0), vec!["her-left".to_string(), "her-right".to_string()]);
}

#[test]
fn two_unnamed_instances_of_one_component_collide_on_implicit_id() {
    let e = err_of(
        r#"
    Scene open {
      Her(at: [0.2, 0.5])
      Her(at: [0.8, 0.5])
    }
"#,
    );
    assert!(e.contains("duplicate hold id `her`"), "{e}");
    assert!(e.contains("scene open"), "{e}");
}

#[test]
fn duplicate_instance_names_error_even_with_distinct_explicit_ids() {
    let e = err_of(
        r#"
    Scene open {
      Her a(id: "one")
      Her a(id: "two")
    }
"#,
    );
    assert!(e.contains("duplicate instance name `a`"), "{e}");
}

#[test]
fn duplicate_explicit_ids_error() {
    let e = err_of(
        r#"
    Scene open {
      Her a(id: "her")
      Boat b(id: "her")
    }
"#,
    );
    assert!(e.contains("duplicate hold id `her`"), "{e}");
}

#[test]
fn explicit_id_colliding_with_implicit_name_errors() {
    let e = err_of(
        r#"
    Scene open {
      Boat boat
      Her other(id: "boat")
    }
"#,
    );
    assert!(e.contains("duplicate hold id `boat`"), "{e}");
}

#[test]
fn nested_hold_colliding_with_top_level_hold_errors() {
    let e = err_of(
        r#"
    Scene open {
      Her(id: "her")
      Boat boat {
        Her rider(id: "her")
      }
    }
"#,
    );
    assert!(e.contains("duplicate hold id `her`"), "{e}");
}

#[test]
fn empty_explicit_id_errors() {
    let e = err_of(
        r#"
    Scene open {
      Her a(id: "")
    }
"#,
    );
    assert!(e.contains("empty explicit `id`"), "{e}");
}

#[test]
fn non_string_explicit_id_errors() {
    let e = err_of(
        r#"
    Scene open {
      Her a(id: 3)
    }
"#,
    );
    assert!(e.contains("non-string explicit `id`"), "{e}");
}

#[test]
fn scene_extends_allows_single_override_of_inherited_hold() {
    let g = graph(
        r#"
    Scene open {
      Her shore(id: "her", at: [0.2, 0.6], size: 0.2)
      Boat boat(at: [0.5, 0.5])
    }
    Scene later extends open {
      Her deck(id: "her", at: [0.7, 0.4])
    }
"#,
    );
    let book = lower_book(&g, None).expect("compile");
    assert_eq!(hold_ids(&book, 1), vec!["her".to_string(), "boat".to_string()]);
    let her = &book.scenes[1].holds.as_ref().unwrap().0[0].1;
    assert_eq!(her.at, Some([0.7, 0.4]));
    assert_eq!(her.size, Some(0.2), "inherited fields survive a single override");
}

#[test]
fn scene_extends_rejects_two_overrides_of_same_inherited_hold() {
    let e = err_of(
        r#"
    Scene open {
      Her shore(id: "her")
    }
    Scene later extends open {
      Her a(id: "her", at: [0.1, 0.1])
      Her b(id: "her", at: [0.9, 0.9])
    }
"#,
    );
    assert!(e.contains("duplicate hold id `her`"), "{e}");
    assert!(e.contains("scene later"), "{e}");
}

#[test]
fn legacy_alias_fallback_still_derives_hold_id_from_name() {
    let g = graph(
        r#"
    Scene open {
      Her shore
      Boat
    }
"#,
    );
    let book = lower_book(&g, None).expect("compile");
    assert_eq!(hold_ids(&book, 0), vec!["shore".to_string(), "boat".to_string()]);
}
