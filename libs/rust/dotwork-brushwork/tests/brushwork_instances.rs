//! Paperclip book instances: a scene hold's key is a stable instance id and its `of`, when said,
//! names the shared entity definition. Also Paperclip-resolved `palette` recolours.
//!
//! The viewport is 960×720, so one page unit is 960 px and the page centre is (480, 360).

#![forbid(unsafe_code)]

use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::{json, Value};

const W: f64 = 960.0;
const H: f64 = 720.0;
const UNIT: f32 = 960.0;

/// A 100×100 painting with one dot per `[x, y]`, all at palette index 0.
fn painting(dots: &[[f64; 2]]) -> Value {
    json!({
        "width": 100, "height": 100, "palette": ["#ffffff"],
        "x": dots.iter().map(|d| d[0]).collect::<Vec<_>>(),
        "y": dots.iter().map(|d| d[1]).collect::<Vec<_>>()
    })
}

fn engine(book: &Value) -> BrushworkEngine {
    BrushworkEngine::from_book_value(book, 4096).expect("book loads")
}

fn step_still(eng: &mut BrushworkEngine) {
    eng.step(0.0, 1.0 / 60.0, W, H, None, Some(0.0), false);
}

fn step_story(eng: &mut BrushworkEngine, storyboard: f64) {
    eng.step(0.0, 1.0 / 60.0, W, H, None, Some(storyboard), false);
}

fn f32_at(c: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]])
}

/// The instance bytes `id` emitted in the latest step (empty when it emitted none).
fn bytes_of<'a>(eng: &'a BrushworkEngine, id: &str) -> &'a [u8] {
    let idx = eng.entity_index_of(id).unwrap_or_else(|| panic!("{id} is an instance")) as u32;
    let ranges: Vec<_> = eng.entity_ranges().iter().filter(|r| r.entity_index == idx).collect();
    assert!(ranges.len() <= 1, "{id} is drawn at most once a frame");
    match ranges.first() {
        Some(r) => {
            let first = r.first as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES;
            &eng.instance_bytes()[first..first + r.count as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES]
        }
        None => &[],
    }
}

fn count_of(eng: &BrushworkEngine, id: &str) -> usize {
    bytes_of(eng, id).len() / BRUSHWORK_INSTANCE_STRIDE_BYTES
}

/// Head (`px`, `py`), radius and rgba of instance `k` of `id`.
fn stroke(eng: &BrushworkEngine, id: &str, k: usize) -> ([f32; 2], f32, [u8; 4]) {
    let c = &bytes_of(eng, id)[k * BRUSHWORK_INSTANCE_STRIDE_BYTES..][..BRUSHWORK_INSTANCE_STRIDE_BYTES];
    ([f32_at(c, 8), f32_at(c, 12)], f32_at(c, 16), [c[24], c[25], c[26], c[27]])
}

fn near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 1e-3, "{what}: got {got}, want {want}");
}

/// One `tree` definition with two forms; two aliases of it in one scene, one in each form.
fn two_trees() -> Value {
    json!({
        "paintings": {
            "trunk": painting(&[[50.0, 50.0]]),
            "tall": painting(&[[50.0, 50.0], [50.0, 30.0]])
        },
        "entities": { "tree": { "brush": 0.5, "forms": {
            "main": { "painting": "trunk" },
            "tall": { "painting": "tall" }
        } } },
        "scenes": [ { "name": "grove", "holds": {
            "left": { "of": "tree", "at": [-0.3, 0.0], "size": 1.0 },
            "right": { "of": "tree", "as": "tall", "at": [0.3, 0.0], "size": 1.0 }
        } } ]
    })
}

