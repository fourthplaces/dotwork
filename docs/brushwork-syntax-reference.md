# Brushwork Paperclip syntax reference

> Generated from `brushwork_target_schema()`. Do not edit by hand. Regenerate:
>
> ```sh
> RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-paperclip --example brushwork_syntax > docs/brushwork-syntax-reference.md
> ```

Language syntax lives in the [Paperclip compiler syntax card](paperclip-llms.txt). Authoring patterns and examples live in the [Brushwork Paperclip catalog](brushwork-paperclip-catalog.md).

## Schema acceptance vs runtime support

This page lists what the Paperclip checker **accepts** for `target dotwork/brushwork`. Acceptance means the arg or tag passes schema validation. It does not promise that every renderer (Metal, WebGPU, WebGL2) implements it yet. The catalog and runtime tests are the source for runtime behavior.

## Target

| Field | Value |
|---|---|
| id | `dotwork/brushwork` |
| label | Dotwork Brushwork |
| runtime | `portable-gpu` |
| mountable | `true` |
| embed modes | `layer`, `texture`, `overlay` |
| pointer mode | `interactive` |
| fallback chain | `metal`, `webgpu`, `webgl2`, `static-svg`, `calm` |
| unknown elements | `false` |
| child mounts | `false` |
| reserved props | _none_ |

Portable-GPU painterly particle storybooks (single-source Rust engine + Naga WGSL -> MSL / WGSL / GLSL ES 3.00) with 3D entities, sampled paintings, flows, arrows, and wind transitions.

## Elements

| Tag | Role | Strict | Styles | Description |
|---|---|---|---|---|
| `Book` | `document` | yes | _any_ | Root Brushwork storybook |
| `Backplate` | `element` | yes | _any_ | Multiplane painted backdrop layer rendered into the scene G-Buffer behind foreground entities |
| `Scene` | `scene` | no | _any_ | Beat / scene holding entities (supports `Scene extends base`) |
| `Entity` | `element` | no | _any_ | Cast entity with forms, procedural or sampled paintings, flows, and arrows |
| `Thread` | `element` | yes | _any_ | First-class live 3D particle ribbon tracking sibling scene actors via `follows` and `curve` |
| `Effect` | `element` | yes | _any_ | Per-hold continuous 3D motion effect (`move`, `duration`, `returns`) on a placed actor |
| `Flow` | `element` | yes | _any_ | Continuous particle motion flow on an entity |
| `Arrow` | `element` | yes | _any_ | Drawn particle path curve or swirl guide |
| `Bone` | `element` | no | _any_ | Articulated 3D wing/limb swing hinge on an entity part (supports nested `Joint` children) |
| `Swing` | `element` | no | _any_ | Alias for `Bone` (articulated swing hinge on an entity or part) |
| `Joint` | `element` | yes | _any_ | Flexing secondary bone joint along a `Bone` limb (elbow/wrist/wingtip) |
| `Remove` | `element` | yes | _any_ | Remove an inherited entity in `Scene extends` |

Strict elements reject args not listed below. Non-strict elements also accept other keys.

### Element args

