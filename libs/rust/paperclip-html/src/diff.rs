//! Structural VDOM + CSSOM differ for `target html`.
//!
//! Compares two [`HtmlCssOutput`] snapshots and produces minimal atomic [`HtmlPatch`]
//! operations so browser hosts mutate live DOM nodes and `CSSStyleSheet` rules in place
//! without `innerHTML` teardown — preserving focus, scroll position, CSS transitions, and
//! mounted cross-target child engines (`UpdateMount`).

use std::collections::BTreeMap;

use paperclip::engine::{BindingSource, RenderedNode, VariantPin};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::css::{ComponentRefMeta, CssRule, FrameBounds, HtmlCssOutput, HtmlNode};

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
        /// Per-instance virtual ID addressing the exact mount instance (stable across sibling inserts).
        #[serde(default)]
        virt_id: String,
        frame: usize,
        path: Vec<usize>,
        params: Map<String, Value>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        bindings: BTreeMap<String, BindingSource>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pins: BTreeMap<String, VariantPin>,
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
    if let Some(ref pt) = rule.position_try {
        return format!("@position-try {pt} {{ {decls} }}");
    }
    let mut inner = format!("{} {{ {decls} }}", rule.selector);
    if rule.starting_style {
        inner = format!("@starting-style {{ {inner} }}");
    }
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
    if let Some(ref layer) = rule.layer {
        inner = format!("@layer {layer} {{ {inner} }}");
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct KeyedCssRule {
    key: String,
    css_text: String,
}

fn collect_keyed_non_root_css_rules(output: &HtmlCssOutput) -> Vec<KeyedCssRule> {
    let mut rules: Vec<KeyedCssRule> = output
        .rules
        .iter()
        .filter(|r| {
            !(r.selector == ":root"
                && r.media.is_none()
                && r.container.is_none()
                && r.supports.is_none())
        })
        .map(|r| {
            let key = format!(
                "{}|{}|{}|{}|{}|{}|{}",
                r.layer.as_deref().unwrap_or(""),
                r.media.as_deref().unwrap_or(""),
                r.container.as_deref().unwrap_or(""),
                r.supports.as_deref().unwrap_or(""),
                if r.starting_style { "1" } else { "0" },
                r.position_try.as_deref().unwrap_or(""),
                r.selector
            );
            KeyedCssRule {
                key,
                css_text: format_css_rule(r),
            }
        })
        .collect();
    for kf in &output.keyframes {
        let header = kf.split('{').next().unwrap_or(kf.as_str()).trim().to_string();
        rules.push(KeyedCssRule {
            key: format!("kf|{header}"),
            css_text: kf.clone(),
        });
    }
    rules
}

/// Collect non-`:root` CSSOM rule strings in deterministic order.
pub fn collect_non_root_css_rules(output: &HtmlCssOutput) -> Vec<String> {
    collect_keyed_non_root_css_rules(output)
        .into_iter()
        .map(|r| r.css_text)
        .collect()
}

/// Keyed CSSOM rule differ: preserves exact cascade order while avoiding $O(R)$ index cascades
/// when rules are inserted or deleted near the top of a stylesheet.
fn diff_css_rules(
    prev: &[KeyedCssRule],
    next: &[KeyedCssRule],
    patches: &mut Vec<HtmlPatch>,
) {
    // 1. Common prefix by selector key
    let mut prefix = 0;
    while prefix < prev.len() && prefix < next.len() && prev[prefix].key == next[prefix].key {
        if prev[prefix].css_text != next[prefix].css_text {
            patches.push(HtmlPatch::ReplaceCssRule {
                index: prefix,
                css_text: next[prefix].css_text.clone(),
            });
        }
        prefix += 1;
    }

    // 2. Common suffix by selector key (recorded, emitted at final indices after middle edits)
    let mut suffix = 0;
    while suffix < (prev.len() - prefix)
        && suffix < (next.len() - prefix)
        && prev[prev.len() - 1 - suffix].key == next[next.len() - 1 - suffix].key
    {
        suffix += 1;
    }

    let prev_mid = &prev[prefix..prev.len() - suffix];
    let next_mid = &next[prefix..next.len() - suffix];

    if prev_mid.is_empty() {
        // Pure insertion in the middle window (e.g. inserting 1 rule at index 0 -> 1 InsertCssRule!)
        for (offset, rule) in next_mid.iter().enumerate() {
            patches.push(HtmlPatch::InsertCssRule {
                index: prefix + offset,
                css_text: rule.css_text.clone(),
            });
        }
    } else if next_mid.is_empty() {
        // Pure deletion in the middle window (reverse order preserves earlier indices)
        for offset in (0..prev_mid.len()).rev() {
            patches.push(HtmlPatch::DeleteCssRule {
                index: prefix + offset,
            });
        }
    } else if prev_mid.len() * next_mid.len() <= 65_536 {
        // Keyed LCS over the bounded changed middle window
        let m = prev_mid.len();
        let n = next_mid.len();
        let mut dp = vec![vec![0u32; n + 1]; m + 1];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                if prev_mid[i].key == next_mid[j].key {
                    dp[i][j] = dp[i + 1][j + 1] + 1;
                } else {
                    dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
                }
            }
        }
        let mut matched_prev = vec![false; m];
        let mut matched_next = vec![false; n];
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < m && j < n {
            if prev_mid[i].key == next_mid[j].key {
                matched_prev[i] = true;
                matched_next[j] = true;
                pairs.push((i, j));
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
        // Delete unmatched prev rules in reverse order
        let mut mid_patches = Vec::new();
        for idx in (0..m).rev() {
            if !matched_prev[idx] {
                mid_patches.push(HtmlPatch::DeleteCssRule {
                    index: prefix + idx,
                });
            }
        }
        // Insert unmatched next rules in forward order (after deletions, surviving LCS items sit
        // in their exact relative order starting at `prefix`, so inserting each unmatched `j` at
        // `prefix + j` places everything in exact `next` order!)
        for (idx, rule) in next_mid.iter().enumerate() {
            if !matched_next[idx] {
                mid_patches.push(HtmlPatch::InsertCssRule {
                    index: prefix + idx,
                    css_text: rule.css_text.clone(),
                });
            }
        }
        // Coalesce adjacent `DeleteCssRule(i) + InsertCssRule(i, css)` into a single atomic
        // `ReplaceCssRule(i, css)` (avoids 2x patches and prevents 1-frame unstyled flashes).
        let mut coalesced: Vec<HtmlPatch> = Vec::with_capacity(mid_patches.len());
        for patch in mid_patches {
            if let (
                Some(HtmlPatch::DeleteCssRule { index: del_i }),
                HtmlPatch::InsertCssRule { index: ins_i, css_text },
            ) = (coalesced.last(), &patch)
            {
                if del_i == ins_i {
                    let idx = *ins_i;
                    let text = css_text.clone();
                    coalesced.pop();
                    coalesced.push(HtmlPatch::ReplaceCssRule {
                        index: idx,
                        css_text: text,
                    });
                    continue;
                }
            }
            coalesced.push(patch);
        }
        patches.extend(coalesced);
        // Replace any matched rule whose declarations changed
        for (pi, nj) in pairs {
            if prev_mid[pi].css_text != next_mid[nj].css_text {
                patches.push(HtmlPatch::ReplaceCssRule {
                    index: prefix + nj,
                    css_text: next_mid[nj].css_text.clone(),
                });
            }
        }
    } else {
        // Fallback for giant unrelated middle windows (>256x256): index replace + tail insert/delete
        let shared = prev_mid.len().min(next_mid.len());
        for offset in 0..shared {
            if prev_mid[offset].css_text != next_mid[offset].css_text {
                patches.push(HtmlPatch::ReplaceCssRule {
                    index: prefix + offset,
                    css_text: next_mid[offset].css_text.clone(),
                });
            }
        }
        if next_mid.len() > prev_mid.len() {
            for (offset, rule) in next_mid.iter().enumerate().skip(prev_mid.len()) {
                patches.push(HtmlPatch::InsertCssRule {
                    index: prefix + offset,
                    css_text: rule.css_text.clone(),
                });
            }
        } else if prev_mid.len() > next_mid.len() {
            for offset in (next_mid.len()..prev_mid.len()).rev() {
                patches.push(HtmlPatch::DeleteCssRule {
                    index: prefix + offset,
                });
            }
        }
    }

    // 3. Emit declaration-only replacements for suffix rules at their final `next` indices
    let prev_suffix_start = prev.len() - suffix;
    let next_suffix_start = next.len() - suffix;
    for k in 0..suffix {
        if prev[prev_suffix_start + k].css_text != next[next_suffix_start + k].css_text {
            patches.push(HtmlPatch::ReplaceCssRule {
                index: next_suffix_start + k,
                css_text: next[next_suffix_start + k].css_text.clone(),
            });
        }
    }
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

    // 2. Diff CSSOM rules using selector-keyed prefix/suffix + LCS diffing
    let prev_rules = collect_keyed_non_root_css_rules(prev);
    let next_rules = collect_keyed_non_root_css_rules(next);
    diff_css_rules(&prev_rules, &next_rules, &mut patches);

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
                source_id: psid,
                virt_id: pvid,
                source_file: pfile,
                instance_path: pinst,
                component_ref: pcref,
                tag: pt,
                name: pname,
                class_name: pc,
                attrs: pa,
                children: pch,
                ..
            },
            HtmlNode::Element {
                source_id: nsid,
                virt_id: nvid,
                source_file: nfile,
                instance_path: ninst,
                component_ref: ncref,
                tag: nt,
                name: nname,
                class_name: nc,
                attrs: na,
                children: nch,
                ..
            },
        ) if pt == nt
            && psid == nsid
            && pvid == nvid
            && pname == nname
            && pfile == nfile
            && pinst == ninst
            && pcref == ncref =>
        {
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
                source_id: psid,
                virt_id: pvid,
                source_file: pfile,
                instance_path: pinst,
                value: pv,
                class_name: pc,
                ..
            },
            HtmlNode::Text {
                source_id: nsid,
                virt_id: nvid,
                source_file: nfile,
                instance_path: ninst,
                value: nv,
                class_name: nc,
                ..
            },
        ) if psid == nsid
            && pvid == nvid
            && pc.as_deref().is_some_and(|s| !s.is_empty())
                == nc.as_deref().is_some_and(|s| !s.is_empty())
            && (!pc.as_deref().is_some_and(|s| !s.is_empty())
                || (pfile == nfile && pinst == ninst)) =>
        {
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
                virt_id: pvirt,
                target: pt,
                component_name: pcomp,
                source_file: pfile,
                class_name: pc,
                params: pp,
                bindings: pbind,
                pins: ppins,
                variants: pvars,
                children: pch,
                ..
            },
            HtmlNode::MountedTarget {
                virt_id: nvirt,
                target: nt,
                component_name: ncomp,
                source_file: nfile,
                class_name: nc,
                params: np,
                bindings: nbind,
                pins: npins,
                variants: nvars,
                children: nch,
                ..
            },
        ) if pvirt == nvirt
            && pt == nt
            && pcomp == ncomp
            && pfile == nfile
            && pch.is_empty() == nch.is_empty() =>
        {
            if pc != nc {
                patches.push(HtmlPatch::SetClass {
                    frame,
                    path: path.clone(),
                    class_name: nc.clone(),
                });
            }
            if pp != np || pbind != nbind || ppins != npins || pvars != nvars {
                patches.push(HtmlPatch::UpdateMount {
                    virt_id: nvirt.clone(),
                    frame,
                    path: path.clone(),
                    params: np.clone(),
                    bindings: nbind.clone(),
                    pins: npins.clone(),
                    variants: nvars.clone(),
                });
            }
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
            HtmlNode::SlotStart {
                virt_id: pv,
                source_id: ps,
                name: pn,
                owner_virt_id: po,
                state: pst,
            },
            HtmlNode::SlotStart {
                virt_id: nv,
                source_id: ns,
                name: nn,
                owner_virt_id: no,
                state: nst,
            },
        ) if pv == nv && ps == ns && pn == nn && po == no && pst == nst => {}
        (
            HtmlNode::SlotEnd {
                virt_id: pv,
                name: pn,
            },
            HtmlNode::SlotEnd {
                virt_id: nv,
                name: nn,
            },
        ) if pv == nv && pn == nn => {}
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
            virt_id,
            instance_path,
            component_ref,
            tag,
            name,
            children,
            ..
        } => {
            let label = match (component_ref, name) {
                (Some(cref), Some(n)) => format!("{} {n}", cref.name),
                (Some(cref), None) => cref.name.clone(),
                (None, Some(n)) => format!("{tag} {n}"),
                (None, None) => tag.clone(),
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
                instance_id: (!virt_id.is_empty() && (!instance_path.is_empty() || component_ref.is_some()))
                    .then(|| virt_id.clone()),
                label,
                kind: if component_ref.is_some() {
                    "html:instance".to_string()
                } else {
                    format!("html:{tag}")
                },
                mount_target: None,
                children: child_nodes,
            }
        }
        HtmlNode::Text {
            source_id,
            virt_id,
            instance_path,
            value,
            ..
        } => {
            let preview: String = value.chars().take(28).collect();
            RenderedNode {
                id,
                source_id: source_id.clone(),
                instance_id: (!virt_id.is_empty() && !instance_path.is_empty())
                    .then(|| virt_id.clone()),
                label: format!("\"{preview}\""),
                kind: "html:text".to_string(),
                mount_target: None,
                children: Vec::new(),
            }
        }
        HtmlNode::SlotStart {
            virt_id,
            source_id,
            name,
            ..
        } => RenderedNode {
            id,
            source_id: source_id.clone().unwrap_or_else(|| format!("slot:{name}")),
            instance_id: Some(virt_id.clone()),
            label: format!("slot {name}"),
            kind: "html:slot-start".to_string(),
            mount_target: None,
            children: Vec::new(),
        },
        HtmlNode::SlotEnd { virt_id, name } => RenderedNode {
            id,
            source_id: format!("slot-end:{name}"),
            instance_id: Some(virt_id.clone()),
            label: format!("/slot {name}"),
            kind: "html:slot-end".to_string(),
            mount_target: None,
            children: Vec::new(),
        },
        HtmlNode::MountedTarget {
            virt_id,
            source_id,
            target,
            component_name,
            children,
            ..
        } => {
            let instance_key = if virt_id.is_empty() {
                id.clone()
            } else {
                virt_id.clone()
            };
            RenderedNode {
                id: instance_key.clone(),
                source_id: source_id.clone(),
                instance_id: Some(instance_key),
                label: format!("{component_name} ({target})"),
                kind: "mount".to_string(),
                mount_target: Some(target.clone()),
                children: children
                    .iter()
                    .enumerate()
                    .map(|(idx, ch)| {
                        let mut p = path.to_vec();
                        p.push(idx);
                        build_node(frame, &p, ch)
                    })
                    .collect(),
            }
        }
    }
}

