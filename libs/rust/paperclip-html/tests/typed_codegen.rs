use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use paperclip::{eval_expr_with_props, Expr, MemoryFileLoader, PcGraph, RefPath};
use paperclip_html::{emit_react_dts, emit_react_tsx, lower_html_css, HtmlNode};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn typed_pc_react_codegen_is_hoc_safe_narrowed_and_passes_strict_tsc() {
    let tokens_src = r#"target any

public namespace theme {
  public token accent: color = #3b82f6
  public token space03: length = 8px
}
"#;

    let types_src = r#"target any

public type Direction = "row" | "column"

public type Border = {
  width: length
  style: "solid" | "dashed"
  color: color
}

public type Layout =
  | { display: "block", gap?: length }
  | { display: "flex", direction: Direction, gap?: length }
  | { display: "grid", columns: int, gap?: length }

public namespace ui {
  public type Tone = "neutral" | "accent"
}
"#;

    let card_src = r#"target html

import "./tokens.pc" as tok
import "./types.pc" as t

public component Card {
  script(src: "./Card.tsx", target: "react")

  prop title: string
  prop tone: t.ui.Tone = "neutral"
  prop layout: t.Layout = { display: "flex", direction: "column", gap: var(tok.theme.space03) }
  prop padding: insets = 12px
  prop rotate: angle = 0deg
  prop border?: t.Border

  variant hover trigger { ":hover" }
  variant isFlex trigger { layout.display == "flex" }
  variant isGrid trigger { layout.display == "grid" }
  variant hasBorder trigger { border }

  render div root {
    style {
      display: layout.display
      gap: layout.gap
      padding: padding
      rotate: rotate
    }
    style variant isFlex {
      flexDirection: layout.direction
    }
    style variant isGrid {
      gridTemplateColumns: repeat(layout.columns, 1fr)
    }
    style variant hasBorder {
      borderWidth: border.width
      borderColor: border.color
    }
    span label {
      text title
    }
  }
}
"#;

    let page_src = r#"target html

import "./tokens.pc" as tok
import "./card.pc" as c

public component Page {
  render div root {
    c.Card(
      title: "Hello",
      tone: "accent",
      layout: { display: "grid", columns: 3, gap: 12px },
      padding: { top: 8px, right: 12px, bottom: 8px, left: 12px },
      border: { width: 2px, style: "solid", color: var(tok.theme.accent) },
      hover: true
    )
  }
}
"#;

    let loader = MemoryFileLoader::default()
        .with_file("tokens.pc", tokens_src)
        .with_file("types.pc", types_src)
        .with_file("card.pc", card_src)
        .with_file("page.pc", page_src);

    // 1. Compile types.pc (pure types file -> zero unused React import!)
    let types_graph = PcGraph::load("types.pc", &loader).expect("load types.pc");
    let types_out = lower_html_css(&types_graph).expect("lower types.pc");
    let types_tsx = emit_react_tsx(&types_out, "");
    assert!(
        !types_tsx.contains("import React"),
        "pure types.pc.tsx should not emit unused React import:\n{types_tsx}"
    );
    assert!(types_tsx.contains("export type PcLength = number | string;"));
    assert!(types_tsx.contains("export type Direction = \"row\" | \"column\";"));
    assert!(types_tsx.contains("export type Border = { width: PcLength; style: \"solid\" | \"dashed\"; color: string };"));
    assert!(types_tsx.contains("export type Layout ="));
    assert!(types_tsx.contains("export namespace ui {\n  export type Tone = \"neutral\" | \"accent\";\n}"));

    // 2. Compile card.pc
    let card_graph = PcGraph::load("card.pc", &loader).expect("load card.pc");
    let card_out = lower_html_css(&card_graph).expect("lower card.pc");
    let card_tsx = emit_react_tsx(&card_out, "./card.pc.css");
    let card_dts = emit_react_dts(&card_out);

    assert!(
        card_tsx.contains("import type * as t from \"./types.pc.tsx\";"),
        "expected type-only import in card.pc.tsx:\n{card_tsx}"
    );
    assert!(
        card_dts.contains("import type * as t from \"./types.pc\";"),
        "expected type-only import in card.pc.d.ts:\n{card_dts}"
    );
    assert!(card_tsx.contains("  title: string;\n"), "required prop `title` must be non-optional:\n{card_tsx}");
    assert!(card_tsx.contains("  tone?: t.ui.Tone;\n"));
    assert!(card_tsx.contains("  layout?: t.Layout;\n"));
    assert!(card_tsx.contains("  padding?: PcInsets;\n"));
    assert!(card_tsx.contains("  rotate?: PcAngle;\n"));
    assert!(card_tsx.contains("  border?: t.Border;\n"));
    assert!(card_tsx.contains("  hover?: boolean;\n"), "CSS :hover variant stays optional boolean");
    assert!(
        !card_tsx.contains("  isFlex?: boolean;"),
        "derived prop-trigger variant `isFlex` must NOT be emitted as manual prop:\n{card_tsx}"
    );
    assert!(
        !card_tsx.contains("  hasBorder?: boolean;"),
        "derived prop-trigger variant `hasBorder` must NOT be emitted as manual prop:\n{card_tsx}"
    );
    assert!(card_tsx.contains("const _pcLen ="), "on-demand _pcLen helper emitted");
    assert!(card_tsx.contains("const _pcAngle ="), "on-demand _pcAngle helper emitted");
    assert!(card_tsx.contains("const _pcInsets ="), "on-demand _pcInsets helper emitted");
    assert!(
        card_tsx.contains("{props.title}") && !card_tsx.contains("{props.title ??"),
        "required prop text binding must emit clean `{{props.title}}` without unnecessary `??`:\n{card_tsx}"
    );
    assert!(
        card_tsx.contains("\"var(--theme-space03)\""),
        "token inside default record prop must stay reactive CSS var:\n{card_tsx}"
    );
    assert!(!card_tsx.contains("as any"), "generated TSX must contain zero `as any` casts:\n{card_tsx}");

    // Live HTML preview on Card activates `v-isFlex` by default (not `v-isGrid` or `v-hasBorder`)
    let card_root_cls = match &card_out.components[0].root {
        HtmlNode::Element { class_name, .. } => class_name.as_str(),
        _ => panic!("expected element root"),
    };
    assert!(card_root_cls.contains("v-isFlex"), "expected v-isFlex on default Card root: {card_root_cls}");
    assert!(!card_root_cls.contains("v-isGrid"), "did not expect v-isGrid on default Card root: {card_root_cls}");
    assert!(!card_root_cls.contains("v-hasBorder"), "did not expect v-hasBorder on default Card root: {card_root_cls}");

    // 3. Compile page.pc and verify instance switches live preview to `v-isGrid`
    let page_graph = PcGraph::load("page.pc", &loader).expect("load page.pc");
    let page_out = lower_html_css(&page_graph).expect("lower page.pc");
    let page_tsx = emit_react_tsx(&page_out, "./page.pc.css");
    assert!(
        page_tsx.contains("layout={{ display: \"grid\", columns: 3, gap: \"12px\" }}"),
        "expected typed JSX object prop in page.pc.tsx:\n{page_tsx}"
    );
    assert!(
        page_tsx.contains("padding={{ top: \"8px\", right: \"12px\", bottom: \"8px\", left: \"12px\" }}"),
        "expected typed JSX insets prop in page.pc.tsx:\n{page_tsx}"
    );
    assert!(
        page_tsx.contains("border={{ width: \"2px\", style: \"solid\", color: \"var(--theme-accent)\" }}"),
        "token inside instance record arg must preserve reactive var(--theme-accent):\n{page_tsx}"
    );
    if let HtmlNode::Element { children, .. } = &page_out.components[0].root {
        if let HtmlNode::Element { class_name, .. } = &children[0] {
            assert!(class_name.contains("v-isGrid"), "expected v-isGrid on grid Card instance: {class_name}");
            assert!(class_name.contains("v-hasBorder"), "expected v-hasBorder on bordered Card instance: {class_name}");
            assert!(!class_name.contains("v-isFlex"), "did not expect v-isFlex on grid Card instance: {class_name}");
        } else {
            panic!("expected Card instance element");
        }
    }

    // 4. Prove REAL strict `tsc --noEmit` compilation including a real React HOC using `Omit<BaseCardProps, "root">`!
    let ws = workspace_root();
    let tsc_bin = ws.join("node_modules/.bin/tsc");
    assert!(
        tsc_bin.exists(),
        "expected workspace tsc at {}",
        tsc_bin.display()
    );

    let tmp_dir = ws.join("libs/rust/target/tmp-typed-codegen-test");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("create tmp dir");

    fs::write(tmp_dir.join("types.pc.tsx"), &types_tsx).unwrap();
    fs::write(tmp_dir.join("card.pc.css"), &card_out.css).unwrap();
    fs::write(tmp_dir.join("card.pc.tsx"), &card_tsx).unwrap();
    fs::write(tmp_dir.join("page.pc.css"), &page_out.css).unwrap();
    fs::write(tmp_dir.join("page.pc.tsx"), &page_tsx).unwrap();

    // Real React HOC wrapping BaseCardProps with Omit — proves union field NEVER collapses!
    let hoc_tsx = r#"import React from "react";
import type { BaseCardProps } from "./card.pc.tsx";
import type { Border, Layout } from "./types.pc.tsx";

export type EnhancedCardProps = Omit<BaseCardProps, "root"> & {
  elevated?: boolean;
};

export function Card(
  Base: React.ForwardRefExoticComponent<BaseCardProps & React.RefAttributes<HTMLElement>>,
) {
  return React.forwardRef<HTMLElement, EnhancedCardProps>(function EnhancedCard(props, ref) {
    const { elevated, layout, border, ...rest } = props;
    // Discriminated union MUST remain intact after Omit<BaseCardProps, "root">!
    const layoutHint: string =
      layout?.display === "flex"
        ? layout.direction
        : layout?.display === "grid"
          ? String(layout.columns)
          : "block";
    const resolvedBorder: Border | undefined = border;
    const resolvedLayout: Layout | undefined = layout;
    return (
      <Base
        ref={ref}
        {...rest}
        layout={resolvedLayout}
        border={resolvedBorder}
        data-elevated={elevated ? layoutHint : undefined}
      />
    );
  });
}
"#;
    fs::write(tmp_dir.join("Card.tsx"), hoc_tsx).unwrap();

    let consumer_tsx = r##"import { Card } from "./card.pc.tsx";
import { Page } from "./page.pc.tsx";

export function App() {
  return (
    <div>
      <Card
        title="Flex Card"
        tone="accent"
        elevated
        layout={{ display: "flex", direction: "row", gap: 16 }}
        padding={{ top: 8, right: 12, bottom: 8, left: 12 }}
        rotate={45}
        border={{ width: 2, style: "solid", color: "#333" }}
      />
      <Card title="Minimal Grid" layout={{ display: "grid", columns: 4 }} padding={12} />
      <Page />
    </div>
  );
}
"##;
    fs::write(tmp_dir.join("consumer.tsx"), consumer_tsx).unwrap();
    fs::write(tmp_dir.join("css.d.ts"), "declare module \"*.css\";\n").unwrap();

    let react_types = ws.join("libs/ui/node_modules/@types/react");
    let tsconfig = format!(
        r#"{{
  "compilerOptions": {{
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "allowImportingTsExtensions": true,
    "noEmit": true,
    "skipLibCheck": true,
    "paths": {{
      "react": ["{rt}/index.d.ts"],
      "react/jsx-runtime": ["{rt}/jsx-runtime.d.ts"]
    }}
  }},
  "include": ["./**/*.ts", "./**/*.tsx"]
}}"#,
        rt = react_types.display()
    );
    fs::write(tmp_dir.join("tsconfig.json"), tsconfig).unwrap();

    let out = Command::new(&tsc_bin)
        .arg("-p")
        .arg(tmp_dir.join("tsconfig.json"))
        .output()
        .expect("run tsc");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let _ = fs::remove_dir_all(&tmp_dir);
    assert!(
        out.status.success(),
        "strict tsc --noEmit failed on generated typed pc-react + HOC!\nstdout:\n{stdout}\nstderr:\n{stderr}\n--- card.pc.tsx ---\n{card_tsx}\n--- page.pc.tsx ---\n{page_tsx}"
    );
}

