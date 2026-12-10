//! `dotwork heal` — Zero-LLM Deterministic Layout & Chaos Monkey Self-Healer.
//!
//! Runs the live headless Chrome layout oracle (optionally with `--fuzz`: 320px narrow,
//! 2x German compounds, RTL Arabic, 135% Dynamic Type zoom). When any tile reports
//! `horizontalOverflow`, `clippedNodes`, or `<44px` `smallTouchTargets`, deterministically
//! patches the `.pc` AST in pure Rust (`minWidth: 0px`, `maxWidth: 100%`, `overflowWrap: anywhere`,
//! `flexWrap: wrap`, `minHeight: 44px`), serializes via `paperclip::serialize_document`,
//! and re-verifies in Chrome — zero LLM tokens required!

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::{
    parse_document, serialize_document, ChildNode, Decl, ElementNode, Expr, Span, StyleBlock,
};
use serde_json::{json, Value};

use crate::agent_cmd::resolve_project_root_or;
use crate::exit;
use crate::visual_matrix::run_visual_matrix_for_file_with_fuzz;

const HEAL_USAGE: &str = "\
Usage: dotwork heal <file.pc> [--fuzz] [--out <sheet.png>] [--dry-run] [--json]

Zero-LLM deterministic layout & Chaos Monkey self-healer:
Audits `<file.pc>` in headless Chrome (including 320px, 2x German, RTL Arabic, 135% Zoom when
`--fuzz` is set), patches overflow/clipping/<44px defects directly on the `.pc` AST, and
re-verifies in Chrome until layout passes.";

pub fn run_heal_cli(args: &[String]) -> u8 {
    let mut file_path: Option<String> = None;
    let mut fuzz = false;
    let mut out_png: Option<String> = None;
    let mut dry_run = false;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HEAL_USAGE}");
                return exit::DONE;
            }
            "--fuzz" => fuzz = true,
            "--dry-run" => dry_run = true,
            "--json" => as_json = true,
            "--out" | "-o" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("dotwork heal: --out requires a PNG path.");
                    return exit::USAGE;
                }
                out_png = Some(args[i].clone());
            }
            flag if flag.starts_with('-') => {
                eprintln!("dotwork heal: unknown flag `{flag}`.\n{HEAL_USAGE}");
                return exit::USAGE;
            }
            pos => file_path = Some(pos.to_string()),
        }
        i += 1;
    }

    let Some(pc_file) = file_path else {
        eprintln!("dotwork heal: missing <file.pc>.\n{HEAL_USAGE}");
        return exit::USAGE;
    };

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match execute_heal_local(&cwd, &pc_file, fuzz, out_png.as_deref(), dry_run) {
        Ok(val) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                );
            } else {
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let healed = val.get("healed").and_then(Value::as_bool).unwrap_or(false);
                let patches = val.get("patchesApplied").and_then(Value::as_u64).unwrap_or(0);
                let before_fail = val.get("beforeFailedTiles").and_then(Value::as_u64).unwrap_or(0);
                let after_fail = val.get("afterFailedTiles").and_then(Value::as_u64).unwrap_or(0);
                let total = val.get("tileCount").and_then(Value::as_u64).unwrap_or(0);
                println!(
                    "{} `{pc_file}`: {before_fail} -> {after_fail} failing tile(s) out of {total} ({patches} AST patch(es), healed={healed})",
                    if ok { "OK" } else { "FAIL" }
                );
            }
            if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                exit::DONE
            } else {
                exit::COMMAND_ERROR
            }
        }
        Err(msg) => {
            if as_json {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("dotwork heal: {msg}");
            }
            exit::COMMAND_ERROR
        }
    }
}

