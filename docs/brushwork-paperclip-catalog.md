# Paperclip syntax for Brushwork authors

A compatibility catalog for `target dotwork/brushwork`. For each Paperclip form it says whether it parses, whether it validates against the Brushwork schema, whether `book.rs` lowers it into the Book, and which host draws it. The generated [Brushwork syntax reference](brushwork-syntax-reference.md) lists the keys, functions, builtins, drivers and triggers the schema declares. Open style maps and extra args can carry more, so that list is not exhaustive. The language card is [paperclip-llms.txt](paperclip-llms.txt), and it defines type names such as `color`, `length`, `number`, `string` and `bool`. Working examples live in [boat-voyage](../examples/paperclip/boat-voyage/pc/).

## Quick start

Save this next to `brushwork.pc` in [boat-voyage/pc](../examples/paperclip/boat-voyage/pc/). Both scenes place the bird under the same instance key `her`, so the second scene carries the first scene's bird to a new pose and placement instead of drawing a new one. The `change` on the second scene picks the passage between them.

```pc
target dotwork/brushwork

import "./brushwork.pc" as ocean

public component Flight {
  render Book(title: "Flight", change: ocean.motion.wind) {
    Scene glide(name: "Glide") {
      ocean.TheBird her(gliding: true, at: [0, -0.05], size: 0.8)
    }
    Scene lift(name: "Lift", change: ocean.motion.swirl) {
      ocean.TheBird her(lifting: true, at: [0.1, -0.1], size: 0.7)
    }
  }
}
```

[brushwork_syntax_roundtrip.rs](../libs/rust/dotwork-paperclip/tests/brushwork_syntax_roundtrip.rs) converts a Book back to `.pc`, reparses it and lowers it again. It compares the semantic fields it tests, such as hold overrides, named presets, poses and backplate fields. It does not preserve the author's original syntax, grouping or comments.

## Where each claim comes from

| Stage | Source | Tests |
|---|---|---|
| Language card | [spec.rs](../libs/rust/paperclip/src/spec.rs) | `spec.rs` unit tests |
| Parser and AST | [parser.rs](../libs/rust/paperclip/src/parser.rs), [ast.rs](../libs/rust/paperclip/src/ast.rs) | [paperclip/tests](../libs/rust/paperclip/tests/) |
| Types, graph, validation | [typecheck.rs](../libs/rust/paperclip/src/typecheck.rs), [semantic.rs](../libs/rust/paperclip/src/semantic.rs), [resolver.rs](../libs/rust/paperclip/src/resolver.rs), [overrides.rs](../libs/rust/paperclip/src/overrides.rs) | same |
| Brushwork target schema | [schema.rs](../libs/rust/dotwork-paperclip/src/schema.rs) | [end_to_end.rs](../libs/rust/dotwork-paperclip/tests/end_to_end.rs), [brushwork_syntax.rs](../libs/rust/dotwork-paperclip/tests/brushwork_syntax.rs), [brushwork_syntax_roundtrip.rs](../libs/rust/dotwork-paperclip/tests/brushwork_syntax_roundtrip.rs) |
| Lowering to Book | [book.rs](../libs/rust/dotwork-paperclip/src/book.rs) | [brushwork_sprite_variants.rs](../libs/rust/dotwork-paperclip/tests/brushwork_sprite_variants.rs), [brushwork_identity.rs](../libs/rust/dotwork-paperclip/tests/brushwork_identity.rs), [voyage_layers.rs](../libs/rust/dotwork-paperclip/tests/voyage_layers.rs) |
| Rust draw | [brushwork.rs](../libs/rust/dotwork-runtime/src/brushwork.rs), [passage.rs](../libs/rust/dotwork-runtime/src/brushwork/passage.rs) | unit tests in `brushwork.rs`, [brushwork_transitions.rs](../libs/rust/dotwork-runtime/tests/brushwork_transitions.rs) |
| JS host draw | [said.js](../libs/particle-shapes/src/said.js), [web player engine](../libs/player/src/engines/brushwork.ts) | [particle-shapes/test](../libs/particle-shapes/test/) |

## Status legend