#[test]
fn eval_expr_with_props_resolves_nested_record_member_paths() {
    let loader = MemoryFileLoader::default().with_file(
        "t.pc",
        r#"target any
public token borderCol: color = #445566
"#,
    );
    let graph = PcGraph::load("t.pc", &loader).expect("load graph");
    let mut props = BTreeMap::new();
    props.insert(
        "border".to_string(),
        Expr::Map(vec![
            (
                "width".to_string(),
                Expr::Measurement {
                    value: 2.0,
                    unit: "px".to_string(),
                },
            ),
            (
                "color".to_string(),
                Expr::Var(RefPath::single("borderCol")),
            ),
        ]),
    );
    let w = eval_expr_with_props(
        &graph,
        "t.pc",
        &Expr::Reference(RefPath {
            segments: vec!["border".to_string(), "width".to_string()],
        }),
        &props,
    );
    assert_eq!(
        w,
        Expr::Measurement {
            value: 2.0,
            unit: "px".to_string(),
        }
    );
    let c = eval_expr_with_props(
        &graph,
        "t.pc",
        &Expr::Reference(RefPath {
            segments: vec!["border".to_string(), "color".to_string()],
        }),
        &props,
    );
    assert_eq!(c, Expr::HexColor("#445566".to_string()));
}

#[test]
fn emit_react_dts_preserves_react_script_controller_prop_types() {
    let loader = MemoryFileLoader::default().with_file(
        "dialog.pc",
        r#"target html
public component KitDialog {
  script(src: "./dialog.controller.tsx", target: "react")
  prop title: string = "Confirm"
  render dialog root {
    h2 heading { text title }
  }
}
"#,
    );
    let graph = PcGraph::load("dialog.pc", &loader).expect("load graph");
    let output = lower_html_css(&graph).expect("lower html/css");
    let dts = emit_react_dts(&output);
    assert!(
        dts.contains("import type * as _script_0 from \"./dialog.controller\";"),
        "dts must import react script controller type:\n{dts}"
    );
    assert!(
        dts.contains("export declare const KitDialog: ReturnType<typeof _script_0.KitDialog>;"),
        "dts must type KitDialog via controller HOC ReturnType:\n{dts}"
    );
    assert!(
        dts.contains("export type KitDialogProps = React.ComponentProps<typeof KitDialog>;"),
        "dts must export wrapped KitDialogProps:\n{dts}"
    );
}