/// Canonical DOM/CSSOM-visible projection of an [`HtmlNode`] used to prove
/// `apply_patches(from_output(prev), diff_html(prev, next)) == from_output(next)`.
#[derive(Debug, Clone, PartialEq)]
pub enum DomParityNode {
    Element {
        source_id: String,
        virt_id: String,
        component_ref: Option<ComponentRefMeta>,
        tag: String,
        class_name: String,
        attrs: BTreeMap<String, String>,
        children: Vec<DomParityNode>,
    },
    Text {
        source_id: String,
        virt_id: String,
        value: String,
        class_name: Option<String>,
    },
    MountedTarget {
        virt_id: String,
        target: String,
        component_name: String,
        source_file: String,
        class_name: String,
        params: Map<String, Value>,
        bindings: BTreeMap<String, BindingSource>,
        pins: BTreeMap<String, VariantPin>,
        variants: BTreeMap<String, bool>,
        children: Vec<DomParityNode>,
    },
    SlotStart {
        virt_id: String,
        source_id: Option<String>,
        name: String,
        owner_virt_id: Option<String>,
        state: paperclip::expand::SlotState,
    },
    SlotEnd {
        virt_id: String,
        name: String,
    },
}

impl DomParityNode {
    pub fn from_html_node(node: &HtmlNode) -> Self {
        match node {
            HtmlNode::Element {
                source_id,
                virt_id,
                component_ref,
                tag,
                class_name,
                attrs,
                children,
                ..
            } => Self::Element {
                source_id: source_id.clone(),
                virt_id: virt_id.clone(),
                component_ref: component_ref.clone(),
                tag: tag.clone(),
                class_name: class_name.clone(),
                attrs: attrs.clone(),
                children: children.iter().map(Self::from_html_node).collect(),
            },
            HtmlNode::Text {
                source_id,
                virt_id,
                value,
                class_name,
                ..
            } => Self::Text {
                source_id: source_id.clone(),
                virt_id: virt_id.clone(),
                value: value.clone(),
                class_name: class_name.clone(),
            },
            HtmlNode::MountedTarget {
                virt_id,
                target,
                component_name,
                source_file,
                class_name,
                params,
                bindings,
                pins,
                variants,
                children,
                ..
            } => Self::MountedTarget {
                virt_id: virt_id.clone(),
                target: target.clone(),
                component_name: component_name.clone(),
                source_file: source_file.clone(),
                class_name: class_name.clone(),
                params: params.clone(),
                bindings: bindings.clone(),
                pins: pins.clone(),
                variants: variants.clone(),
                children: children.iter().map(Self::from_html_node).collect(),
            },
            HtmlNode::SlotStart {
                virt_id,
                source_id,
                name,
                owner_virt_id,
                state,
            } => Self::SlotStart {
                virt_id: virt_id.clone(),
                source_id: source_id.clone(),
                name: name.clone(),
                owner_virt_id: owner_virt_id.clone(),
                state: *state,
            },
            HtmlNode::SlotEnd { virt_id, name } => Self::SlotEnd {
                virt_id: virt_id.clone(),
                name: name.clone(),
            },
        }
    }
}