#[test]
fn two_aliases_of_one_definition_each_draw_their_own_variant_where_they_stand() {
    let mut eng = engine(&two_trees());
    let ids = eng.entity_ids();
    assert!(ids.contains(&"left") && ids.contains(&"right"), "hold keys are instance ids: {ids:?}");
    step_still(&mut eng);

    assert_eq!(count_of(&eng, "left"), 1, "left is the main form");
    assert_eq!(count_of(&eng, "right"), 2, "right is the tall form");
    assert_eq!(count_of(&eng, "tree"), 0, "the bare definition is never drawn");
    near(stroke(&eng, "left", 0).0[0], 480.0 - 0.3 * UNIT, "left x");
    near(stroke(&eng, "right", 0).0[0], 480.0 + 0.3 * UNIT, "right x");
    near(stroke(&eng, "left", 0).0[1], 360.0, "left y");
}

#[test]
fn aliases_pick_and_preview_cancel_independently() {
    let mut eng = engine(&two_trees());
    step_still(&mut eng);
    let left_before = bytes_of(&eng, "left").to_vec();
    let right_before = bytes_of(&eng, "right").to_vec();

    fn pick(eng: &BrushworkEngine, x: f32) -> Option<&str> {
        eng.pick_entity(x, 360.0, 2.0).and_then(|i| eng.entity_id(i))
    }
    assert_eq!(pick(&eng, 480.0 - 0.3 * UNIT), Some("left"));
    assert_eq!(pick(&eng, 480.0 + 0.3 * UNIT), Some("right"));
    assert_eq!(pick(&eng, 480.0), None);

    // Preview an edit of `right` only.
    assert!(eng.set_entity_override_by_id("right", 1.0, 1.0, -0.3, 0.0));
    step_still(&mut eng);
    assert_eq!(bytes_of(&eng, "left"), &left_before[..], "left is untouched by right's preview");
    near(stroke(&eng, "right", 0).0[0], 480.0, "right previewed to the centre");
    assert_eq!(pick(&eng, 480.0), Some("right"));
    assert_eq!(pick(&eng, 480.0 + 0.3 * UNIT), None);
    assert_eq!(pick(&eng, 480.0 - 0.3 * UNIT), Some("left"));

    // Cancel restores exactly.
    assert!(eng.clear_entity_override(eng.entity_index_of("right").unwrap()));
    step_still(&mut eng);
    assert_eq!(bytes_of(&eng, "right"), &right_before[..]);
    assert_eq!(bytes_of(&eng, "left"), &left_before[..]);
}

#[test]
fn aliases_of_one_form_keep_independent_trails() {
    // Two still aliases of one form a few pixels apart: a shared trail would ribbon each from
    // the other's place; their own trails keep both resting whole.
    let book = json!({
        "paintings": { "trunk": painting(&[[50.0, 50.0]]) },
        "entities": { "tree": { "forms": { "main": { "painting": "trunk" } } } },
        "scenes": [ { "name": "s", "holds": {
            "near": { "of": "tree", "at": [-0.01, 0.0] },
            "far": { "of": "tree", "at": [0.01, 0.0] }
        } } ]
    });
    let mut eng = engine(&book);
    for _ in 0..3 {
        step_still(&mut eng);
        for id in ["near", "far"] {
            let c = bytes_of(&eng, id);
            assert_eq!((f32_at(c, 0), f32_at(c, 4)), (f32_at(c, 8), f32_at(c, 12)), "{id} rests whole");
        }
    }
}

/// One instance `walker` held as `bird` in the first scene and as `cat` in the second. Both share
/// one painting with different brushes, so the change cross-fades in place. `bird` also has a
/// `perched` form; `cat` has none, so `as: "perched"` on a `cat` hold is `cat`'s own default form.
fn walker_book(second_as: &str) -> Value {
    json!({
        "paintings": {
            "one": painting(&[[50.0, 50.0]]),
            "pair": painting(&[[50.0, 50.0], [60.0, 50.0]])
        },
        "entities": {
            "bird": { "brush": 0.1, "forms": { "main": { "painting": "one" }, "perched": { "painting": "pair" } } },
            "cat": { "brush": 0.9, "forms": { "main": { "painting": "one" } } }
        },
        "scenes": [
            { "name": "a", "holds": { "walker": { "of": "bird", "at": [-0.2, 0.0], "size": 1.0 } } },
            { "name": "b", "holds": { "walker": { "of": "cat", "as": second_as, "at": [0.2, 0.1], "size": 1.0 } } }
        ]
    })
}