| Tag | Args |
|---|---|
| `Book` | `name`, `title`, `change`, `transparent`, `look` |
| `Backplate` | `id`, `label`, `role`, `image`, `imageUrl`, `painting`, `color`, `depth`, `size`, `parallax`, `parallaxDuration`, `drift`, `sway`, `pulse`, `wrap`, `opacity`, `visible` |
| `Scene` | `name`, `bg`, `ambient`, `wind`, `look`, `paper`, `duration`, `change`, `wide`, `after`, `brush` |
| `Entity` | `kind`, `dots`, `painting`, `source`, `label` |
| `Thread` | `label`, `dots` |
| `Effect` | `move`, `duration`, `returns` |
| `Flow` | `kind`, `amplitude`, `speed`, `far`, `duration`, `direction`, `angle`, `turns`, `strength`, `radius`, `axis`, `scale`, `waves`, `grain`, `loose`, `moves`, `along`, `inner`, `ring`, `winds`, `loops`, `foot`, `gust`, `reverse` |
| `Arrow` | `id`, `points`, `flowSpeed`, `spread`, `width`, `color`, `speed`, `reach`, `swirl`, `path`, `run`, `strung`, `vary`, `returns`, `duration`, `brush`, `loop`, `pace`, `size`, `opacity` |
| `Bone` | `part`, `about`, `hinge`, `axis`, `angle`, `duration`, `phase`, `lag`, `set`, `power`, `answers`, `rides`, `heavy`, `sits` |
| `Swing` | `part`, `about`, `hinge`, `axis`, `angle`, `duration`, `phase`, `lag`, `set`, `power`, `answers`, `rides`, `heavy`, `sits` |
| `Joint` | `about`, `angle`, `set`, `late`, `soft` |
| `Remove` | `id` |

## Common component args

Every Paperclip component instance accepts these args in any target. The list comes from `paperclip::schema::COMMON_INSTANCE_ARGS`.

| Arg |
|---|
| `id` |
| `mode` |

## Brushwork instance args

Component instances in `target dotwork/brushwork` also accept these placement, look and motion args.

| Arg |
|---|
| `at` |
| `size` |
| `on` |
| `as` |
| `change` |
| `enter` |
| `exit` |
| `depth` |
| `palette` |
| `tint` |
| `scale` |
| `alpha` |
| `opacity` |
| `turn` |
| `spin` |
| `swing` |
| `stretch` |
| `brush` |
| `density` |
| `dots` |
| `arrows` |
| `flows` |
| `curve` |
| `faces` |
| `under` |
| `behind` |
| `inFrontOf` |
| `rides` |
| `follows` |
| `runs` |
| `look` |
| `facing` |
| `stay` |
| `from` |
| `into` |
| `form` |
| `paint` |
| `only` |
| `still` |
| `solid` |
| `stroke` |
| `body` |
| `arc` |
| `move` |
| `duration` |
| `returns` |
| `lift` |
| `shift` |
| `order` |
| `z` |

## Triggers

| Kind | Example | Description |
|---|---|---|
| `tap` | `tap` | User tap / click interaction |
| `cue` | `cue("gust")` | Named kinetic wind/motion cue |
| `scene` | `scene("act2")` | Scene activation trigger |
| `default-on` | `true` | Variant active by default |

## Motion

| Field | Value |
|---|---|
| drivers (`blend <driver>`) | `time`, `scroll`, `pointer.x`, `pointer.y`, `audio`, `scene.t` |
| prop drivers | `true` |
| motion functions | `spring`, `curve`, `ease`, `linear` |

## Theme bindings

| Host | Binding | Tokens |
|---|---|---|
| compose | `LocalThemeValues.current` | `accent`, `accentInk`, `bg`, `surface`, `text`, `border` |
| swiftui | `\.themeValues` | `accent`, `accentInk`, `bg`, `surface`, `text`, `border` |
| web | `--dw-` | `accent`, `accentInk`, `bg`, `surface`, `text`, `border` |

## Expression builtins

The compiler evaluates these helpers in arg and token expressions.

| Signature | Description |
|---|---|
| `clamp(v, lo, hi)` | Clamp numeric value or measurement |
| `lerp(a, b, t)` | Linear interpolate numbers or hex colors |
| `mix(a, b, t)` | Alias of lerp for colors or numbers |
| `min(a, b, ...)` | Minimum numeric value |
| `max(a, b, ...)` | Maximum numeric value |
| `round(v)` | Round numeric value |
| `calc(expr)` | Inline arithmetic expression |
| `shade(hex)` | Generate 5-step tonal palette from hex color |
| `tint(hex, amt)` | Mix hex color toward #ffffff |
| `darken(hex, amt)` | Mix hex color toward #000000 |
