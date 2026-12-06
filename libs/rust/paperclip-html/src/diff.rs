//! Structural VDOM + CSSOM differ for `target html`.
//!
//! Compares two [`HtmlCssOutput`] snapshots and produces minimal atomic [`HtmlPatch`]
//! operations so browser hosts mutate live DOM nodes and `CSSStyleSheet` rules in place
//! without `innerHTML` teardown — preserving focus, scroll position, CSS transitions, and
//! mounted cross-target child engines (`UpdateMount`).

use std::collections::BTreeMap;

use paperclip_engine::RenderedNode;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::css::{CssRule, FrameBounds, HtmlCssOutput, HtmlNode};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HtmlPatch {
    // ── Stylesheet (CSSOM) patches ─────────────────────────────────────────
    SetRootTokens {
        tokens: BTreeMap<String, String>,
    },
    InsertCssRule {
        index: usize,
        css_text: String,
    },
    DeleteCssRule {
        index: usize,
    },
    ReplaceCssRule {
        index: usize,
        css_text: String,
    },

    // ── Artboard frame patches ─────────────────────────────────────────────
    AddFrame {
        index: usize,
        bounds: Option<FrameBounds>,
        node: HtmlNode,
    },
    RemoveFrame {
        index: usize,
    },
    UpdateFrameBounds {
        index: usize,
        bounds: Option<FrameBounds>,
    },

    // ── DOM Tree (VDOM) patches ────────────────────────────────────────────
    SetAttr {
        frame: usize,
        path: Vec<usize>,
        name: String,
        value: Option<String>,
    },
    SetClass {
        frame: usize,
        path: Vec<usize>,
        class_name: String,
    },
    SetText {
        frame: usize,
        path: Vec<usize>,
        value: String,
    },
    InsertChild {
        frame: usize,
        parent_path: Vec<usize>,
        index: usize,
        node: HtmlNode,
    },
    RemoveChild {
        frame: usize,
        parent_path: Vec<usize>,
        index: usize,
    },
    ReplaceNode {
        frame: usize,
        path: Vec<usize>,
        node: HtmlNode,
    },

    // ── Cross-target mount patches (preserves live child WebGL/Brushwork!) ─
    UpdateMount {
        frame: usize,
        path: Vec<usize>,
        params: Map<String, Value>,
        variants: BTreeMap<String, bool>,
    },
}