/// Pure in-Rust mirror of `HtmlStageHost`'s live patched VDOM + CSSOM state.
///
/// Applying [`HtmlPatch`] slices generated by [`diff_html`] mutates this state identically
/// to the browser patcher, enabling deterministic bidirectional patch-tape verification
/// across arbitrary histories and fuzz seeds.
#[derive(Debug, Clone, PartialEq)]
pub struct PatchedHtmlState {
    pub root_tokens: BTreeMap<String, String>,
    pub css_rules: Vec<String>,
    pub frames: Vec<(Option<FrameBounds>, DomParityNode)>,
}

impl PatchedHtmlState {
    pub fn from_output(output: &HtmlCssOutput) -> Self {
        Self {
            root_tokens: extract_root_tokens(&output.rules),
            css_rules: collect_non_root_css_rules(output),
            frames: effective_frames(output)
                .into_iter()
                .map(|(bounds, node)| (bounds, DomParityNode::from_html_node(&node)))
                .collect(),
        }
    }

    pub fn apply_patches(&mut self, patches: &[HtmlPatch]) -> Result<(), String> {
        for (idx, patch) in patches.iter().enumerate() {
            self.apply_patch(patch)
                .map_err(|e| format!("patch[{idx}] ({patch:?}) failed: {e}"))?;
        }
        Ok(())
    }

