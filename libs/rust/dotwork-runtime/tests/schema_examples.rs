//! ExampleTests.swift, ported (the parts that don't need a Metal device): every example look in the
//! repo reads, validates with its own node view and with the fallback one, and its boards' canvases
//! point at look folders that open.

mod common;

use dotwork_runtime::schema::{GraphSpec, Look, LookValidator};

#[test]
fn the_repo_has_the_five_example_looks() {
    assert_eq!(common::example_looks(), ["pop", "poster", "screen", "specks", "tide"]);
}

#[test]
fn every_example_loads_and_has_no_problems() {
    for name in common::example_looks() {
        let folder = common::examples().join(&name);
        let look = common::load_look(&folder).unwrap_or_else(|error| panic!("{name}: {error}"));
        let graph = common::load_graph(&folder).unwrap_or_else(|error| panic!("{name}/graph.json: {error}"));
        assert_eq!(LookValidator::problems(&look, graph.as_ref()), Vec::<String>::new(), "{name}");
        let fallback = GraphSpec::fallback(&look);
        assert_eq!(LookValidator::problems(&look, Some(&fallback)), Vec::<String>::new(), "{name} (fallback graph)");
        // Nothing in an example is a key this build doesn't know, so nothing rides along in `unknown`.
        assert!(look.unknown.is_empty(), "{name}: {:?}", look.unknown);
        assert!(look.dials.iter().all(|dial| dial.unknown.is_empty()), "{name}");
    }
}

#[test]
fn every_board_canvas_opens_its_look() {
    for path in common::example_boards() {
        let board = common::load_board(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let folder = path.parent().expect("board folder");
        for canvas in &board.canvases {
            let Some(look) = &canvas.look else { continue };
            let look_folder = folder.join(look);
            if let Err(error) = common::load_look(&look_folder) {
                panic!("{} {}: {error}", path.display(), canvas.id);
            }
        }
    }
}

#[test]
fn example_looks_write_back_what_they_read() {
    for name in common::example_looks() {
        let path = common::examples().join(&name).join("look.json");
        let raw = common::read_value(&path);
        let look = Look::from_json(&common::read(&path)).unwrap();
        common::assert_same_json(&look.to_value(), &raw);
        assert_eq!(Look::from_json(&look.to_json()).unwrap(), look, "{name}");
    }
}

#[test]
fn example_graphs_write_back_what_they_read() {
    for name in common::example_looks() {
        let path = common::examples().join(&name).join("graph.json");
        if !path.is_file() {
            continue;
        }
        let raw = common::read_value(&path);
        let graph = GraphSpec::from_json(&common::read(&path)).unwrap();
        let written = serde_json::to_value(&graph).unwrap();
        // A node may leave out `title` (its id) and `dials` (none); both are written.
        let mut expected = raw.clone();
        for node in expected["nodes"].as_array_mut().unwrap() {
            let fields = node.as_object_mut().unwrap();
            let id = fields["id"].clone();
            fields.entry("title").or_insert(id);
            fields.entry("dials").or_insert_with(|| serde_json::json!([]));
        }
        common::assert_same_json(&written, &expected);
    }
}
