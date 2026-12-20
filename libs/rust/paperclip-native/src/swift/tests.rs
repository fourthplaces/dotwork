use super::*;

mod motion_tests {
    use super::*;
    use paperclip::MemoryFileLoader;

    #[test]
    fn swiftui_emits_distinct_viewbuilder_params_for_multi_named_slots() {
        let src = r#"
target swiftui
public component ModalShell {
  prop title: string = "Confirm"
  render VStack root {
    slot header {
      Text { text title }
    }
    slot children {
      Text { text "Body" }
    }
    slot footer {
      Text { text "OK" }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("modal.pc", src);
        let graph = PcGraph::load("modal.pc", &loader).unwrap();
        let swift = compile_swiftui(&graph).unwrap().swift;
        assert!(
            swift.contains("public struct ModalShell<HeaderContent: View, FooterContent: View, Content: View>: View"),
            "missing multi-slot generics:\n{swift}"
        );
        assert!(swift.contains("@ViewBuilder header: @escaping () -> HeaderContent"));
        assert!(swift.contains("@ViewBuilder footer: @escaping () -> FooterContent"));
        assert!(swift.contains("@ViewBuilder content: @escaping () -> Content"));
        assert!(swift.contains("header()"));
        assert!(swift.contains("footer()"));
        assert!(swift.contains("content()"));
        assert!(
            swift.contains("where HeaderContent == AnyView, FooterContent == AnyView, Content == AnyView"),
            "missing multi-slot convenience default extension:\n{swift}"
        );
    }

    #[test]
    fn swiftui_lowers_blend_time_keyframe_animator_transition_extends_and_prop_scrub_with_zero_prop_leakage() {
        let motion_src = r#"
public token springBounce = spring(duration: 0.48s, bounce: 0.24)
public transition hoverLift {
  motion: spring(duration: 0.35s, bounce: 0.18)
}
"#;
        let card_src = r#"
target swiftui
import "./motion.pc" as motion

public component OrbitalCard {
  prop title = "Ignition"
  prop progress = 0.5

  variant expanded
  variant lift
  variant peak

  transition * <-> expanded extends motion.hoverLift

  blend time pulse {
    duration: 2.0s
    loop: infinite
    0% -> *
    40% -> lift with easeOut
    75% -> peak with motion.springBounce
    100% -> * with linear
  }

  render VStack root {
    style {
      padding: 16px
      opacity: 0.9
      transform: translateY(0px) scale(1)
    }
    style variant expanded {
      opacity: 1
    }
    style variant lift {
      transform: translateY(-6px) scale(1.02)
    }
    style variant peak {
      transform: translateY(-14px) scale(1.05)
      opacity: 1
    }

    Circle orb {
      style {
        width: 32px
        height: 32px
        transform: rotate(0deg)
      }
      style variant peak {
        transform: rotate(225deg)
      }
    }

    Text heading {
      text title
    }
  }
}

public component GaugeBar {
  prop progress = 0.4
  variant mid
  variant full

  blend progress {
    0 -> *
    0.5 -> mid
    1 -> full
  }

  render RoundedRectangle bar {
    style {
      width: 200px
      height: 12px
      opacity: 0.3
      scale: 0.9
    }
    style variant mid {
      opacity: 0.75
      scale: 1.0
    }
    style variant full {
      opacity: 1.0
      scale: 1.05
    }
  }
}

public component TriggerPulse {
  variant launched
  variant pop

  blend time burst {
    when: launched
    duration: 0.8s
    loop: once
    0% -> *
    50% -> pop with easeOut
    100% -> *
  }

  render Circle dot {
    style {
      width: 24px
      height: 24px
      scale: 1.0
    }
    style variant pop {
      scale: 1.35
    }
  }
}

public component PingPongBadge {
  variant glow

  blend time sway {
    duration: 1.2s
    loop: pingpong
    0% -> *
    100% -> glow with easeInOut
  }

  render Capsule pill {
    style {
      width: 80px
      height: 28px
      opacity: 0.6
    }
    style variant glow {
      opacity: 1.0
    }
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("motion.pc", motion_src)
            .with_file("orbital.pc", card_src);
        let graph = PcGraph::load("orbital.pc", &loader).expect("load orbital.pc");
        let out = compile_swiftui_with_options(
            &graph,
            &SwiftUiOptions {
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile swiftui");

        let swift = &out.swift;
        // 1. Zero prop leakage: `lift` & `peak` & `full` are NEVER Swift struct properties or init params!
        assert!(!swift.contains("var lift: Bool"), "blend pose leaked into Swift struct:\n{swift}");
        assert!(!swift.contains("var peak: Bool"), "blend pose leaked into Swift struct:\n{swift}");
        assert!(!swift.contains("var full: Bool"), "blend pose leaked into Swift struct:\n{swift}");
        assert!(swift.contains("var expanded: Bool"), "real state variant missing:\n{swift}");

        // 2. Native SwiftUI KeyframeAnimator + multi-child KeyframeTracks + SpringKeyframe + LinearKeyframe!
        assert!(swift.contains("private struct _PcKeyframes: Sendable"), "missing _PcKeyframes:\n{swift}");
        assert!(swift.contains("KeyframeAnimator(initialValue: _PcKeyframes()"), "missing KeyframeAnimator:\n{swift}");
        assert!(swift.contains("KeyframeTrack(\\.rootOffsetY)"), "missing rootOffsetY track:\n{swift}");
        assert!(swift.contains("KeyframeTrack(\\.orb1Rotation)"), "missing child orb rotation track:\n{swift}");
        assert!(swift.contains("SpringKeyframe("), "missing SpringKeyframe:\n{swift}");
        assert!(swift.contains("LinearKeyframe("), "missing LinearKeyframe:\n{swift}");
        assert!(swift.contains("@Environment(\\.accessibilityReduceMotion)"), "missing reduce motion:\n{swift}");

        // 3. `transition * <-> expanded extends motion.hoverLift` -> `.animation(.spring(...), value: expanded)`!
        assert!(
            swift.contains(".animation(.spring(duration: 0.35, bounce: 0.18), value: expanded)"),
            "missing inherited SwiftUI spring animation:\n{swift}"
        );

        // 4. Multi-stop `blend progress` -> Self._pcEvalStops piecewise lerp; `when: + once` -> trigger overload; `pingpong` -> mirrored return track!
        assert!(
            swift.contains("Self._pcEvalStops(Double(progress), [(0.0, 0.3), (0.5, 0.75), (1.0, 1.0)])"),
            "missing 3-stop piecewise prop interpolation:\n{swift}"
        );
        assert!(
            swift.contains("KeyframeAnimator(initialValue: _PcKeyframes(), trigger: _pcReduceMotion ? false : launched)"),
            "missing native one-shot trigger overload for `when: + loop: once`:\n{swift}"
        );
        assert!(
            swift.contains("CubicKeyframe(1.0, duration: 1.2)")
                && swift.contains("CubicKeyframe(0.6, duration: 1.2)"),
            "missing mirrored return leg for `loop: pingpong`:\n{swift}"
        );

        // 5. Real Apple `swiftc -typecheck` verification on macOS when Xcode SDK is available!
        #[cfg(target_os = "macos")]
        {
            let tmp = std::env::temp_dir().join("dotwork_swiftui_motion_proof.swift");
            std::fs::write(&tmp, swift).expect("write temp swift file");
            let sdk_out = std::process::Command::new("xcrun")
                .args(["--show-sdk-path"])
                .output();
            if let Ok(sdk) = sdk_out {
                if sdk.status.success() {
                    let sdk_path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
                    let status = std::process::Command::new("swiftc")
                        .args(["-typecheck", "-sdk", &sdk_path, tmp.to_str().unwrap()])
                        .output()
                        .expect("run swiftc");
                    let _ = std::fs::remove_file(&tmp);
                    assert!(
                        status.status.success(),
                        "Generated SwiftUI motion failed `swiftc -typecheck`!\nstderr:\n{}\n\nGenerated Swift:\n{swift}",
                        String::from_utf8_lossy(&status.stderr)
                    );
                }
            }
        }
    }

    #[test]
    fn swiftui_lowers_directional_padding_edges_cleanly() {
        let src = r#"
target swiftui

public component PillTag {
  render HStack root {
    style {
      paddingInline: 16px
      paddingBlock: 8px
      paddingTop: 4px
    }
    Text label {
      text "Lumen"
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("pill.pc", src);
        let graph = PcGraph::load("pill.pc", &loader).expect("load pill.pc");
        let out = compile_swiftui_with_options(
            &graph,
            &SwiftUiOptions {
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile swiftui");
        let swift = &out.swift;
        assert!(swift.contains(".padding(.horizontal, CGFloat(16))"), "{swift}");
        assert!(swift.contains(".padding(.vertical, CGFloat(8))"), "{swift}");
        assert!(swift.contains(".padding(.top, CGFloat(4))"), "{swift}");
    }

    #[test]
    fn swiftui_emits_multiple_overrides_in_declared_init_order() {
        let src = r#"
target swiftui

public component Card {
  render VStack cardRoot {
    HStack moreBtn {
      Text btnLabel {
        style {
          fontSize: 11px
        }
        text "Go"
      }
    }
  }
}

public component Screen {
  render VStack {
    Card c1 {
      override btnLabel {
        style {
          fontSize: 13px
        }
      }
      override moreBtn {
        style {
          fontSize: 15px
        }
      }
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("card.pc", src);
        let graph = PcGraph::load("card.pc", &loader).expect("load card.pc");
        let out = compile_swiftui_with_options(
            &graph,
            &SwiftUiOptions {
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile swiftui");
        let swift = &out.swift;
        let call_idx = swift
            .find("CardOverrides(")
            .expect("expected CardOverrides(...) call");
        let call_slice = &swift[call_idx..];
        let more_idx = call_slice
            .find("moreBtn:")
            .expect("expected moreBtn override arg");
        let label_idx = call_slice
            .find("btnLabel:")
            .expect("expected btnLabel override arg");
        assert!(
            more_idx < label_idx,
            "SwiftUI Overrides(...) must emit `moreBtn` before `btnLabel` to match init parameter order:\n{call_slice}"
        );
    }

    #[test]
    fn swiftui_wraps_scalar_padding_token_in_edge_insets_and_keeps_calc_lengths_numeric() {
        let tokens = r#"
target html
public token space6 14px
public token panelW 256px
"#;
        let panel = r#"
target html
import "./tokens.pc" as t

public component Panel {
  render div root {
    style {
      padding: t.space6
      width: calc(100% - 24px)
      height: 100%
    }
    text "Panel"
  }
}
"#;
        let loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens)
            .with_file("panel.pc", panel);
        let graph = PcGraph::load("panel.pc", &loader).expect("load panel.pc");
        let out = compile_swiftui_with_options(
            &graph,
            &SwiftUiOptions {
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile html-mode panel.pc to swiftui");
        assert!(
            out.swift.contains("EdgeInsets(top: "),
            "expected scalar padding token wrapped in EdgeInsets:\n{}",
            out.swift
        );
        assert!(
            !out.swift.contains("\"calc("),
            "calc(...) length must lower to CGFloat, never a String literal:\n{}",
            out.swift
        );
    }

    #[test]
    fn swiftui_wires_component_signals_into_button_textfield_and_containers() {
        let src = r#"
target swiftui

public component SearchRow {
  prop query: string = ""
  signal queryChanged(value: string)
  signal queryCommitted(value: string)
  signal deleted
  signal rowTapped

  render HStack root {
    on press -> rowTapped
    TextField searchIn (placeholder: "Search...", value: query) {
      on input -> queryChanged
      on commit -> queryCommitted
    }
    Button delBtn (label: "Delete") {
      on press -> deleted
    }
  }
}
"#;
        let loader = MemoryFileLoader::default().with_file("row.pc", src);
        let graph = PcGraph::load("row.pc", &loader).expect("load row.pc");
        let out = compile_swiftui_with_options(
            &graph,
            &SwiftUiOptions {
                emit_previews: false,
                ..Default::default()
            },
        )
        .expect("compile swiftui");
        assert!(out.swift.contains("var onQueryChanged: ((String) -> Void)?"), "missing signal prop:\n{}", out.swift);
        assert!(out.swift.contains("var onDeleted: (() -> Void)?"), "missing deleted prop:\n{}", out.swift);
        assert!(out.swift.contains("Binding(get: { query }, set: { onQueryChanged?($0) })"), "TextField binding missing:\n{}", out.swift);
        assert!(out.swift.contains(".onSubmit { onQueryCommitted?(query) }"), "TextField onSubmit missing:\n{}", out.swift);
        assert!(out.swift.contains("action: { onDeleted?() }"), "Button action missing:\n{}", out.swift);
        assert!(out.swift.contains(".disabled(deletedDisabled)"), "Button disabled missing:\n{}", out.swift);
        assert!(out.swift.contains(".onTapGesture { onRowTapped?() }"), "Container tap missing:\n{}", out.swift);
        // Should NOT synthesize duplicate legacy interaction params when explicit `on ... -> ...` is present
        assert!(!out.swift.contains("onDelBtn"), "must not emit duplicate legacy button callback:\n{}", out.swift);
    }
}