#[test]
fn one_instance_continues_across_scenes_as_different_definitions() {
    let mut eng = engine(&walker_book("main"));
    step_story(&mut eng, 0.0);
    let bird_radius = stroke(&eng, "walker", 0).1;
    near(stroke(&eng, "walker", 0).0[0], 480.0 - 0.2 * UNIT, "scene a x");

    // A quarter of the way: one walker, between both places, still drawn as the bird.
    step_story(&mut eng, 0.25);
    let blend = 0.25_f32 * 0.25 * (3.0 - 2.0 * 0.25);
    assert_eq!(count_of(&eng, "walker"), 1);
    assert_eq!(eng.entity_ranges().len(), 1, "one instance, not two fading separately");
    let (head, radius, _) = stroke(&eng, "walker", 0);
    near(head[0], 480.0 + (-0.2 + 0.4 * blend) * UNIT, "mixed x");
    near(head[1], 360.0 + 0.1 * blend * UNIT, "mixed y");
    near(radius, bird_radius, "the bird's brush before half way");

    step_story(&mut eng, 1.0);
    let (head, cat_radius, _) = stroke(&eng, "walker", 0);
    near(head[0], 480.0 + 0.2 * UNIT, "scene b x");
    assert!(cat_radius > bird_radius, "the cat's broader brush after the change");
}

#[test]
fn a_form_name_resolves_only_within_the_definition_that_hold_names() {
    let mut eng = engine(&walker_book("perched"));
    step_story(&mut eng, 1.0);
    assert_eq!(count_of(&eng, "walker"), 1, "cat has no `perched`: its default, never bird's pair");
}

#[test]
fn an_unknown_of_is_skipped_not_resolved_to_another_entity() {
    let book = json!({
        "paintings": { "one": painting(&[[50.0, 50.0]]) },
        "entities": { "real": { "forms": { "main": { "painting": "one" } } } },
        "scenes": [ { "name": "s", "holds": {
            "real": { "at": [0.0, 0.0] },
            "ghost": { "of": "missing", "at": [0.2, 0.0] }
        } } ]
    });
    let mut eng = engine(&book);
    step_still(&mut eng);
    assert_eq!(eng.instance_count(), 1);
    assert_eq!(eng.entity_index_of("ghost"), None);
}

fn palette_book() -> Value {
    json!({
        "paintings": { "flower": {
            "width": 100, "height": 100,
            "palette": ["#ff0000", "#00ff00", "#0000ff"],
            "x": [40, 50, 60], "y": [50, 50, 50], "c": [0, 1, 2], "o": [1.0, 0.5, 1.0]
        } },
        "entities": {
            "flower": { "palette": ["#f0d291"], "forms": { "main": { "painting": "flower" } } },
            "plain": { "forms": { "main": { "painting": "flower" } } }
        },
        "scenes": [ { "name": "s", "holds": {
            "a": { "of": "flower", "at": [-0.3, 0.0] },
            "b": { "of": "flower", "at": [0.0, 0.0], "palette": ["#112233", null, "#445566"] },
            "plain": { "at": [0.3, 0.0] }
        } } ]
    })
}

#[test]
fn palettes_recolour_by_painting_index_hold_over_entity_and_keep_opacity() {
    let mut eng = engine(&palette_book());
    step_still(&mut eng);
    let rgba = |id: &str| (0..3).map(|k| stroke(&eng, id, k).2).collect::<Vec<_>>();

    // Entity palette: index 0 recoloured; unprovided indices keep the painting's.
    assert_eq!(rgba("a"), vec![[0xf0, 0xd2, 0x91, 232], [0, 255, 0, 116], [0, 0, 255, 232]]);
    // Hold over entity; a null entry falls back to the entity's (none here: the painting's).
    assert_eq!(rgba("b"), vec![[0x11, 0x22, 0x33, 232], [0, 255, 0, 116], [0x44, 0x55, 0x66, 232]]);
    // No palette anywhere: the painting's own bytes.
    assert_eq!(rgba("plain"), vec![[255, 0, 0, 232], [0, 255, 0, 116], [0, 0, 255, 232]]);
}