pub(crate) fn execute_heal_local(
    cwd: &Path,
    pc_path: &str,
    fuzz: bool,
    out_png: Option<&str>,
    dry_run: bool,
) -> Result<Value, String> {
    let full = {
        let p = PathBuf::from(pc_path);
        if p.is_absolute() { p } else { cwd.join(p) }
    };
    let root = resolve_project_root_or(&full, cwd);
    let rel = full
        .strip_prefix(&root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| pc_path.replace('\\', "/"));

    let out_png_pb = out_png.map(|p| {
        let pb = PathBuf::from(p);
        if pb.is_absolute() { pb } else { cwd.join(pb) }
    });

    // Pass 1: Measure current layout (with optional Chaos --fuzz).
    let before = run_visual_matrix_for_file_with_fuzz(
        &root,
        &rel,
        None,
        &BTreeMap::new(),
        out_png_pb.as_deref(),
        None,
        fuzz,
    )?;

    let before_failed = before
        .layout_report
        .as_ref()
        .map(|r| r.failed_count)
        .unwrap_or(0);
    let tile_count = before
        .layout_report
        .as_ref()
        .map(|r| r.tile_count)
        .unwrap_or(before.case_count);

    if before.layout_passed {
        return Ok(json!({
            "ok": true,
            "path": rel,
            "fuzz": fuzz,
            "healed": false,
            "patchesApplied": 0,
            "tileCount": tile_count,
            "beforeFailedTiles": 0,
            "afterFailedTiles": 0,
            "contactSheetPath": before.contact_sheet_path,
        }));
    }

    let original_src = fs::read_to_string(&full)
        .map_err(|e| format!("Failed to read `{}`: {e}", full.display()))?;
    let mut doc = parse_document(&original_src, &rel)
        .map_err(|e| format!("Failed to parse `{rel}`: {e}"))?;

    let mut patches_applied = 0usize;
    let mut patch_log: Vec<String> = Vec::new();
    let mut current_report = before.layout_report.clone();
    let mut after = before;

    // Up to 2 surgical `data-pc-id` passes: Pass 1 heals initially reported offending nodes;
    // if another sibling becomes exposed after Pass 1, Pass 2 heals only those newly reported nodes.
    for _pass in 0..2 {
        let mut need_overflow_fix = false;
        let mut need_touch_fix = false;
        let mut overflow_target_ids: BTreeSet<String> = BTreeSet::new();
        let mut touch_target_ids: BTreeSet<String> = BTreeSet::new();
        let mut german_fuzz_failed = false;
        if let Some(ref lr) = current_report {
            for tile in &lr.tiles {
                if tile.horizontal_overflow || tile.vertical_clipped || !tile.clipped_nodes.is_empty() {
                    need_overflow_fix = true;
                    if tile.id.contains("german_2x") {
                        german_fuzz_failed = true;
                    }
                    for oid in &tile.overflow_node_ids {
                        overflow_target_ids.insert(oid.clone());
                    }
                }
                if !tile.small_touch_targets.is_empty() {
                    need_touch_fix = true;
                    for tid in &tile.small_touch_node_ids {
                        touch_target_ids.insert(tid.clone());
                    }
                }
            }
        }
        let pass_before = patches_applied;
        for comp in &mut doc.components {
            if let Some(ref mut root_el) = comp.render {
                heal_element_tree(
                    root_el,
                    true,
                    false,
                    need_overflow_fix,
                    need_touch_fix,
                    german_fuzz_failed,
                    &overflow_target_ids,
                    &touch_target_ids,
                    &mut patches_applied,
                    &mut patch_log,
                );
            }
        }
        if patches_applied == pass_before {
            break;
        }
        let healed_src = serialize_document(&doc);
        if !dry_run {
            fs::write(&full, &healed_src)
                .map_err(|e| format!("Failed to write healed `{}`: {e}", full.display()))?;
        }
        after = run_visual_matrix_for_file_with_fuzz(
            &root,
            &rel,
            if dry_run { Some(healed_src.as_str()) } else { None },
            &BTreeMap::new(),
            out_png_pb.as_deref(),
            None,
            fuzz,
        )?;
        current_report = after.layout_report.clone();
        if after.layout_passed {
            break;
        }
    }

    let after_failed = after
        .layout_report
        .as_ref()
        .map(|r| r.failed_count)
        .unwrap_or(0);

    Ok(json!({
        "ok": after.layout_passed,
        "path": rel,
        "fuzz": fuzz,
        "dryRun": dry_run,
        "healed": patches_applied > 0 && after.layout_passed,
        "patchesApplied": patches_applied,
        "patchLog": patch_log,
        "tileCount": tile_count,
        "beforeFailedTiles": before_failed,
        "afterFailedTiles": after_failed,
        "contactSheetPath": after.contact_sheet_path,
        "layoutReport": after.layout_report,
    }))
}