    pub fn apply_patch(&mut self, patch: &HtmlPatch) -> Result<(), String> {
        match patch {
            HtmlPatch::SetRootTokens { tokens } => {
                self.root_tokens = tokens.clone();
            }
            HtmlPatch::InsertCssRule { index, css_text } => {
                if *index > self.css_rules.len() {
                    return Err(format!(
                        "InsertCssRule index {} out of bounds (len {})",
                        index,
                        self.css_rules.len()
                    ));
                }
                self.css_rules.insert(*index, css_text.clone());
            }
            HtmlPatch::DeleteCssRule { index } => {
                if *index >= self.css_rules.len() {
                    return Err(format!(
                        "DeleteCssRule index {} out of bounds (len {})",
                        index,
                        self.css_rules.len()
                    ));
                }
                self.css_rules.remove(*index);
            }
            HtmlPatch::ReplaceCssRule { index, css_text } => {
                let len = self.css_rules.len();
                let slot = self.css_rules.get_mut(*index).ok_or_else(|| {
                    format!("ReplaceCssRule index {index} out of bounds (len {len})")
                })?;
                *slot = css_text.clone();
            }
            HtmlPatch::AddFrame {
                index,
                bounds,
                node,
            } => {
                if *index > self.frames.len() {
                    return Err(format!(
                        "AddFrame index {} out of bounds (len {})",
                        index,
                        self.frames.len()
                    ));
                }
                self.frames
                    .insert(*index, (bounds.clone(), DomParityNode::from_html_node(node)));
            }
            HtmlPatch::RemoveFrame { index } => {
                if *index >= self.frames.len() {
                    return Err(format!(
                        "RemoveFrame index {} out of bounds (len {})",
                        index,
                        self.frames.len()
                    ));
                }
                self.frames.remove(*index);
            }
            HtmlPatch::UpdateFrameBounds { index, bounds } => {
                let len = self.frames.len();
                let frame = self.frames.get_mut(*index).ok_or_else(|| {
                    format!("UpdateFrameBounds index {index} out of bounds (len {len})")
                })?;
                frame.0 = bounds.clone();
            }
            HtmlPatch::SetAttr {
                frame,
                path,
                name,
                value,
            } => {
                let target = self.node_mut(*frame, path)?;
                let DomParityNode::Element { attrs, .. } = target else {
                    return Err("SetAttr target is not an Element".to_string());
                };
                match value {
                    Some(v) => {
                        attrs.insert(name.clone(), v.clone());
                    }
                    None => {
                        attrs.remove(name);
                    }
                }
            }
            HtmlPatch::SetClass {
                frame,
                path,
                class_name,
            } => {
                let target = self.node_mut(*frame, path)?;
                match target {
                    DomParityNode::Element { class_name: c, .. }
                    | DomParityNode::MountedTarget { class_name: c, .. } => {
                        *c = class_name.clone();
                    }
                    DomParityNode::Text { class_name: c, .. } => {
                        *c = Some(class_name.clone());
                    }
                    _ => {
                        return Err("SetClass target does not carry a class_name".to_string());
                    }
                }
            }
            HtmlPatch::SetText { frame, path, value } => {
                let target = self.node_mut(*frame, path)?;
                let DomParityNode::Text { value: v, .. } = target else {
                    return Err("SetText target is not a Text node".to_string());
                };
                *v = value.clone();
            }
            HtmlPatch::InsertChild {
                frame,
                parent_path,
                index,
                node,
            } => {
                let parent = self.node_mut(*frame, parent_path)?;
                let children = match parent {
                    DomParityNode::Element { children, .. }
                    | DomParityNode::MountedTarget { children, .. } => children,
                    _ => return Err("InsertChild parent cannot hold children".to_string()),
                };
                if *index > children.len() {
                    return Err(format!(
                        "InsertChild index {} out of bounds (len {})",
                        index,
                        children.len()
                    ));
                }
                children.insert(*index, DomParityNode::from_html_node(node));
            }
            HtmlPatch::RemoveChild {
                frame,
                parent_path,
                index,
            } => {
                let parent = self.node_mut(*frame, parent_path)?;
                let children = match parent {
                    DomParityNode::Element { children, .. }
                    | DomParityNode::MountedTarget { children, .. } => children,
                    _ => return Err("RemoveChild parent cannot hold children".to_string()),
                };
                if *index >= children.len() {
                    return Err(format!(
                        "RemoveChild index {} out of bounds (len {})",
                        index,
                        children.len()
                    ));
                }
                children.remove(*index);
            }
            HtmlPatch::ReplaceNode { frame, path, node } => {
                let target = self.node_mut(*frame, path)?;
                *target = DomParityNode::from_html_node(node);
            }
            HtmlPatch::UpdateMount {
                frame,
                path,
                params,
                bindings,
                pins,
                variants,
                ..
            } => {
                let target = self.node_mut(*frame, path)?;
                let DomParityNode::MountedTarget {
                    params: p,
                    bindings: b,
                    pins: pi,
                    variants: v,
                    ..
                } = target
                else {
                    return Err("UpdateMount target is not a MountedTarget".to_string());
                };
                *p = params.clone();
                *b = bindings.clone();
                *pi = pins.clone();
                *v = variants.clone();
            }
        }
        Ok(())
    }