#[test]
fn a_book_without_palettes_or_aliases_is_unchanged_by_saying_of_as_its_own_name() {
    let legacy = json!({
        "paintings": { "p": painting(&[[40.0, 50.0], [60.0, 40.0]]) },
        "entities": {
            "sun": { "brush": 0.3, "forms": { "main": { "painting": "p" } } },
            "hill": { "brush": 0.7, "forms": { "main": { "painting": "p" } } }
        },
        "scenes": [
            { "name": "a", "holds": { "sun": { "at": [0.1, -0.1], "depth": 0.5 }, "hill": { "at": [0.0, 0.2] } } },
            { "name": "b", "holds": { "sun": { "at": [-0.1, -0.2] } } }
        ]
    });
    let mut explicit = legacy.clone();
    for scene in explicit["scenes"].as_array_mut().unwrap() {
        for (key, hold) in scene["holds"].as_object_mut().unwrap() {
            hold["of"] = json!(key);
        }
    }
    let mut a = engine(&legacy);
    let mut b = engine(&explicit);
    assert_eq!(a.entity_ids().len(), 2, "no instance beyond the definitions");
    assert_eq!(a.entity_ids(), b.entity_ids());
    for sb in [0.0, 0.3, 0.7, 1.0] {
        step_story(&mut a, sb);
        step_story(&mut b, sb);
        assert_eq!(a.instance_bytes(), b.instance_bytes(), "storyboard {sb}");
        assert_eq!(a.entity_ranges(), b.entity_ranges());
    }
    step_story(&mut a, 0.0);
    assert_eq!(stroke(&a, "hill", 0).2, [255, 255, 255, 232], "painted colour kept");
}

/// The compiled-gull shape: `entities.gull.forms.main.palette`, plus a second form with its own.
fn form_palette_book() -> Value {
    json!({
        "paintings": { "bird": {
            "width": 100, "height": 100,
            "palette": ["#ff0000", "#00ff00", "#0000ff"],
            "x": [40, 50, 60], "y": [50, 50, 50], "c": [0, 1, 2], "o": [1.0, 0.5, 1.0]
        } },
        "entities": { "gull": { "palette": ["#010101", "#020202", "#030303"], "forms": {
            "main": { "painting": "bird", "palette": ["#434e5a", "#d0d2dc"] },
            "dusk": { "painting": "bird", "palette": ["#a77f29"] }
        } } },
        "scenes": [ { "name": "s", "holds": {
            "gull": { "at": [-0.3, 0.0] },
            "mate": { "of": "gull", "at": [0.0, 0.0], "palette": ["#282f37"] },
            "late": { "of": "gull", "as": "dusk", "at": [0.2, 0.0] },
            "lost": { "of": "gull", "as": "nowhere", "at": [0.3, 0.0] }
        } } ]
    })
}

#[test]
fn form_palettes_resolve_hold_over_form_over_entity_over_painting() {
    let mut eng = engine(&form_palette_book());
    step_still(&mut eng);
    let rgba = |id: &str| (0..3).map(|k| stroke(&eng, id, k).2).collect::<Vec<_>>();

    // Form `main` over entity; the entity fills index 2, which the form leaves unsaid.
    assert_eq!(rgba("gull"), vec![[0x43, 0x4e, 0x5a, 232], [0xd0, 0xd2, 0xdc, 116], [3, 3, 3, 232]]);
    // Hold over form `main`.
    assert_eq!(rgba("mate"), vec![[0x28, 0x2f, 0x37, 232], [0xd0, 0xd2, 0xdc, 116], [3, 3, 3, 232]]);
    // The selected form's own palette.
    assert_eq!(rgba("late"), vec![[0xa7, 0x7f, 0x29, 232], [2, 2, 2, 116], [3, 3, 3, 232]]);
    // An unknown `as` falls back to `main` for its palette exactly as for its painting.
    assert_eq!(rgba("lost"), rgba("gull"));

    // No shared state across books: a fresh book of the same painting is untouched.
    let mut plain = form_palette_book();
    plain["entities"]["gull"] = json!({ "forms": { "main": { "painting": "bird" } } });
    plain["scenes"][0]["holds"] = json!({ "gull": { "at": [0.0, 0.0] } });
    let mut other = engine(&plain);
    step_still(&mut other);
    assert_eq!(
        (0..3).map(|k| stroke(&other, "gull", k).2).collect::<Vec<_>>(),
        vec![[255, 0, 0, 232], [0, 255, 0, 116], [0, 0, 255, 232]]
    );
}