/// Format a [`CssRule`] as a single valid CSSOM rule string accepted by
/// `CSSStyleSheet.insertRule(cssText, index)`.
pub fn format_css_rule(rule: &CssRule) -> String {
    let decls = rule
        .declarations
        .iter()
        .map(|(k, v)| format!("{k}: {v};"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut inner = format!("{} {{ {decls} }}", rule.selector);
    if let Some(ref supports) = rule.supports {
        let s = supports.trim();
        inner = if s.starts_with("@supports") {
            format!("{s} {{ {inner} }}")
        } else {
            format!("@supports {s} {{ {inner} }}")
        };
    }
    if let Some(ref container) = rule.container {
        let c = container.trim();
        inner = if c.starts_with("@container") {
            format!("{c} {{ {inner} }}")
        } else {
            format!("@container {c} {{ {inner} }}")
        };
    }
    if let Some(ref media) = rule.media {
        let m = media.trim();
        inner = if m.starts_with("@media") {
            format!("{m} {{ {inner} }}")
        } else {
            format!("@media {m} {{ {inner} }}")
        };
    }
    inner
}

/// Extract `:root` CSS custom properties (`--foo: bar`) from a rule list.
pub fn extract_root_tokens(rules: &[CssRule]) -> BTreeMap<String, String> {
    let mut tokens = BTreeMap::new();
    for rule in rules {
        if rule.selector == ":root"
            && rule.media.is_none()
            && rule.container.is_none()
            && rule.supports.is_none()
        {
            for (k, v) in &rule.declarations {
                if k.starts_with("--") {
                    tokens.insert(k.clone(), v.clone());
                }
            }
        }
    }
    tokens
}

/// Collect non-`:root` CSSOM rule strings in deterministic order.
pub fn collect_non_root_css_rules(output: &HtmlCssOutput) -> Vec<String> {
    let mut rules: Vec<String> = output
        .rules
        .iter()
        .filter(|r| {
            !(r.selector == ":root"
                && r.media.is_none()
                && r.container.is_none()
                && r.supports.is_none())
        })
        .map(format_css_rule)
        .collect();
    for kf in &output.keyframes {
        rules.push(kf.clone());
    }
    rules
}

/// Compute minimal atomic [`HtmlPatch`] operations transforming `prev` into `next`.
pub fn diff_html(prev: &HtmlCssOutput, next: &HtmlCssOutput) -> Vec<HtmlPatch> {
    let mut patches = Vec::new();

    // 1. Diff `:root` custom property tokens
    let prev_tokens = extract_root_tokens(&prev.rules);
    let next_tokens = extract_root_tokens(&next.rules);
    if prev_tokens != next_tokens {
        patches.push(HtmlPatch::SetRootTokens {
            tokens: next_tokens,
        });
    }

    // 2. Diff CSSOM rules (in-place replace for shared prefix, insert/delete tail)
    let prev_rules = collect_non_root_css_rules(prev);
    let next_rules = collect_non_root_css_rules(next);
    let shared_rules = prev_rules.len().min(next_rules.len());
    for i in 0..shared_rules {
        if prev_rules[i] != next_rules[i] {
            patches.push(HtmlPatch::ReplaceCssRule {
                index: i,
                css_text: next_rules[i].clone(),
            });
        }
    }
    if next_rules.len() > prev_rules.len() {
        for (i, css_text) in next_rules.iter().enumerate().skip(prev_rules.len()) {
            patches.push(HtmlPatch::InsertCssRule {
                index: i,
                css_text: css_text.clone(),
            });
        }
    } else if prev_rules.len() > next_rules.len() {
        for i in (next_rules.len()..prev_rules.len()).rev() {
            patches.push(HtmlPatch::DeleteCssRule { index: i });
        }
    }

    // 3. Diff rendered artboard frames (fallback to lowered components when frames are empty)
    let prev_frames = effective_frames(prev);
    let next_frames = effective_frames(next);
    let shared_frames = prev_frames.len().min(next_frames.len());
    for i in 0..shared_frames {
        if prev_frames[i].0 != next_frames[i].0 {
            patches.push(HtmlPatch::UpdateFrameBounds {
                index: i,
                bounds: next_frames[i].0.clone(),
            });
        }
        diff_node(i, &mut Vec::new(), &prev_frames[i].1, &next_frames[i].1, &mut patches);
    }
    if next_frames.len() > prev_frames.len() {
        for (i, (bounds, node)) in next_frames.iter().enumerate().skip(prev_frames.len()) {
            patches.push(HtmlPatch::AddFrame {
                index: i,
                bounds: bounds.clone(),
                node: node.clone(),
            });
        }
    } else if prev_frames.len() > next_frames.len() {
        for i in (next_frames.len()..prev_frames.len()).rev() {
            patches.push(HtmlPatch::RemoveFrame { index: i });
        }
    }

    patches
}

/// Resolve the rendered artboard frames from an [`HtmlCssOutput`]:
/// every top-level renderable component AND every bare top-level root frame gets its own artboard,
/// matching original Paperclip's one-canvas-per-root-node model.
pub fn effective_frames(output: &HtmlCssOutput) -> Vec<(Option<FrameBounds>, HtmlNode)> {
    let mut out: Vec<(Option<FrameBounds>, HtmlNode)> = output
        .components
        .iter()
        .map(|c| (c.frame.clone(), c.root.clone()))
        .collect();
    out.extend(output.frames.iter().cloned());
    out
}

fn diff_node(
    frame: usize,
    path: &mut Vec<usize>,
    prev: &HtmlNode,
    next: &HtmlNode,
    patches: &mut Vec<HtmlPatch>,
) {
    match (prev, next) {
        (
            HtmlNode::Element {
                tag: pt,
                class_name: pc,
                attrs: pa,
                children: pch,
                ..
            },
            HtmlNode::Element {
                tag: nt,
                class_name: nc,
                attrs: na,
                children: nch,
                ..
            },
        ) if pt == nt => {
            if pc != nc {
                patches.push(HtmlPatch::SetClass {
                    frame,
                    path: path.clone(),
                    class_name: nc.clone(),
                });
            }
            // Removed attributes
            for k in pa.keys() {
                if !na.contains_key(k) {
                    patches.push(HtmlPatch::SetAttr {
                        frame,
                        path: path.clone(),
                        name: k.clone(),
                        value: None,
                    });
                }
            }
            // Added / changed attributes
            for (k, v) in na {
                if pa.get(k) != Some(v) {
                    patches.push(HtmlPatch::SetAttr {
                        frame,
                        path: path.clone(),
                        name: k.clone(),
                        value: Some(v.clone()),
                    });
                }
            }
            // Children diff
            let shared = pch.len().min(nch.len());
            for i in 0..shared {
                path.push(i);
                diff_node(frame, path, &pch[i], &nch[i], patches);
                path.pop();
            }
            if nch.len() > pch.len() {
                for (i, child) in nch.iter().enumerate().skip(pch.len()) {
                    patches.push(HtmlPatch::InsertChild {
                        frame,
                        parent_path: path.clone(),
                        index: i,
                        node: child.clone(),
                    });
                }
            } else if pch.len() > nch.len() {
                for i in (nch.len()..pch.len()).rev() {
                    patches.push(HtmlPatch::RemoveChild {
                        frame,
                        parent_path: path.clone(),
                        index: i,
                    });
                }
            }
        }
        (
            HtmlNode::Text {
                value: pv,
                class_name: pc,
                ..
            },
            HtmlNode::Text {
                value: nv,
                class_name: nc,
                ..
            },
        ) => {
            if pv != nv {
                patches.push(HtmlPatch::SetText {
                    frame,
                    path: path.clone(),
                    value: nv.clone(),
                });
            }
            if pc != nc {
                patches.push(HtmlPatch::SetClass {
                    frame,
                    path: path.clone(),
                    class_name: nc.clone().unwrap_or_default(),
                });
            }
        }
        (
            HtmlNode::MountedTarget {
                target: pt,
                component_name: pcomp,
                source_file: pfile,
                class_name: pc,
                params: pp,
                variants: pvars,
                ..
            },
            HtmlNode::MountedTarget {
                target: nt,
                component_name: ncomp,
                source_file: nfile,
                class_name: nc,
                params: np,
                variants: nvars,
                ..
            },
        ) if pt == nt && pcomp == ncomp && pfile == nfile => {
            if pc != nc {
                patches.push(HtmlPatch::SetClass {
                    frame,
                    path: path.clone(),
                    class_name: nc.clone(),
                });
            }
            if pp != np || pvars != nvars {
                patches.push(HtmlPatch::UpdateMount {
                    frame,
                    path: path.clone(),
                    params: np.clone(),
                    variants: nvars.clone(),
                });
            }
        }
        (
            HtmlNode::SlotPlaceholder {
                name: pn,
                fallback: pf,
            },
            HtmlNode::SlotPlaceholder {
                name: nn,
                fallback: nf,
            },
        ) if pn == nn && pf == nf => {}
        _ => {
            patches.push(HtmlPatch::ReplaceNode {
                frame,
                path: path.clone(),
                node: next.clone(),
            });
        }
    }
}

/// Build the universal [`RenderedNode`] provenance tree for an [`HtmlCssOutput`].
pub fn build_html_rendered_tree(output: &HtmlCssOutput) -> Vec<RenderedNode> {
    effective_frames(output)
        .into_iter()
        .enumerate()
        .map(|(frame_idx, (_, root))| build_node(frame_idx, &[], &root))
        .collect()
}

fn build_node(frame: usize, path: &[usize], node: &HtmlNode) -> RenderedNode {
    let id = if path.is_empty() {
        format!("frame:{frame}")
    } else {
        let segs = path
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(".");
        format!("frame:{frame}/{segs}")
    };
    match node {
        HtmlNode::Element {
            source_id,
            tag,
            name,
            children,
            ..
        } => {
            let label = match name {
                Some(n) => format!("{tag} {n}"),
                None => tag.clone(),
            };
            let child_nodes = children
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let mut next_path = path.to_vec();
                    next_path.push(i);
                    build_node(frame, &next_path, c)
                })
                .collect();
            RenderedNode {
                id,
                source_id: source_id.clone(),
                instance_id: None,
                label,
                kind: format!("html:{tag}"),
                mount_target: None,
                children: child_nodes,
            }
        }
        HtmlNode::Text {
            source_id, value, ..
        } => {
            let preview: String = value.chars().take(28).collect();
            RenderedNode {
                id,
                source_id: source_id.clone(),
                instance_id: None,
                label: format!("\"{preview}\""),
                kind: "html:text".to_string(),
                mount_target: None,
                children: Vec::new(),
            }
        }
        HtmlNode::SlotPlaceholder { name, fallback } => {
            let child_nodes = fallback
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let mut next_path = path.to_vec();
                    next_path.push(i);
                    build_node(frame, &next_path, c)
                })
                .collect();
            RenderedNode {
                id,
                source_id: format!("slot:{name}"),
                instance_id: None,
                label: format!("slot {name}"),
                kind: "html:slot".to_string(),
                mount_target: None,
                children: child_nodes,
            }
        }
        HtmlNode::MountedTarget {
            source_id,
            target,
            component_name,
            ..
        } => RenderedNode {
            id,
            source_id: source_id.clone(),
            instance_id: Some(format!("{target}:{component_name}")),
            label: format!("{component_name} ({target})"),
            kind: "mount".to_string(),
            mount_target: Some(target.clone()),
            children: Vec::new(),
        },
    }
}