| Mark | Meaning |
|---|---|
| **Parse** | The parser accepts it. |
| **Validates** | Passes the graph, type and Brushwork schema checks. A form can parse and still fail here. |
| **Book** | `book.rs` writes it into Book JSON. |
| **Rust** | The Rust runtime reads it when it steps the Book. |
| **JS** | The particle-shapes host reads it in Studio and the web player. |
| **Other** | Belongs to another target such as `html`, `swiftui` or `compose`. |

A key reaching a host is not proof that both hosts draw it the same way. Compare in the [rust-comparison](../libs/particle-shapes/examples/rust-comparison/README.md) gallery.

## File roles

| Role | Shape | Brushwork use |
|---|---|---|
| TokenFile | No `target`, no components | Palettes and colors, for example [passage-theme.pc](../examples/paperclip/boat-voyage/pc/passage-theme.pc). |
| StyleLibrary | `target`, no components | `public style` and `public trigger` only. |
| Canvas | `target dotwork/brushwork` with components | The Book, its scenes and the cast. |

## Top-level declarations

| Form | Status | Notes |
|---|---|---|
| `target dotwork/brushwork` | Parse, Validates, Book | Required for Canvas files. Omitted in token files. |
| `import "./x.pc" as ns` | Parse, Validates, Book | Imports only `public` declarations. `cast.Gull her(...)` works across files. |
| `public` | Parse, Validates | Marks a declaration importable. Write `public`, never `export`. |
| `type Name = ...` | Parse, Validates | Records, `T[]`, tuples, unions, optionals and aliases type props. Never emitted. |
| `token`, `token { group }` | Parse, Validates, Book | Resolved to literals at lowering. |
| `variant mode` and `token variant mode { ... }` | Parse, Validates | Document theme modes. `book.rs` does not evaluate them, so each scene names its tokens directly. |
| `font` | Parse, Validates | Brushwork draws no text. |
| `namespace ns { ... }` | Parse, Validates, Book | Names resolve. `namespace motion { transition ... }` presets become `book.changes`. |
| `style name [extends a, b]` | Parse, Validates, Book | Mixins merge into the instance style before lowering. |
| `trigger name { ... }` | Parse, Validates | Not lowered. The schema lists `tap`, `cue("…")`, `scene("…")` and `true`. Call forms such as `cue("lift")` and `scene(name: "flight")` parse with positional or named arguments. See the variant trigger row. |
| `transition name { ... }` | Parse, Validates, Book | Named preset referenced as `change: motion.wind`. |
| `component Name [implements T]` | Parse, Validates, Book | Becomes an entity definition when it renders `Entity`, or the book when it renders `Book`. |
| Top-level frame `<Tag> name(...)` | Parse | A Studio artboard. Use a `Book` component instead. |
| `script(src, target)` | Parse | Not lowered for Brushwork. |

## Values and annotations

| Form | Status | Notes |
|---|---|---|
| Literals | Parse, Validates, Book | `#rgb`, `#rrggbb`, strings, bools, numbers, `[a, b]`, `{ k: v }`. |
| Units | Parse, Validates, Book | Use seconds for plain numbers. `400ms`, `0.4s` and `0.4` compile to the same timing in transitions, `duration` on `Scene`, `Bone`, `Swing`, `Flow`, `Arrow` and `Effect`, and `parallaxDuration` on `Backplate`. Rust playback ignores scene duration. Use plain numbers for positions and sizes. |
| Ranges `25..80` | Parse, Validates | Used by prop constraints and controls. |
| Token refs | Parse, Validates, Book | Bare `theme.gull.slate`. `var(t.x)` is also accepted. |
| `asset(...)` as `painting` | Parse, Validates, Book | `resolve_painting_expr` in `book.rs` lowers it to a painting key. `asset("paintings/x.json")` becomes `"x"`, and `asset("sources/boat.png", layer: "subject")` becomes `"src.boat.subject"`. It resolves a key only and samples nothing. A key with no matching painting may silently draw nothing. Authored `paintings` keys on the `Book` win over a nonempty `existing_paintings` map, which only fills missing keys. `book_to_pc` drops the painting payload. |
| Builtins `clamp`, `lerp`, `mix`, `min`, `max`, `round`, `calc`, `shade`, `tint`, `darken` | Parse, Validates, Book | Evaluated at lowering. |
| `select(...)`, `prefer(...)`, `glass(...)`, `icon(...)` | Parse, Validates | Generic multi-target fallbacks. Do not rely on them in a Book. |
| `/** ... */` docco with `@id("x")` | Parse, Validates, Book | `@id` sets the stable entity id. |
| Docco `@control`, `@min`, `@max`, `@step`, `@sweet`, `@range`, `@unit`, `@row`, `@group`, `@role`, `@hidden` | Parse, Validates | Inspector metadata only. |
| `// pc-allow(rule): reason` | Parse | Silences one lint. Kept on round-trip formatting. |

