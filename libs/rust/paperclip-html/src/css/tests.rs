use super::*;

mod portable_variant_tests {
    use super::lower_html_css;
    use paperclip::semantic::{MemoryFileLoader, PcGraph};

    #[test]
    fn portable_semantic_triggers_compile_to_pure_css_and_combos() {
        let src = r#"
target html

public component Card {
  variant hovered trigger { hover }
  variant dark trigger { dark }
  variant compact trigger { compact }

  render article root {
    style {
      background: #ffffff
    }
    style variant dark {
      background: #0f1218
    }
    style variant hovered {
      transform: scale(1.02)
    }
    style variant dark + hovered {
      background: #1a2130
    }
    style variant compact {
      padding: 8px
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("card.pc", src);
        let graph = PcGraph::load("card.pc", &loader).expect("parse card.pc");
        let out = lower_html_css(&graph).expect("lower html");
        assert!(
            out.css.contains(":hover"),
            "semantic `hover` should emit :hover:\n{}",
            out.css
        );
        assert!(
            out.css.contains("(prefers-color-scheme: dark)"),
            "semantic `dark` should emit prefers-color-scheme media query:\n{}",
            out.css
        );
        assert!(
            out.css.contains("(width < 640px)"),
            "semantic `compact` should emit compact breakpoint:\n{}",
            out.css
        );
        assert!(
            out.css.contains(".v-dark.v-hovered") || out.css.contains(".v-hovered.v-dark"),
            "combo `dark + hovered` should emit combined forced-preview class:\n{}",
            out.css
        );
    }

    #[test]
    fn bidirectional_provenance_tracks_cross_file_instances_and_preserves_slot_caller_origin() {
        use super::{ComponentRefMeta, HtmlNode};

        let ui_src = r#"
target html

public component Card {
  render section cardRoot {
    div innerBox {
      slot body
    }
  }
}
"#;
        let page_src = r#"
target html
import "./ui.pc" as ui

public component Page {
  render main pageRoot {
    ui.Card firstCard {
      insert body {
        span callerBadge {
          text "Hello"
        }
      }
    }
    ui.Card secondCard {
      insert body {
        span secondBadge {
          text "World"
        }
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("ui.pc", ui_src)
            .with_file("page.pc", page_src);
        let graph = PcGraph::load("page.pc", &loader).expect("load graph");
        let out = lower_html_css(&graph).expect("lower html");
        assert_eq!(out.components.len(), 1);
        let page_root = &out.components[0].root;
        let HtmlNode::Element {
            source_file,
            instance_path,
            children,
            ..
        } = page_root
        else {
            panic!("expected page root element");
        };
        assert_eq!(source_file.as_deref(), Some("page.pc"));
        assert!(instance_path.is_empty());
        assert_eq!(children.len(), 2);

        // First instance root must carry caller provenance + component_ref pointing to ui.pc::Card
        let HtmlNode::Element {
            source_id: first_sid,
            virt_id: first_vid,
            source_file: first_file,
            instance_path: first_inst_path,
            component_ref: first_cref,
            children: first_children,
            ..
        } = &children[0]
        else {
            panic!("expected firstCard element");
        };
        assert_eq!(first_file.as_deref(), Some("page.pc"));
        assert_eq!(first_vid, first_sid);
        assert!(first_inst_path.is_empty());
        assert_eq!(
            first_cref.as_ref(),
            Some(&ComponentRefMeta {
                file: "ui.pc".to_string(),
                name: "Card".to_string(),
            })
        );

        // Second instance root has a distinct source_id & virt_id
        let HtmlNode::Element {
            source_id: second_sid,
            virt_id: second_vid,
            children: second_children,
            ..
        } = &children[1]
        else {
            panic!("expected secondCard element");
        };
        assert_ne!(first_sid, second_sid);
        assert_ne!(first_vid, second_vid);

        // Inner shadow `innerBox` nodes from ui.pc share AST source_id, but get unique virt_ids & instance_paths!
        let HtmlNode::Element {
            source_id: inner1_sid,
            virt_id: inner1_vid,
            source_file: inner1_file,
            instance_path: inner1_path,
            children: inner1_children,
            ..
        } = &first_children[0]
        else {
            panic!("expected first innerBox");
        };
        let HtmlNode::Element {
            source_id: inner2_sid,
            virt_id: inner2_vid,
            source_file: inner2_file,
            instance_path: inner2_path,
            ..
        } = &second_children[0]
        else {
            panic!("expected second innerBox");
        };
        assert_eq!(inner1_sid, inner2_sid, "same AST node in ui.pc");
        assert_ne!(inner1_vid, inner2_vid, "unique virt_ids per instance");
        assert_eq!(inner1_vid, &format!("{first_sid}.{inner1_sid}"));
        assert_eq!(inner2_vid, &format!("{second_sid}.{inner2_sid}"));
        assert_eq!(inner1_file.as_deref(), Some("ui.pc"));
        assert_eq!(inner2_file.as_deref(), Some("ui.pc"));
        assert_eq!(inner1_path, &vec![first_sid.clone()]);
        assert_eq!(inner2_path, &vec![second_sid.clone()]);

        // Slotted `callerBadge` inside `innerBox` is framed by SlotStart/SlotEnd comment anchors
        // and MUST preserve caller provenance (`page.pc`, empty instance_path)!
        assert_eq!(inner1_children.len(), 3, "SlotStart + callerBadge + SlotEnd");
        match &inner1_children[0] {
            HtmlNode::SlotStart {
                virt_id,
                name,
                owner_virt_id,
                state,
                ..
            } => {
                assert_eq!(name, "body");
                assert_eq!(*state, super::SlotState::Filled);
                assert_eq!(owner_virt_id.as_deref(), Some(first_vid.as_str()));
                assert!(virt_id.starts_with(&format!("{first_vid}.")));
            }
            other => panic!("expected SlotStart anchor, got {other:?}"),
        }
        let HtmlNode::Element {
            source_id: badge_sid,
            virt_id: badge_vid,
            source_file: badge_file,
            instance_path: badge_path,
            ..
        } = &inner1_children[1]
        else {
            panic!("expected callerBadge inside slot");
        };
        assert_eq!(badge_file.as_deref(), Some("page.pc"));
        assert!(badge_path.is_empty(), "slotted caller node keeps caller instance_path");
        assert_eq!(badge_vid, badge_sid);
        assert!(matches!(inner1_children[2], HtmlNode::SlotEnd { .. }));
    }

    #[test]
    fn blend_time_and_multistop_transitions_lower_to_multichild_css_keyframes_and_timelines() {
        let src = r#"
target html

public component LaunchCard {
  variant lift
  variant peak
  variant launched

  transition lift -> peak {
    motion: spring(duration: 0.45s, bounce: 0.22)
  }

  transition * -> launched {
    duration: 1.2s
    30% -> lift
    70% -> peak
  }

  blend time {
    duration: 2s
    loop: infinite
    easing: easeInOut
    0% -> *
    35% -> lift
    70% -> peak
    100% -> *
  }

  render article card {
    style {
      transform: translateY(0px) scale(1)
      opacity: 1
    }
    style variant lift {
      transform: translateY(-6px) scale(1.01)
    }
    style variant peak {
      transform: translateY(-12px) scale(1.03)
    }
    style variant launched {
      opacity: 0.92
    }

    div badge {
      style {
        opacity: 0.6
        transform: translateX(0px)
      }
      style variant lift {
        opacity: 0.9
        transform: translateX(4px)
      }
      style variant peak {
        opacity: 1
        transform: translateX(8px)
      }
      text "READY"
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("launch.pc", src);
        let graph = PcGraph::load("launch.pc", &loader).expect("parse launch.pc");
        let out = lower_html_css(&graph).expect("lower launch.pc");

        // 1. Multi-child @keyframes emitted for BOTH root (`card`) and child (`badge`)!
        let time_kfs: Vec<&String> = out
            .keyframes
            .iter()
            .filter(|k| k.contains("pc_blend_LaunchCard"))
            .collect();
        assert_eq!(
            time_kfs.len(),
            2,
            "expected root + child blend time keyframes, got: {time_kfs:#?}"
        );
        // 2. Per-segment spring easing (`transition lift -> peak`) lowers to CSS `linear(...)`!
        assert!(
            time_kfs[0].contains("animation-timing-function: linear("),
            "expected spring linear() timing function inside @keyframes: {}",
            time_kfs[0]
        );
        // 3. Multi-stop transition (`transition * -> launched`) emits transition @keyframes!
        assert!(
            out.keyframes.iter().any(|k| k.contains("pc_tr_LaunchCard")),
            "expected multi-stop transition keyframes, got: {:#?}",
            out.keyframes
        );
        // 4. CSS includes `animation:` declaration and `prefers-reduced-motion: reduce` guard!
        assert!(out.css.contains("animation: "), "expected CSS animation rule:\n{}", out.css);
        assert!(
            out.css.contains("prefers-reduced-motion: reduce"),
            "expected reduced-motion guard:\n{}",
            out.css
        );
        // 5. Compiled timeline metadata populates stops, keyframes, and keyframeNames for Studio scrubbing!
        assert_eq!(out.timelines.len(), 2, "expected 1 transition + 1 time timeline");
        let tl = out
            .timelines
            .iter()
            .find(|t| t.driver == "time")
            .expect("expected driver == time timeline");
        assert_eq!(tl.component_name, "LaunchCard");
        assert_eq!(tl.driver, "time");
        assert!((tl.duration_seconds - 2.0).abs() < 1e-6);
        assert_eq!(tl.loop_mode, "loop");
        assert_eq!(tl.stops.len(), 4);
        assert_eq!(tl.stops[1].state, "lift");
        assert!((tl.stops[1].time_seconds - 0.7).abs() < 1e-6);
        assert_eq!(tl.stops[2].state, "peak");
        assert!((tl.stops[2].time_seconds - 1.4).abs() < 1e-6);
        assert_eq!(tl.keyframe_names.len(), 2);
        assert!(
            tl.keyframes.len() >= 6,
            "expected root + child keyframes, got {}",
            tl.keyframes.len()
        );
        // 6. Zero prop leakage: `lift` & `peak` are blend-driven, NOT public React props, while `launched` IS!
        let tsx = super::emit_react_tsx(&out, "./launch.pc.css");
        assert!(!tsx.contains("lift?: boolean"), "blend-only variant leaked into React props:\n{tsx}");
        assert!(!tsx.contains("peak?: boolean"), "blend-only variant leaked into React props:\n{tsx}");
        assert!(tsx.contains("launched?: boolean"), "real public variant missing from React props:\n{tsx}");
    }

    #[test]
    fn motion_compiler_11_of_10_minimal_keyframes_parallel_blends_stagger_hover_and_prop_scrub() {
        let src = r#"
target html

public component OrbitalDeck {
  prop progress = 0.25

  variant floatUp
  variant glowPulse
  variant hovered trigger { ":hover" }
  variant pop
  variant full

  transition * -> hovered {
    duration: 0.4s
    40% -> pop
  }

  blend time {
    duration: 3s
    loop: infinite
    stagger: 80ms
    0% -> *
    50% -> floatUp
    100% -> *
  }

  blend time {
    duration: 0.9s
    loop: pingpong
    0% -> *
    100% -> glowPulse
  }

  blend progress {
    0 -> *
    1 -> full
  }

  render section deck {
    style {
      display: flex
      overflow: hidden
      font-family: Inter
      transform: translateY(0px)
      opacity: 0.8
    }
    style variant floatUp {
      transform: translateY(-8px)
    }
    style variant glowPulse {
      opacity: 1
    }
    style variant pop {
      transform: scale(1.04)
    }
    style variant hovered {
      transform: scale(1.02)
    }

    // Two unnamed `div` siblings animating the same pose must NEVER collide in @keyframes!
    div {
      style {
        display: block
        transform: translateX(0px)
      }
      style variant floatUp {
        transform: translateX(6px)
      }
    }
    div {
      style {
        animation-delay: 120ms
        transform: translateX(0px)
      }
      style variant floatUp {
        transform: translateX(-6px)
      }
    }

    div gauge {
      style {
        width: 0%
      }
      style variant full {
        width: 100%
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("deck.pc", src);
        let graph = PcGraph::load("deck.pc", &loader).expect("parse deck.pc");

        // Validate against html_target_schema() -> zero warnings/errors for built-in & prop drivers!
        let mut reg = paperclip::TargetSchemaRegistry::new();
        reg.register(crate::html_target_schema());
        let diags = paperclip::validate_graph(&graph, &reg);
        assert!(
            diags.is_empty(),
            "expected clean validation for time + prop blend drivers, got: {diags:#?}"
        );

        let out = lower_html_css(&graph).expect("lower deck.pc");

        // 1. Minimal `*` base stop: static `display`, `overflow`, `font-family` must NOT bloat @keyframes!
        let root_kf = out
            .keyframes
            .iter()
            .find(|k| k.contains("@keyframes pc_blend_OrbitalDeck_0"))
            .expect("expected root blend 0 keyframes");
        assert!(root_kf.contains("transform: translateY(0px);"), "animated base prop kept:\n{root_kf}");
        assert!(!root_kf.contains("display:"), "static display bloated @keyframes:\n{root_kf}");
        assert!(!root_kf.contains("overflow:"), "static overflow bloated @keyframes:\n{root_kf}");
        assert!(!root_kf.contains("font-family:"), "static font-family bloated @keyframes:\n{root_kf}");

        // 2. Two unnamed `div` siblings get distinct collision-free keyframe names!
        let div_kfs: Vec<&String> = out
            .keyframes
            .iter()
            .filter(|k| k.contains("@keyframes pc_blend_OrbitalDeck_div_"))
            .collect();
        assert_eq!(div_kfs.len(), 2, "expected 2 distinct sibling keyframes, got: {div_kfs:#?}");
        assert_ne!(
            div_kfs[0].lines().next(),
            div_kfs[1].lines().next(),
            "unnamed siblings must not share @keyframes name"
        );

        // 3. Parallel `blend time` rules on the root element merge into ONE comma-separated `animation:`!
        let root_sel = format!(".{}", out.components[0].root_class);
        let root_anim_rule = out
            .rules
            .iter()
            .find(|r| {
                r.selector == root_sel
                    && r.media.is_none()
                    && r.declarations.iter().any(|(k, _)| k == "animation")
            })
            .expect("expected root animation rule");
        let root_anim_val = &root_anim_rule
            .declarations
            .iter()
            .find(|(k, _)| k == "animation")
            .unwrap()
            .1;
        assert!(
            root_anim_val.contains("pc_blend_OrbitalDeck_0")
                && root_anim_val.contains("pc_blend_OrbitalDeck_1")
                && root_anim_val.contains(", "),
            "expected merged comma-separated parallel animations, got: {root_anim_val}"
        );

        // 4. Child explicit delay (120ms) + stagger (80ms * ordinal 2 = 160ms -> 0.28s) reflected in animation shorthand!
        assert!(
            out.css.contains("0.28s infinite both"),
            "expected combined child delay + stagger (0.28s) in CSS:\n{}",
            out.css
        );

        // 5. Multi-stop transition `* -> hovered` expands `:hover` pseudo-selector + reduced-motion guard!
        assert!(
            out.css.contains(&format!("{root_sel}:hover")),
            "expected `:hover` trigger expansion on multi-stop transition:\n{}",
            out.css
        );
        assert!(
            out.css.contains("animation-duration: 0.01ms"),
            "expected reduced-motion snap for multi-stop transition:\n{}",
            out.css
        );

        // 6. Zero-JS `blend progress` lowers to paused negative calc() delay + React `--pc-progress` style binding!
        assert!(
            out.css.contains("calc(clamp(0, var(--pc-progress, 0.25), 0.9999) * -1s) 1 both paused"),
            "expected zero-JS prop scrub CSS:\n{}",
            out.css
        );
        let tsx = super::emit_react_tsx(&out, "./deck.pc.css");
        assert!(
            tsx.contains("\"--pc-progress\""),
            "expected React TSX to bind `--pc-progress` dynamic CSS var:\n{tsx}"
        );
    }

    #[test]
    fn inline_stop_with_easing_and_cross_file_transition_extends_compile_and_roundtrip() {
        let motion_src = r#"
public token bouncy = spring(duration: 0.48s, bounce: 0.24)

public transition hoverLift {
  motion: spring(duration: 0.35s, bounce: 0.18)
}
"#;
        let card_src = r#"
target html
import "./motion.pc" as motion

public component Card {
  variant hovered trigger { ":hover" }
  variant lift
  variant peak

  transition * <-> hovered extends motion.hoverLift

  blend time {
    duration: 2s
    loop: infinite
    0% -> *
    35% -> lift with easeOut
    70% -> peak with motion.bouncy
    100% -> * with easeIn
  }

  render article root {
    style { transform: translateY(0px) }
    style variant hovered { transform: translateY(-2px) }
    style variant lift { transform: translateY(-6px) }
    style variant peak { transform: translateY(-14px) }
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("motion.pc", motion_src)
            .with_file("card.pc", card_src);
        let graph = PcGraph::load("card.pc", &loader).expect("load card.pc");

        let mut reg = paperclip::TargetSchemaRegistry::new();
        reg.register(crate::html_target_schema());
        let diags = paperclip::validate_graph(&graph, &reg);
        assert!(diags.is_empty(), "expected 0 diagnostics, got: {diags:#?}");

        // Formatter roundtrip is strictly idempotent!
        let formatted1 = paperclip::format_source(card_src, "card.pc").expect("format 1");
        let formatted2 = paperclip::format_source(&formatted1, "card.pc").expect("format 2");
        assert_eq!(formatted1, formatted2, "format_source must be idempotent");
        assert!(formatted1.contains("extends motion.hoverLift"));
        assert!(formatted1.contains("70% -> peak with motion.bouncy"));

        let out = lower_html_css(&graph).expect("lower card.pc");
        // `transition * <-> hovered extends motion.hoverLift` emitted CSS spring transition!
        assert!(
            out.css.contains("transition: all 0.35s linear("),
            "expected inherited spring transition from motion.hoverLift:\n{}",
            out.css
        );
        // Inline `with <curve>` placed on arrival stop maps onto the preceding keyframe segment:
        // - 0% governs 0% -> 35% (easeOut -> ease-out)
        // - 35% governs 35% -> 70% (motion.bouncy -> linear(...))
        // - 70% governs 70% -> 100% (easeIn -> ease-in)
        let kf = out
            .keyframes
            .iter()
            .find(|k| k.contains("@keyframes pc_blend_Card_0"))
            .expect("expected blend keyframes");
        assert!(kf.contains("animation-timing-function: ease-out;"), "missing 0%->35% ease-out:\n{kf}");
        assert!(kf.contains("animation-timing-function: linear("), "missing 35%->70% spring:\n{kf}");
        assert!(kf.contains("animation-timing-function: ease-in;"), "missing 70%->100% ease-in:\n{kf}");
    }

    #[test]
    fn expanded_child_component_prop_defaults_do_not_leak_host_props_into_parent_react_tsx() {
        let src = r#"
target html

public component MetricTile {
  prop label: string = "Latency"
  prop tint: color = #38bdf8
  render div tile {
    span badge {
      style { color: tint }
      text label
    }
  }
}

public component DashboardApp {
  render main shell {
    MetricTile tileA(label: "Uptime", tint: #22c55e)
    MetricTile tileB
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("app.pc", src);
        let graph = PcGraph::load("app.pc", &loader).expect("load app.pc");
        let out = lower_html_css(&graph).expect("lower app.pc");
        let tsx = super::emit_react_tsx(&out, "./app.css");
        // Find DashboardApp's function body and verify it NEVER references `props.tint` or `props.label`
        let app_start = tsx
            .find("export const DashboardApp")
            .expect("DashboardApp export");
        let app_slice = &tsx[app_start..];
        assert!(
            !app_slice.contains("props.tint") && !app_slice.contains("props.label"),
            "expanded child prop defaults leaked onto enclosing DashboardApp props:\n{app_slice}"
        );
    }
}