fn subtree_contains_any_id(el: &ElementNode, ids: &BTreeSet<String>) -> bool {
    if ids.contains(&el.id) {
        return true;
    }
    for ch in &el.children {
        match ch {
            ChildNode::Element(c) if subtree_contains_any_id(c, ids) => return true,
            ChildNode::Slot { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(c) = sc {
                        if subtree_contains_any_id(c, ids) {
                            return true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn heal_element_tree(
    el: &mut ElementNode,
    is_root: bool,
    inside_overflow_target: bool,
    fix_overflow: bool,
    fix_touch: bool,
    german_fuzz_failed: bool,
    overflow_target_ids: &BTreeSet<String>,
    touch_target_ids: &BTreeSet<String>,
    patches: &mut usize,
    log: &mut Vec<String>,
) {
    let tag = el.tag.to_ascii_lowercase();
    // Never mutate SVG vector primitives (avoids injecting empty `style {}` on `<path>`/`<polygon>`).
    if matches!(
        tag.as_str(),
        "svg" | "path" | "circle" | "ellipse" | "rect" | "line" | "polyline" | "polygon" | "defs" | "g" | "lineargradient" | "radialgradient" | "stop" | "text" | "tspan"
    ) {
        return;
    }

    let has_children = !el.children.is_empty();
    let el_label = el.name.clone().unwrap_or_else(|| tag.clone());
    let has_text_child = el
        .children
        .iter()
        .any(|c| matches!(c, ChildNode::Text { .. }));
    let is_interactive = matches!(tag.as_str(), "button" | "a" | "input" | "select" | "textarea");

    // Surgical targeting: when Chrome reported specific offending `data-pc-id` nodes,
    // patch ONLY those nodes, their text descendants, and their ancestor layout containers!
    let is_direct_overflow_target =
        overflow_target_ids.is_empty() || inside_overflow_target || overflow_target_ids.contains(&el.id);
    let overflow_in_scope = fix_overflow
        && (is_root
            || is_direct_overflow_target
            || subtree_contains_any_id(el, overflow_target_ids));
    let touch_in_scope = fix_touch
        && is_interactive
        && (touch_target_ids.is_empty() || touch_target_ids.contains(&el.id));

    if el.namespace.is_none() && (overflow_in_scope || touch_in_scope) {
        let base = ensure_base_style(el);

        if overflow_in_scope {
            if is_root {
                if let Some(pos) = base.declarations.iter().position(|d| d.name == "width") {
                    if let Expr::Measurement { value, unit } = &base.declarations[pos].value {
                        if unit == "px" && *value > 320.0 {
                            let w_px = *value;
                            base.declarations[pos].value = Expr::Measurement {
                                value: 100.0,
                                unit: "%".into(),
                            };
                            ensure_decl(
                                base,
                                "maxWidth",
                                Expr::Measurement {
                                    value: w_px,
                                    unit: "px".into(),
                                },
                                true,
                            );
                            *patches += 1;
                            log.push(format!("root: converted fixed width {w_px}px -> width: 100% + maxWidth: {w_px}px"));
                        }
                    }
                } else if ensure_decl(base, "maxWidth", Expr::Measurement { value: 100.0, unit: "%".into() }, false) {
                    *patches += 1;
                    log.push("root: ensured maxWidth <= 100%".into());
                }
            }

            let is_flex = base
                .declarations
                .iter()
                .any(|d| d.name == "display" && matches!(d.value.as_str_like(), Some("flex" | "inline-flex")));
            let is_col = base
                .declarations
                .iter()
                .any(|d| d.name == "flexDirection" && d.value.as_str_like() == Some("column"));
            let is_grid = base
                .declarations
                .iter()
                .any(|d| d.name == "display" && matches!(d.value.as_str_like(), Some("grid" | "inline-grid")));

            if is_flex || is_grid || (is_direct_overflow_target && has_children) {
                if ensure_decl(base, "minWidth", Expr::Measurement { value: 0.0, unit: "px".into() }, false) {
                    *patches += 1;
                }
                if ensure_decl(base, "maxWidth", Expr::Measurement { value: 100.0, unit: "%".into() }, false) {
                    *patches += 1;
                }
            }
            if is_flex && !is_col {
                if ensure_decl(base, "flexWrap", Expr::Keyword("wrap".into()), false) {
                    *patches += 1;
                    log.push(format!("{el_label}: added flexWrap: wrap"));
                }
            }

            if is_direct_overflow_target {
                let before_len = base.declarations.len();
                base.declarations.retain(|d| {
                    if d.name == "whiteSpace" && d.value.as_str_like() == Some("nowrap") {
                        return false;
                    }
                    if d.name == "flexShrink"
                        && matches!(d.value.as_f64(), Some(n) if n == 0.0)
                        && has_text_child
                    {
                        return false;
                    }
                    true
                });
                if base.declarations.len() < before_len {
                    *patches += before_len - base.declarations.len();
                    log.push(format!("{el_label}: removed nowrap/flexShrink:0"));
                }

                // Prefer `break-word` (never breaks short English words like "Latency" mid-syllable!);
                // escalate to `anywhere` only when German 2x compound-word chaos overflow failed!
                if has_text_child || matches!(tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "span" | "label" | "button") {
                    let wrap_mode = if german_fuzz_failed { "anywhere" } else { "break-word" };
                    if ensure_decl(base, "overflowWrap", Expr::Keyword(wrap_mode.into()), false) {
                        *patches += 1;
                    }
                    if ensure_decl(base, "minWidth", Expr::Measurement { value: 0.0, unit: "px".into() }, false) {
                        *patches += 1;
                    }
                }
            }
        }

        if touch_in_scope {
            if ensure_decl(base, "minHeight", Expr::Measurement { value: 44.0, unit: "px".into() }, true) {
                *patches += 1;
                log.push(format!("{el_label}: enforced minHeight: 44px"));
            }
            if ensure_decl(base, "minWidth", Expr::Measurement { value: 44.0, unit: "px".into() }, true) {
                *patches += 1;
            }
        }
    }

    let next_inside = inside_overflow_target || overflow_target_ids.contains(&el.id);
    for ch in &mut el.children {
        match ch {
            ChildNode::Element(child_el) => {
                heal_element_tree(
                    child_el,
                    false,
                    next_inside,
                    fix_overflow,
                    fix_touch,
                    german_fuzz_failed,
                    overflow_target_ids,
                    touch_target_ids,
                    patches,
                    log,
                );
            }
            ChildNode::Slot { children, .. } => {
                for sc in children {
                    if let ChildNode::Element(child_el) = sc {
                        heal_element_tree(
                            child_el,
                            false,
                            next_inside,
                            fix_overflow,
                            fix_touch,
                            german_fuzz_failed,
                            overflow_target_ids,
                            touch_target_ids,
                            patches,
                            log,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

fn ensure_base_style(el: &mut ElementNode) -> &mut StyleBlock {
    if let Some(pos) = el.styles.iter().position(|s| s.is_base()) {
        return &mut el.styles[pos];
    }
    el.styles.insert(
        0,
        StyleBlock {
            id: format!("st_heal_{}", el.id),
            is_public: false,
            name: None,
            variant_combos: Vec::new(),
            pseudo: None,
            global_target: None,
            extends: Vec::new(),
            declarations: Vec::new(),
            nested_styles: Vec::new(),
            span: Span::default(),
        },
    );
    &mut el.styles[0]
}

/// Insert `name: value` if absent (or overwrite when `force_min_44` is true and existing value < 44px).
fn ensure_decl(block: &mut StyleBlock, name: &str, value: Expr, force_min_44: bool) -> bool {
    if let Some(existing) = block.declarations.iter_mut().find(|d| d.name == name) {
        if force_min_44 {
            if let Some(n) = existing.value.as_f64() {
                if n < 44.0 {
                    existing.value = value;
                    return true;
                }
            }
        }
        return false;
    }
    block.declarations.push(Decl {
        id: format!("d_heal_{name}"),
        name: name.to_string(),
        value,
        span: Span::default(),
    });
    true
}