/// Dots at `(60, 50)` (0.1 across) and `(50, 40)` (0.1 up) of a 100×100 painting; size 1, depth 0.2.
fn turn_book(turn: Option<Value>) -> Value {
    let mut hold = json!({ "at": [0.0, 0.0], "size": 1.0, "depth": 0.2 });
    if let Some(turn) = turn {
        hold["turn"] = turn;
    }
    json!({
        "paintings": { "disc": painting(&[[60.0, 50.0], [50.0, 40.0]]) },
        "entities": { "galaxy": { "forms": { "main": { "painting": "disc" } } } },
        "scenes": [ { "name": "Galaxy", "holds": { "galaxy": hold } } ]
    })
}

fn depth_of(eng: &BrushworkEngine, id: &str, k: usize) -> f32 {
    f32_at(&bytes_of(eng, id)[k * BRUSHWORK_INSTANCE_STRIDE_BYTES..], 20)
}

#[test]
fn a_static_hold_turn_foreshortens_across_and_upright_like_web_set_of() {
    // Unsaid, empty and unusable turns keep the bytes exactly.
    let mut bare = engine(&turn_book(None));
    step_still(&mut bare);
    for nothing in [json!([]), json!([{ "axis": "sideways", "angle": 1.0 }])] {
        let mut eng = engine(&turn_book(Some(nothing)));
        step_still(&mut eng);
        assert_eq!(eng.instance_bytes(), bare.instance_bytes());
    }

    // About "upright" (a door): 0.1 across goes to 0.1·cos a across and −0.1·sin a deep.
    let a = 0.5_f32;
    let mut door = engine(&turn_book(Some(json!({ "axis": "upright", "angle": a }))));
    step_still(&mut door);
    near(stroke(&door, "galaxy", 0).0[0], 480.0 + 0.1 * a.cos() * UNIT, "upright across");
    near(stroke(&door, "galaxy", 0).0[1], 360.0, "upright down");
    near(depth_of(&door, "galaxy", 0), 0.2 - 0.1 * a.sin(), "upright deep");

    // About "across": 0.1 up foreshortens to 0.1·cos a up and goes −0.1·sin a deep.
    let mut lean = engine(&turn_book(Some(json!([{ "axis": "across", "angle": a }]))));
    step_still(&mut lean);
    near(stroke(&lean, "galaxy", 1).0[0], 480.0, "across across");
    near(stroke(&lean, "galaxy", 1).0[1], 360.0 - 0.1 * a.cos() * UNIT, "across down");
    near(depth_of(&lean, "galaxy", 1), 0.2 - 0.1 * a.sin(), "across deep");

    // The Galaxy list, the first said first: across, then upright (web `after(upright, across)`).
    let (b, c) = (0.72_f32, 0.18_f32);
    let mut both = engine(&turn_book(Some(json!([
        { "angle": b, "axis": "across" }, { "angle": c, "axis": "upright" }
    ]))));
    step_still(&mut both);
    // (0, −0.1, 0) → across: (0, −0.1·cos b, z = −0.1·sin b) → upright: x = z·sin c, z' = z·cos c.
    let z = -0.1 * b.sin();
    near(stroke(&both, "galaxy", 1).0[0], 480.0 + z * c.sin() * UNIT, "both across");
    near(stroke(&both, "galaxy", 1).0[1], 360.0 - 0.1 * b.cos() * UNIT, "both down");
    near(depth_of(&both, "galaxy", 1), 0.2 + z * c.cos(), "both deep");
}
