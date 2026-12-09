use paperclip::semantic::{MemoryFileLoader, PcGraph};
use paperclip_html::css::lower_html_css;

#[test]
fn web_layer1_capability_fallbacks_emit_glass_squircle_contrast_and_icons() {
    let tokens = r#"
public token overlay = oklch(0.98 0.004 85)
public token borderStrong = oklch(0.71 0.006 85)
public token radiusCard = continuous(14px)
public token filterIcon = icon(sf: "line.3.horizontal.decrease", material: "tune")
"#;
    let web = r#"
target html
import "./tokens.pc" as t

public component GlassCard {
  render article {
    style {
      background: glass(blur: 18px, fallback: t.overlay)
      borderRadius: continuous(14px)
      borderWidth: hairline
      contrastEdge: t.borderStrong
    }
    span {
      style {
        textStyle: "headline"
      }
      text t.filterIcon
    }
    button {
      style {
        borderRadius: concentric(28px, 16px)
      }
      text "Apply"
    }
  }
}
"#;
    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens)
        .with_file("web.pc", web);
    let graph = PcGraph::load("web.pc", &loader).expect("load web graph");
    let lowered = lower_html_css(&graph).expect("lower html css");

    // Glass + reduced transparency fallback MUST preserve reactive CSS custom property `var(--overlay, ...)`
    assert!(
        lowered.css.contains("color-mix(in oklch, var(--overlay,"),
        "expected reactive CSS var(--overlay, ...) inside glass color-mix:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("backdrop-filter: blur(18px) saturate(1.4);"),
        "expected backdrop-filter in CSS:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("-webkit-backdrop-filter: blur(18px) saturate(1.4);"),
        "expected -webkit-backdrop-filter in CSS:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (prefers-reduced-transparency: reduce)")
            && lowered.css.contains("background: var(--overlay,"),
        "expected reactive var(--overlay, ...) in reduced-transparency fallback media rule:\n{}",
        lowered.css
    );
    // Continuous squircle & concentric fallback
    assert!(
        lowered.css.contains("border-radius: 14px;")
            && lowered.css.contains("corner-shape: superellipse(1.3);"),
        "expected continuous squircle fallback:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("border-radius: max(4px, calc(28px - 16px));"),
        "expected concentric radius calc:\n{}",
        lowered.css
    );
    // Hairline + prefers-contrast: more
    assert!(
        lowered.css.contains("border-width: 1px;"),
        "expected hairline border-width:\n{}",
        lowered.css
    );
    assert!(
        lowered.css.contains("@media (prefers-contrast: more)")
            && lowered.css.contains("outline: 1px solid"),
        "expected prefers-contrast fallback:\n{}",
        lowered.css
    );
    // Semantic icon resolved to Material name on Web
    let html_json = serde_json::to_string(&lowered.components).unwrap();
    assert!(
        html_json.contains("\"tune\""),
        "expected Material icon name `tune` on Web:\n{html_json}"
    );
}