## Component anatomy

| Form | Status | Notes |
|---|---|---|
| `prop name: T = default where { ... }` | Parse, Validates, Book | Props feed style evaluation. `where` constraints drive Studio controls only. |
| `prop namespace ns { prop ... }` | Parse, Validates, Book | Values resolve as `ns.prop` like any other prop. |
| `variant group = a \| b \| c [default b]` | Parse, Validates, Book, Rust, JS | Exclusive pose group. See [Sprite variants](#sprite-variants). |
| `variant a` (boolean) | Parse, Validates, Book, Rust, JS | Boolean pose. |
| `variant x trigger { ... }` | Parse | `cue("lift")`, `scene("flight")` and `true` parse. Parsing switches no pose and nothing dispatches triggers at runtime. Select the pose explicitly on each instance, as in `Moth moth(lift: true)`. |
| `style variant a { ... }` | Parse, Validates, Book | Becomes the form `a`. |
| `style variant a + b, c` | Parse, Validates, partial Book | A hold shows one form. The combo `a + b` is ignored, but `c` still becomes a form. |
| `transition * -> enter`, `* -> exit` | Parse, Validates, Book, Rust, JS | Lowers to the entity phase rules. `extends preset { ... }` merges and local keys win. |
| `transition a <-> b`, `a -> b` | Parse, Validates, Book | Lowers as the entity `change`. It is not keyed to the pose pair. |
| `transition ... on trig` | Parse, Validates | The `on` trigger is dropped. |
| `blend driver { 0: a, 1: b }` | Parse, Validates | Not lowered. Nothing scrubs poses at runtime. |
| `render <Tag> [name]` | Parse, Validates, Book | The book component renders `Book` with `Scene` children. Reusable cast components render `Entity` or `Thread`. Name the root, as in `render Entity hull`, only when an instance overrides it. |

## Render tree

| Form | Status | Notes |
|---|---|---|
| Element with args and `style { }` | Parse, Validates, Book | Args and base style merge into the hold or entity. |
| Instance `Comp name(args)` | Parse, Validates, Book | `name` is the hold key unless `id:` is given. |
| `Scene child extends base` | Parse, Validates, Book | The child scene inherits the base holds and overrides by key. |
| `omit name` | Parse, Book | Parses to `Remove(id: "name")` and drops an inherited hold. |
| `override a.b { style, text, args }` | Parse, Validates, partial Book | `override hull { variant calm }` on a named render root selects a pose. Other overrides follow generic resolution. |
| `slot`, `insert` | Parse, Validates | No Book slots. |
| `text` | Parse | Brushwork elements are not text containers. |
| Control flow | none | The parser has no `if` or `repeat`. Write explicit holds per scene. |
| `style "::…"`, `style global "…"` | Other | CSS forms. |

## Instance arguments

This is a lookup for the 2 common and 50 Brushwork args listed in [brushwork-syntax-reference.md](brushwork-syntax-reference.md). It adds no syntax. These args are placements on an instance such as `cast.Gull her(at: [0, -0.05])`. They are not form or entity fields. Prop and variant names such as `pose:` or `gliding:` are consumed first, and only the remaining keys are read as placements.

| Group | Args | What reads them |
|---|---|---|
| Rust hold | `id`, `as`, `at`, `size`, `depth`, `alpha`, `turn`, `order`, `palette`, `tint` | [brushwork.rs](../libs/rust/dotwork-runtime/src/brushwork.rs) reads these at the top level of a hold. `id` is the hold key. `tint` lowers to `palette`. `turn` takes an object or list with axes `across`, `upright` and `depth`, or a 3-vector, with angles in radians. |
| Rust hold transition | `change`, `enter`, `exit` | Each maps to the hold's `transition` for that phase. |
| JS placing | `on`, `stretch`, `follows`, `swing`, `still`, `spin`, `stroke`, `runs`, `body`, `density`, `brush`, `solid`, `dots`, `arrows`, `flows`, `curve`, `faces`, `under` | `SAYS.placing` in `said.js`. `follows` places a `Thread`. Rust ignores `on`. |
| Same name, different field | `runs`, `swing`, `brush` | Rust reads `runs` and `swing` from the form and `brush` from the entity. A direct hold arg of the same name does not replace them. |
| Schema only | `mode`, `scale`, `opacity`, `behind`, `inFrontOf`, `rides`, `look`, `facing`, `stay`, `from`, `into`, `form`, `paint`, `only`, `arc`, `move`, `duration`, `returns`, `lift`, `shift`, `z` | Validation accepts these but no renderer support is claimed. Prefer `depth` over `z` and `alpha` over `opacity`. For `move`, `duration` and `returns`, use an `Effect` child. |

Rust ignores nested children of an instance and any other extra keys.

## Brushwork elements

Registered in `brushwork_target_schema()`. Unknown tags fail validation. `Path` is not registered even though `book.rs` would read it as an `Arrow`.

| Tag | Book | Rust | JS | Notes |
|---|---|---|---|---|
| `Book` | yes | `change` | yes | `transparent` is honored by JS only. |
| `Scene` | yes | `ground`, `holds`, `change` | yes | `look`, `paper`, `wind` and `duration` are not read by Rust. |
| `Backplate` | yes | motion only | yes | JS renders the texture. For each painted instance Rust takes the first backplate with a matching id and applies its drift, opacity, parallax, sway, pulse, wrap and visibility. It never decodes images. |
| `Entity` | yes | yes | yes | Rust reads the shown form's sampled painting key, palette, brush, swing, runs and arrows. It does not read body shape or nested child holds. `paint.as` sets how much paint the JS host lays down, while the hold's flag or `as:` sets the actual pose. |
| `Flow` | yes | no | yes | Rust ignores `flows`. |
| `Arrow` | yes | `path`, `swirl`, `speed`, `reach` | yes | See [path.rs](../libs/rust/dotwork-runtime/src/brushwork/path.rs) and [stream.rs](../libs/rust/dotwork-runtime/src/brushwork/stream.rs). |
| `Bone` | yes | yes | yes | Lowers to `swing` per form. Pose-only bones use `style variant x { ... }`. |
| `Swing` | yes | yes | yes | Registered alias of `Bone`. |
| `Joint` | yes | yes | yes | At most two `Joint` children under a `Bone` or `Swing`. Bones do not nest. |
| `Thread` | yes | no | yes | Ribbon between sibling holds. |
| `Effect` | yes | yes | yes | Per hold. Rust keeps `move: [x, y, z?]`, a positive `duration` and `returns: true`, at most four. |
| `Remove` | consumed | n/a | n/a | Drops an inherited hold in `Scene extends`. |

Inline `Scene { Entity sprite(painting: ...) }` is dropped at lowering. Define a reusable component that renders `Entity` with `style { painting: ... }` and place it.

## Sprite variants

There is no `Sprite` tag. A sprite is a component that renders an `Entity`. `book.rs` turns the base style into form `main` and each variant state into a form of the same name.

### Exclusive group

This sample illustrates the group form. The real `TheBird` in `brushwork.pc` uses boolean flags.

```pc
public component TheBird {
  variant pose = gliding | lifting | skimming default lifting
  render Entity(label: "the bird") {
    style { painting: asset("paintings/bird.starry.json") }
    style variant skimming { painting: asset("paintings/bird_side.starry.json") }
  }
}
```

Place with `TheBird her(pose: "gliding")`. An unknown state is a compile error. Without the arg the hold shows `lifting`, the `default`. Without `default` it shows the first state.

### Boolean flags

[brushwork.pc](../examples/paperclip/boat-voyage/pc/brushwork.pc) declares `variant gliding`, `variant lifting` and `variant skimming` and places `TheBird her(gliding: true)`. A boolean-only component with no choice shows `main`. Setting `as: "lifting"` as an instance arg or in an inline `style { }` selects the pose exactly like `lifting: true`.

### Which pose a hold shows

| Order | Source |
|---|---|
| 1 | An explicit choice such as `pose: "gliding"`, `gliding: true`, `as: "gliding"` or `override hull { variant gliding }` on the named render root |
| 2 | The inherited pose, when a `Scene extends` child only tweaks placement |
| 3 | The sole exclusive group's `default`, else its first state, else `main` for boolean-only components |

Repeating the same choice in several ways is fine. Distinct choices are diagnosed, including two flags, a flag and a group, an `as:` and a root override, or two override variants. A component with several exclusive groups needs one explicit or inherited choice. [brushwork_sprite_variants.rs](../libs/rust/dotwork-paperclip/tests/brushwork_sprite_variants.rs) is the authority for these rules.

### Same painting or different painting

| Case | Example | Result |
|---|---|---|
| Same painting, different bones | `gliding` and `lifting` share `bird.starry.json` | Rust switches bone sets at the blend midpoint. There is no continuous rig interpolation. |
| Different painting | `skimming` uses `bird_side.starry.json`, a side view | The marks re-sample from the new painting. |
| No variants | `Stars` in [cast.pc](../examples/paperclip/boat-voyage/pc/cast.pc) | Single `main` form. Matched holds still take `change`. |

Holds pair across scenes by instance key, and an explicit `id:` wins over the name. A matched key whose sampled painting differs crossfades on one gliding placement in Rust on direct `step_between` and named navigation. The explicit `Original` preview and ordered storyboard seeks keep the old morph.

## Transitions

Each hold takes one rule per phase. `exit` moves paint that departs, `enter` moves paint that arrives and `change` moves paint both scenes hold under the same key. Rules resolve in this order in [passage.rs](../libs/rust/dotwork-runtime/src/brushwork/passage.rs).

| Order | Source |
|---|---|
| 1 | The hold's own `enter`, `exit` or `change` |
| 2 | The component's `transition * -> enter` or `* -> exit`, or the rendered `Entity`'s `change` |
| 3 | The destination `Scene.change` |
| 4 | `Book.change` |

[passage.rs](../libs/rust/dotwork-runtime/src/brushwork/passage.rs) and [transition.rs](../libs/rust/dotwork-runtime/src/brushwork/transition.rs) accept `wind` with its alias `chance`, `fade` with its alias `dissolve`, `original`, `swirl`, `loops`, the fluid winds `starry`, `vortices`, `tide`, `trade`, `gather` and `still`, and `cut`. A rule's `delay` and `duration` time its phase for that hold and override the preset's own duration. `cut` ignores duration and jumps at its `delay`. The scene or book change sets the passage length, which defaults to four seconds, and a hold whose own timing runs longer extends the passage. Scene `duration` does not. General JS paces and easing are not read, `spring` is not evaluated and `blend` has no runtime.

From [cast.pc](../examples/paperclip/boat-voyage/pc/cast.pc)

```pc
public component Stars {
  transition * -> enter extends theme.motion.starlight {
    delay: 200ms
  }
  transition * -> exit {
    kind: fade
    duration: 2.6s
  }

  render Entity(label: "the stars") {
    style {
      density: 0.35
      painting: asset("paintings/galaxy.stars.json")
    }
  }
}
```

From [passage.pc](../examples/paperclip/boat-voyage/pc/passage.pc)

```pc
render Book(title: "The passage", change: ocean.motion.wind) {
  Scene seagull(name: "Seagull", change: ocean.motion.swirl) {
    cast.Gull her(at: [0, -0.05], size: 0.8)
  }
  Scene galaxy(name: "Galaxy", change: ocean.motion.loops) {
    ocean.TheBoat boat(v180: true, at: [-0.19, 0.225], size: 0.29)
  }
}
```

## Limits and safe alternatives

| Gap | Alternative |
|---|---|
| No multi-axis pose such as `gliding + stormy` | Declare one combined state. |
| No trigger switches a pose within a scene | Split the moment into two scenes with the same instance key. |
| A missing painting key may draw nothing without a diagnostic | Check each `asset()` key against the book's `paintings` after lowering. |
| `transition gliding -> lifting` is not pose-specific | Set `change` on the destination scene or the hold. |
| No blend scrubbing between poses | Use a named change with `duration`. |
| Flow, Thread and Book `transparent` are JS only | Check the JS host before shipping to Metal. |