    fn node_mut(&mut self, frame: usize, path: &[usize]) -> Result<&mut DomParityNode, String> {
        let frames_len = self.frames.len();
        let mut cur = &mut self
            .frames
            .get_mut(frame)
            .ok_or_else(|| format!("frame {frame} out of bounds (len {frames_len})"))?
            .1;
        for &child_idx in path {
            let children = match cur {
                DomParityNode::Element { children, .. }
                | DomParityNode::MountedTarget { children, .. } => children,
                _ => {
                    return Err(format!(
                        "path step {child_idx} attempted to descend into leaf node"
                    ));
                }
            };
            let len = children.len();
            cur = children
                .get_mut(child_idx)
                .ok_or_else(|| format!("child index {child_idx} out of bounds (len {len})"))?;
        }
        Ok(cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(sel: &str, decl: &str) -> KeyedCssRule {
        KeyedCssRule {
            key: format!("|||{sel}"),
            css_text: format!("{sel} {{ {decl}; }}"),
        }
    }

    fn apply_css_patches(mut rules: Vec<String>, patches: &[HtmlPatch]) -> Vec<String> {
        for p in patches {
            match p {
                HtmlPatch::InsertCssRule { index, css_text } => {
                    rules.insert(*index, css_text.clone());
                }
                HtmlPatch::DeleteCssRule { index } => {
                    rules.remove(*index);
                }
                HtmlPatch::ReplaceCssRule { index, css_text } => {
                    rules[*index] = css_text.clone();
                }
                _ => {}
            }
        }
        rules
    }

    #[test]
    fn inserting_rule_at_top_of_200_rules_emits_single_insert_patch() {
        let prev: Vec<KeyedCssRule> = (0..200)
            .map(|i| rule(&format!(".c{i}"), "color: white"))
            .collect();
        let mut next = vec![rule(".inserted", "padding: 8px")];
        next.extend(prev.clone());

        let mut patches = Vec::new();
        diff_css_rules(&prev, &next, &mut patches);
        assert_eq!(patches.len(), 1, "expected 1 InsertCssRule, got {patches:?}");
        assert!(matches!(
            &patches[0],
            HtmlPatch::InsertCssRule { index: 0, .. }
        ));
        let applied = apply_css_patches(
            prev.iter().map(|r| r.css_text.clone()).collect(),
            &patches,
        );
        let expected: Vec<String> = next.iter().map(|r| r.css_text.clone()).collect();
        assert_eq!(applied, expected);
    }

    #[test]
    fn deleting_editing_and_reordering_css_rules_produces_exact_target_sheet() {
        let prev = vec![
            rule(".a", "color: red"),
            rule(".b", "color: blue"),
            rule(".c", "color: green"),
            rule(".d", "color: gold"),
            rule(".e", "color: pink"),
        ];
        let next = vec![
            rule(".new0", "gap: 4px"),
            rule(".a", "color: red"),
            rule(".c", "color: emerald"),
            rule(".new1", "gap: 8px"),
            rule(".d", "color: gold"),
            rule(".e", "color: coral"),
        ];

        let mut patches = Vec::new();
        diff_css_rules(&prev, &next, &mut patches);
        // Expected: delete .b, insert .new0 + .new1, replace .c + .e = 5 minimal patches
        assert!(patches.len() <= 5, "patches should be minimal: {patches:?}");
        let applied = apply_css_patches(
            prev.iter().map(|r| r.css_text.clone()).collect(),
            &patches,
        );
        let expected: Vec<String> = next.iter().map(|r| r.css_text.clone()).collect();
        assert_eq!(applied, expected);
    }
}
