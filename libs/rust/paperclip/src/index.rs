//! Target-agnostic, zero-I/O Semantic Component Index, L0 Skeleton Compression,
//! Multi-Signal Hybrid Search (`pc_find`), and Surgical L2 Component Slicer (`paperclip::index`).
//!
//! Bridges the gap between **human visual phrasing** ("the little chat bubble tool at the bottom",
//! "top-right green status pill", "floating comment popup") and **Paperclip AST symbols**
//! (`stage-chrome.pc:StageToolBtn`, `chat-room.pc:CanvasPinComposer`) in a single sub-millisecond
//! hop — without grepping or reading multi-hundred-line `.pc` / `.tsx` files.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::ast::*;
use crate::semantic::normalize_path;

/// One live, visible UI element captured from any running host (Web DOM ARIA + `data-pc-source`,
/// Tauri Desktop, SwiftUI Accessibility, Jetpack Compose Semantics).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveUiNode {
    /// Coarse spatial screen quadrant (`top-bar`, `bottom-toolbar`, `left-panel`, `right-panel`,
    /// `center-stage`, `top-right`, `top-left`, `bottom-left`, `bottom-right`, `overlay`).
    pub region: String,
    /// Accessible role (`button`, `tab`, `toolbar`, `textbox`, `dialog`, `badge`, `menu`, `link`, ...).
    pub role: String,
    /// Accessible name (`aria-label`, `title`, visible text, or placeholder).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Optional visual icon / glyph / testid hint (e.g. `"comment-bubble"`, `"pencil"`, `"play"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_hint: Option<String>,
    /// Optional interactive state summary (e.g. `"active"`, `"pressed"`, `"selected"`, `"disabled"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Paperclip file name from `data-pc-source` (e.g. `"stage-chrome.pc"`).
    pub pc_file: String,
    /// Paperclip component name from `data-pc-source` (e.g. `"StageToolBtn"`).
    pub pc_component: String,
    /// Paperclip element `source_id` from `data-pc-source` (e.g. `"el:button#root"`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pc_source_id: String,
    /// Optional normalized screen bounding box `[x, y, w, h]` in `0.0..=1.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[f64; 4]>,
}

/// Where a component is showcased / instantiated on a canvas artboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowcaseUsage {
    pub frame_id: String,
    pub artboard: String,
    pub file: String,
    pub source_id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub call_site_texts: Vec<String>,
}

/// Compressed semantic record for one Paperclip component across the workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedComponent {
    pub file: String,
    pub name: String,
    pub is_public: bool,
    pub is_artboard: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    pub root_tag: String,
    pub root_source_id: String,
    pub line_start: usize,
    pub line_end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inferred_traits: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens_used: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_literals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attr_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_nodes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showcased_on: Vec<ShowcaseUsage>,
    pub unshowcased: bool,
}

/// Compressed semantic record for one Paperclip design token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedToken {
    pub file: String,
    pub name: String,
    pub category: String,
    pub value_summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variant_overrides: Vec<String>,
    pub used_by_count: usize,
}

/// Complete multi-file semantic index of a Paperclip workspace.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcSemanticIndex {
    pub entry_file: String,
    pub file_count: usize,
    pub components: Vec<IndexedComponent>,
    pub tokens: Vec<IndexedToken>,
}

/// Query parameters for [`PcSemanticIndex::search`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub query: String,
    #[serde(default = "default_search_limit")]
    pub limit: usize,
    #[serde(default)]
    pub include_tokens: bool,
    /// Optional live visible UI nodes from the running host app.
    #[serde(default)]
    pub live_ui: Vec<LiveUiNode>,
    /// Recently selected / focused / edited component names or frame IDs for working-set boost.
    #[serde(default)]
    pub recent_targets: Vec<String>,
}

fn default_search_limit() -> usize {
    6
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchConfidence {
    /// One clear winning candidate (safe to focus immediately).
    Exact,
    /// Two or more strong candidates compete (present crisp disambiguation choices).
    Ambiguous,
    /// No meaningful match found.
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// `"component"` or `"token"`.
    pub kind: String,
    pub file: String,
    pub name: String,
    pub score: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub match_reasons: Vec<String>,
    pub line_start: usize,
    pub line_end: usize,
    /// Ready-to-pass ID for `session_select(..., focusUser: true)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_target_id: Option<String>,
    pub unshowcased: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showcased_on: Vec<ShowcaseUsage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live_ui_matches: Vec<LiveUiNode>,
    /// Ultra-compact 1-line summary of this hit.
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub query: String,
    pub confidence: SearchConfidence,
    pub query_terms: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expanded_terms: Vec<String>,
    pub hits: Vec<SearchHit>,
}

/// Surgical L2 component slice returned by [`extract_component_slice`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentSlice {
    pub file: String,
    pub component: String,
    pub line_start: usize,
    pub line_end: usize,
    pub total_file_lines: usize,
    pub compression_ratio: f64,
    pub source: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub referenced_tokens: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showcased_on: Vec<ShowcaseUsage>,
}

impl PcSemanticIndex {
    /// Build a complete workspace semantic index across all parsed `(Document, optional raw source)` pairs.
    pub fn build(
        entry_file: &str,
        docs: &BTreeMap<String, (Document, Option<String>)>,
    ) -> Self {
        let norm_entry = normalize_path(entry_file);
        let mut components = Vec::new();
        let mut token_use_counts: BTreeMap<String, usize> = BTreeMap::new();

        // Map `(norm_file, component_name) -> Vec<ShowcaseUsage>` from artboards in entry_file.
        let mut showcase_map: BTreeMap<(String, String), Vec<ShowcaseUsage>> = BTreeMap::new();
        let mut artboard_frame_ids: BTreeMap<(String, String), String> = BTreeMap::new();

        // Pass 1: Identify artboards in entry_file and collect their component usages.
        if let Some((entry_doc, _)) = docs.get(&norm_entry).or_else(|| docs.get(entry_file)) {
            let import_targets: BTreeMap<String, String> = entry_doc
                .imports
                .iter()
                .map(|imp| (imp.namespace.clone(), resolve_relative(&norm_entry, &imp.path)))
                .collect();

            let mut frame_idx = 0usize;
            for comp in &entry_doc.components {
                let is_artboard = comp.is_public
                    && (comp
                        .doc
                        .as_ref()
                        .and_then(|d| d.annotation("frame"))
                        .is_some()
                        || entry_doc.frames.is_empty());
                if !is_artboard {
                    continue;
                }
                let frame_id = format!("frame:{frame_idx}");
                frame_idx += 1;
                artboard_frame_ids.insert((norm_entry.clone(), comp.name.clone()), frame_id.clone());

                if let Some(ref render) = comp.render {
                    collect_usages(
                        render,
                        &norm_entry,
                        &comp.name,
                        &frame_id,
                        &import_targets,
                        &mut showcase_map,
                    );
                }
            }
        }

        // Pass 2: Index every component across EVERY `.pc` file in the workspace.
        for (raw_file, (doc, source_opt)) in docs {
            let norm_file = normalize_path(raw_file);
            for comp in &doc.components {
                let (line_start, line_end) =
                    span_line_range(source_opt.as_deref(), comp.span, comp.doc.as_ref());
                let doc_summary = comp
                    .doc
                    .as_ref()
                    .and_then(|d| first_prose_sentence(&d.text));
                let aliases = comp
                    .doc
                    .as_ref()
                    .map(|d| extract_list_annotation(d, "aka"))
                    .unwrap_or_default();
                let role_hint = comp
                    .doc
                    .as_ref()
                    .and_then(|d| d.string_annotation("role"));
                let region_hint = comp
                    .doc
                    .as_ref()
                    .and_then(|d| d.string_annotation("region"));

                let variants: Vec<String> = comp
                    .variants
                    .iter()
                    .map(|v| match &v.kind {
                        VariantKind::Boolean { name, .. } => name.clone(),
                        VariantKind::Exclusive { group, states, .. } => {
                            format!("{group}={}", states.join("|"))
                        }
                    })
                    .collect();

                let props: Vec<String> = comp
                    .all_props()
                    .into_iter()
                    .map(|(ns, p)| match ns {
                        Some(n) => format!("{n}.{}", p.name),
                        None => p.name.clone(),
                    })
                    .collect();

                let mut slots = BTreeSet::new();
                let mut tokens_used = BTreeSet::new();
                let mut text_literals = BTreeSet::new();
                let mut attr_labels = BTreeSet::new();
                let mut named_nodes = Vec::new();
                let mut traits = BTreeSet::new();

                let root_tag = comp
                    .render
                    .as_ref()
                    .map(|r| r.tag.clone())
                    .unwrap_or_default();
                let root_source_id = comp
                    .render
                    .as_ref()
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| comp.id.clone());

                if let Some(ref render) = comp.render {
                    walk_component_ast(
                        render,
                        &mut slots,
                        &mut tokens_used,
                        &mut text_literals,
                        &mut attr_labels,
                        &mut named_nodes,
                        &mut traits,
                    );
                }

                // Also infer traits from component name itself (e.g., `ModalCard`, `StageToolbarPill`)
                infer_traits_from_name(&comp.name, &mut traits);

                for tok in &tokens_used {
                    let leaf = tok.rsplit('.').next().unwrap_or(tok).to_string();
                    *token_use_counts.entry(leaf).or_insert(0) += 1;
                }

                let frame_id = artboard_frame_ids
                    .get(&(norm_file.clone(), comp.name.clone()))
                    .cloned();
                let is_artboard = frame_id.is_some();
                let showcased_on = showcase_map
                    .get(&(norm_file.clone(), comp.name.clone()))
                    .cloned()
                    .unwrap_or_default();
                let unshowcased = !is_artboard && showcased_on.is_empty();

                components.push(IndexedComponent {
                    file: norm_file.clone(),
                    name: comp.name.clone(),
                    is_public: comp.is_public,
                    is_artboard,
                    frame_id,
                    root_tag,
                    root_source_id,
                    line_start,
                    line_end,
                    doc_summary,
                    aliases,
                    role_hint,
                    region_hint,
                    inferred_traits: traits.into_iter().collect(),
                    variants,
                    slots: slots.into_iter().collect(),
                    props,
                    tokens_used: tokens_used.into_iter().collect(),
                    text_literals: text_literals.into_iter().take(16).collect(),
                    attr_labels: attr_labels.into_iter().take(12).collect(),
                    named_nodes: named_nodes.into_iter().take(12).collect(),
                    showcased_on,
                    unshowcased,
                });
            }
        }

        // Pass 3: Index all tokens (and which token variants override them).
        let mut tokens = Vec::new();
        for (raw_file, (doc, _)) in docs {
            let norm_file = normalize_path(raw_file);
            let mut variant_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for tv in &doc.token_variants {
                let label = tv
                    .variant_combos
                    .iter()
                    .map(|c| {
                        c.iter()
                            .map(RefPath::display)
                            .collect::<Vec<_>>()
                            .join("+")
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                for ov in &tv.overrides {
                    variant_map
                        .entry(ov.target.display())
                        .or_default()
                        .insert(label.clone());
                }
            }
            for tok in &doc.tokens {
                let doc_summary = tok
                    .doc
                    .as_ref()
                    .and_then(|d| first_prose_sentence(&d.text));
                let aliases = tok
                    .doc
                    .as_ref()
                    .map(|d| extract_list_annotation(d, "aka"))
                    .unwrap_or_default();
                let category = classify_token_category(&tok.name).to_string();
                let value_summary = compact_expr(&tok.value);
                let variant_overrides = variant_map
                    .get(&tok.name)
                    .map(|s| s.iter().cloned().collect())
                    .unwrap_or_default();
                let used_by_count = token_use_counts.get(&tok.name).copied().unwrap_or(0);
                tokens.push(IndexedToken {
                    file: norm_file.clone(),
                    name: tok.name.clone(),
                    category,
                    value_summary,
                    doc_summary,
                    aliases,
                    variant_overrides,
                    used_by_count,
                });
            }
        }

        Self {
            entry_file: norm_entry,
            file_count: docs.len(),
            components,
            tokens,
        }
    }

    /// Ultra-dense L0 1-line-per-component skeleton (~15 tokens/component) across the ENTIRE workspace.
    pub fn component_map_text(&self, max_chars: Option<usize>) -> String {
        let mut out = String::new();
        let artboards: Vec<&IndexedComponent> =
            self.components.iter().filter(|c| c.is_artboard).collect();
        if !artboards.is_empty() {
            let _ = writeln!(out, "[Artboards ({})]", artboards.len());
            for ab in &artboards {
                let fid = ab.frame_id.as_deref().unwrap_or("frame:?");
                let summary = ab
                    .doc_summary
                    .as_deref()
                    .map(|d| format!(" — {d}"))
                    .unwrap_or_default();
                let _ = writeln!(out, "  {fid} {} ({}){summary}", ab.name, ab.file);
            }
        }

        let mut by_file: BTreeMap<&str, Vec<&IndexedComponent>> = BTreeMap::new();
        for c in &self.components {
            if !c.is_artboard {
                by_file.entry(c.file.as_str()).or_default().push(c);
            }
        }
        if !by_file.is_empty() {
            let _ = writeln!(out, "[Components ({})]", self.components.len() - artboards.len());
            for (file, comps) in by_file {
                let _ = writeln!(out, "  {file}:");
                for c in comps {
                    let _ = writeln!(out, "    {}", format_component_card(c));
                }
            }
        }

        if let Some(cap) = max_chars {
            let count = out.chars().count();
            if count > cap {
                let mut trimmed: String = out.chars().take(cap).collect();
                let _ = write!(trimmed, "\n…[truncated: use pc_find(query) to search]");
                return trimmed;
            }
        }
        out
    }

    /// Sub-millisecond multi-signal hybrid search over components, tokens, and live host UI.
    pub fn search(&self, req: &SearchRequest) -> SearchResponse {
        let raw_terms = tokenize_query(&req.query);
        let query_terms: Vec<String> = raw_terms
            .into_iter()
            .filter(|t| !is_stop_word(t))
            .collect();
        let expanded_set = expand_synonyms(&query_terms);
        let expanded_terms: Vec<String> = expanded_set
            .iter()
            .filter(|t| !query_terms.contains(*t))
            .cloned()
            .collect();

        let q_lower = req.query.trim().to_ascii_lowercase();
        let recent_lower: Vec<String> = req
            .recent_targets
            .iter()
            .map(|r| r.to_ascii_lowercase())
            .collect();

        // Group live UI nodes by component name (lowercase) and file suffix for instant lookup.
        let mut live_by_comp: BTreeMap<String, Vec<&LiveUiNode>> = BTreeMap::new();
        for node in &req.live_ui {
            live_by_comp
                .entry(node.pc_component.to_ascii_lowercase())
                .or_default()
                .push(node);
        }

        let mut hits: Vec<SearchHit> = Vec::new();

        for comp in &self.components {
            let mut score = 0.0f64;
            let mut reasons: Vec<String> = Vec::new();
            let comp_lower = comp.name.to_ascii_lowercase();
            let name_tokens = split_identifier(&comp.name);
            let file_tokens = split_identifier(&comp.file);

            // 1. Direct / exact identifier match
            if !q_lower.is_empty() && comp_lower == q_lower {
                score += 60.0;
                reasons.push("exact name".into());
            } else if !q_lower.is_empty() && comp_lower.contains(&q_lower) && q_lower.len() >= 3 {
                score += 24.0;
                reasons.push("name substring".into());
            }

            // 2. Per-term scoring across component metadata
            let doc_tokens: BTreeSet<String> = comp
                .doc_summary
                .as_deref()
                .map(tokenize_to_set)
                .unwrap_or_default();
            let alias_tokens: BTreeSet<String> = comp
                .aliases
                .iter()
                .flat_map(|a| tokenize_to_set(a))
                .collect();
            let trait_tokens: BTreeSet<String> = comp
                .inferred_traits
                .iter()
                .flat_map(|t| tokenize_to_set(t))
                .collect();
            let text_tokens: BTreeSet<String> = comp
                .text_literals
                .iter()
                .chain(comp.attr_labels.iter())
                .chain(
                    comp.showcased_on
                        .iter()
                        .flat_map(|u| u.call_site_texts.iter()),
                )
                .flat_map(|s| tokenize_to_set(s))
                .collect();
            let region_tokens: BTreeSet<String> = comp
                .region_hint
                .as_deref()
                .map(tokenize_to_set)
                .unwrap_or_default();
            let role_tokens: BTreeSet<String> = comp
                .role_hint
                .as_deref()
                .map(tokenize_to_set)
                .unwrap_or_default();

            let mut matched_primary_terms = 0usize;

            for term in &query_terms {
                let mut term_hit = false;
                if name_tokens.iter().any(|nt| nt == term) {
                    score += 18.0;
                    reasons.push(format!("name:{term}"));
                    term_hit = true;
                } else if name_tokens.iter().any(|nt| nt.starts_with(term) || term.starts_with(nt)) && term.len() >= 3 {
                    score += 10.0;
                    reasons.push(format!("name~{term}"));
                    term_hit = true;
                }

                if alias_tokens.contains(term) {
                    score += 16.0;
                    reasons.push(format!("aka:{term}"));
                    term_hit = true;
                }
                if doc_tokens.contains(term) {
                    score += 10.0;
                    reasons.push(format!("doc:{term}"));
                    term_hit = true;
                }
                if text_tokens.contains(term) {
                    score += 11.0;
                    reasons.push(format!("text:{term}"));
                    term_hit = true;
                }
                if trait_tokens.contains(term) || role_tokens.contains(term) {
                    score += 7.0;
                    reasons.push(format!("trait:{term}"));
                    term_hit = true;
                }
                if region_tokens.contains(term) {
                    score += 9.0;
                    reasons.push(format!("region:{term}"));
                    term_hit = true;
                }
                if file_tokens.iter().any(|ft| ft == term) {
                    score += 5.0;
                    term_hit = true;
                }
                if term_hit {
                    matched_primary_terms += 1;
                }
            }

            // Expanded UI synonym matches (smaller weight than exact query terms)
            for syn in &expanded_terms {
                if name_tokens.iter().any(|nt| nt == syn) {
                    score += 8.0;
                    reasons.push(format!("syn-name:{syn}"));
                } else if alias_tokens.contains(syn) {
                    score += 7.5;
                    reasons.push(format!("syn-aka:{syn}"));
                } else if doc_tokens.contains(syn) {
                    score += 4.5;
                    reasons.push(format!("syn-doc:{syn}"));
                } else if text_tokens.contains(syn) {
                    score += 5.0;
                    reasons.push(format!("syn-text:{syn}"));
                } else if trait_tokens.contains(syn) {
                    score += 3.0;
                }
            }

            // 3. Live DOM / Host Spatial ARIA match!
            let mut matched_live_nodes: Vec<LiveUiNode> = Vec::new();
            if let Some(nodes) = live_by_comp.get(&comp_lower) {
                for node in nodes {
                    let mut node_score = 0.0f64;
                    let node_region_toks = tokenize_to_set(&node.region);
                    let node_role_toks = tokenize_to_set(&node.role);
                    let node_label_toks = tokenize_to_set(&node.label);
                    let node_icon_toks = node
                        .icon_hint
                        .as_deref()
                        .map(tokenize_to_set)
                        .unwrap_or_default();

                    for term in &query_terms {
                        if node_label_toks.contains(term) {
                            node_score += 14.0;
                        }
                        if node_icon_toks.contains(term) {
                            node_score += 15.0;
                        }
                        if node_region_toks.contains(term) {
                            node_score += 10.0;
                        }
                        if node_role_toks.contains(term) {
                            node_score += 6.0;
                        }
                    }
                    for syn in &expanded_terms {
                        if node_label_toks.contains(syn) {
                            node_score += 8.0;
                        }
                        if node_icon_toks.contains(syn) {
                            node_score += 9.0;
                        }
                        if node_region_toks.contains(syn) {
                            node_score += 4.0;
                        }
                    }

                    if node_score > 0.0 {
                        score += node_score.min(34.0);
                        reasons.push(format!(
                            "live:[{}] {} \"{}\"",
                            node.region, node.role, node.label
                        ));
                        matched_live_nodes.push((*node).clone());
                    }
                }
            }

            // Multi-term coverage bonus: reward components matching multiple distinct user terms!
            if query_terms.len() >= 2 && matched_primary_terms >= 2 {
                score += (matched_primary_terms as f64) * 4.5;
            }

            // Slight preference for concrete primitives over showcase container artboards unless user asked for "canvas"/"artboard"
            let asked_for_artboard = query_terms
                .iter()
                .any(|t| t == "artboard" || t == "canvas" || t == "showcase");
            if comp.is_artboard && !asked_for_artboard && score > 0.0 {
                score *= 0.82;
            }

            // Working-set recency / current selection boost (helps follow-ups like "that bubble")
            if score > 0.0
                && recent_lower.iter().any(|r| {
                    r == &comp_lower
                        || comp.frame_id.as_deref().map(|f| f.eq_ignore_ascii_case(r)).unwrap_or(false)
                })
            {
                score += 4.0;
                reasons.push("recent-focus".into());
            }

            if score >= 5.0 {
                let focus_target_id = comp
                    .frame_id
                    .clone()
                    .or_else(|| comp.showcased_on.first().map(|u| u.frame_id.clone()))
                    .or_else(|| Some(comp.name.clone()));

                reasons.dedup();
                reasons.truncate(6);
                matched_live_nodes.truncate(3);

                hits.push(SearchHit {
                    kind: "component".to_string(),
                    file: comp.file.clone(),
                    name: comp.name.clone(),
                    score: (score * 10.0).round() / 10.0,
                    match_reasons: reasons,
                    line_start: comp.line_start,
                    line_end: comp.line_end,
                    focus_target_id,
                    unshowcased: comp.unshowcased,
                    showcased_on: comp.showcased_on.clone(),
                    live_ui_matches: matched_live_nodes,
                    summary: format_component_card(comp),
                });
            }
        }

        if req.include_tokens {
            for tok in &self.tokens {
                let mut score = 0.0f64;
                let mut reasons = Vec::new();
                let tok_lower = tok.name.to_ascii_lowercase();
                let name_tokens = split_identifier(&tok.name);
                let doc_tokens = tok
                    .doc_summary
                    .as_deref()
                    .map(tokenize_to_set)
                    .unwrap_or_default();

                if !q_lower.is_empty() && tok_lower == q_lower {
                    score += 50.0;
                    reasons.push("exact token".into());
                }
                for term in &query_terms {
                    if name_tokens.iter().any(|nt| nt == term) {
                        score += 15.0;
                        reasons.push(format!("token:{term}"));
                    }
                    if tok.category == *term {
                        score += 8.0;
                        reasons.push(format!("category:{term}"));
                    }
                    if doc_tokens.contains(term) {
                        score += 8.0;
                    }
                    if tok.variant_overrides.iter().any(|v| v.contains(term)) {
                        score += 8.0;
                        reasons.push(format!("variant:{term}"));
                    }
                }
                if score >= 8.0 {
                    hits.push(SearchHit {
                        kind: "token".to_string(),
                        file: tok.file.clone(),
                        name: tok.name.clone(),
                        score: (score * 10.0).round() / 10.0,
                        match_reasons: reasons,
                        line_start: 1,
                        line_end: 1,
                        focus_target_id: None,
                        unshowcased: false,
                        showcased_on: Vec::new(),
                        live_ui_matches: Vec::new(),
                        summary: format!(
                            "token {} = {} [{}] (used {}x{})",
                            tok.name,
                            tok.value_summary,
                            tok.category,
                            tok.used_by_count,
                            if tok.variant_overrides.is_empty() {
                                String::new()
                            } else {
                                format!(", variants: {}", tok.variant_overrides.join(","))
                            }
                        ),
                    });
                }
            }
        }

        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.name.cmp(&b.name))
        });
        let limit = if req.limit == 0 { 6 } else { req.limit };
        hits.truncate(limit);

        let confidence = match hits.as_slice() {
            [] => SearchConfidence::None,
            [_single] => SearchConfidence::Exact,
            [first, second, ..] => {
                if first.score >= second.score * 1.45 && first.score - second.score >= 8.0 {
                    SearchConfidence::Exact
                } else {
                    SearchConfidence::Ambiguous
                }
            }
        };

        SearchResponse {
            query: req.query.clone(),
            confidence,
            query_terms,
            expanded_terms,
            hits,
        }
    }
}

/// Format live host UI entries into an ultra-compact spatial ARIA + `data-pc-source` map (~250 tokens).
pub fn format_live_screen_map(live_ui: &[LiveUiNode], max_chars: Option<usize>) -> String {
    if live_ui.is_empty() {
        return String::new();
    }
    let mut by_region: BTreeMap<&str, Vec<&LiveUiNode>> = BTreeMap::new();
    for node in live_ui {
        by_region.entry(node.region.as_str()).or_default().push(node);
    }

    let mut out = String::new();
    for (region, nodes) in by_region {
        let _ = writeln!(out, "[{region}]");
        let mut seen = BTreeSet::new();
        for n in nodes {
            let label = if n.label.is_empty() {
                String::new()
            } else {
                format!(" \"{}\"", n.label)
            };
            let icon = n
                .icon_hint
                .as_deref()
                .map(|i| format!(" [icon:{i}]"))
                .unwrap_or_default();
            let state = n
                .state
                .as_deref()
                .map(|s| format!(" ({s})"))
                .unwrap_or_default();
            let line = format!(
                "  {}{label}{icon}{state} -> {}:{}",
                n.role, n.pc_file, n.pc_component
            );
            if seen.insert(line.clone()) {
                let _ = writeln!(out, "{line}");
            }
        }
    }

    if let Some(cap) = max_chars {
        if out.chars().count() > cap {
            let mut trimmed: String = out.chars().take(cap).collect();
            trimmed.push_str("\n…[truncated]");
            return trimmed;
        }
    }
    out
}

/// Surgical L2 component slice reader: extracts ONLY `component_name`'s `.pc` lines + referenced tokens.
pub fn extract_component_slice(
    file: &str,
    source: &str,
    doc: &Document,
    component_name: &str,
    token_values: &BTreeMap<String, String>,
    index: Option<&PcSemanticIndex>,
) -> Result<ComponentSlice, String> {
    let comp = doc
        .components
        .iter()
        .find(|c| c.name == component_name || c.name.eq_ignore_ascii_case(component_name))
        .ok_or_else(|| format!("Component \"{component_name}\" not found in \"{file}\"."))?;

    let lines: Vec<&str> = source.lines().collect();
    let total_file_lines = lines.len().max(1);
    let (line_start, line_end) = span_line_range(Some(source), comp.span, comp.doc.as_ref());
    let start_idx = line_start.saturating_sub(1).min(lines.len());
    let end_idx = line_end.min(lines.len()).max(start_idx);
    let slice_text = lines[start_idx..end_idx].join("\n");

    let mut used_tokens = BTreeSet::new();
    let mut dummy_slots = BTreeSet::new();
    let mut dummy_texts = BTreeSet::new();
    let mut dummy_attrs = BTreeSet::new();
    let mut dummy_named = Vec::new();
    let mut dummy_traits = BTreeSet::new();
    if let Some(ref render) = comp.render {
        walk_component_ast(
            render,
            &mut dummy_slots,
            &mut used_tokens,
            &mut dummy_texts,
            &mut dummy_attrs,
            &mut dummy_named,
            &mut dummy_traits,
        );
    }

    let mut referenced_tokens = BTreeMap::new();
    for tok in used_tokens {
        let leaf = tok.rsplit('.').next().unwrap_or(&tok);
        if let Some(val) = token_values.get(&tok).or_else(|| token_values.get(leaf)) {
            referenced_tokens.insert(tok, val.clone());
        }
    }

    let norm_file = normalize_path(file);
    let showcased_on = index
        .and_then(|idx| {
            idx.components
                .iter()
                .find(|c| c.file == norm_file && c.name == comp.name)
                .map(|c| c.showcased_on.clone())
        })
        .unwrap_or_default();

    let slice_lines = (end_idx - start_idx).max(1);
    let compression_ratio = ((total_file_lines as f64 / slice_lines as f64) * 10.0).round() / 10.0;

    Ok(ComponentSlice {
        file: norm_file,
        component: comp.name.clone(),
        line_start,
        line_end,
        total_file_lines,
        compression_ratio,
        source: slice_text,
        referenced_tokens,
        showcased_on,
    })
}

fn format_component_card(c: &IndexedComponent) -> String {
    let mut s = c.name.clone();
    if !c.variants.is_empty() {
        let _ = write!(s, " [{}]", c.variants.join(", "));
    }
    if !c.slots.is_empty() {
        let _ = write!(s, " ({})", c.slots.join(", "));
    }
    if let Some(ref fid) = c.frame_id {
        let _ = write!(s, " @ {fid}");
    } else if !c.showcased_on.is_empty() {
        let first = &c.showcased_on[0];
        let extra = if c.showcased_on.len() > 1 {
            format!(" +{}", c.showcased_on.len() - 1)
        } else {
            String::new()
        };
        let _ = write!(s, " @ {} {}{extra}", first.frame_id, first.artboard);
    } else {
        s.push_str(" [unshowcased]");
    }
    if let Some(ref doc) = c.doc_summary {
        let _ = write!(s, " — {doc}");
    } else if !c.text_literals.is_empty() {
        let preview: Vec<&str> = c.text_literals.iter().take(3).map(String::as_str).collect();
        let _ = write!(s, " — \"{}\"", preview.join("\", \""));
    }
    if !c.aliases.is_empty() {
        let _ = write!(s, " (aka: {})", c.aliases.join(", "));
    }
    s
}

fn collect_usages(
    el: &ElementNode,
    artboard_file: &str,
    artboard_name: &str,
    frame_id: &str,
    import_targets: &BTreeMap<String, String>,
    out: &mut BTreeMap<(String, String), Vec<ShowcaseUsage>>,
) {
    let is_component_call = el
        .tag
        .chars()
        .next()
        .map(|c| c.is_ascii_uppercase())
        .unwrap_or(false);

    if is_component_call {
        let target_file = match el.namespace.as_deref() {
            Some(ns) => import_targets
                .get(ns)
                .cloned()
                .unwrap_or_else(|| artboard_file.to_string()),
            None => artboard_file.to_string(),
        };
        let mut texts = BTreeSet::new();
        collect_shallow_texts(&el.children, 0, &mut texts);
        for (k, v) in &el.args {
            if matches!(k.as_str(), "title" | "aria-label" | "label" | "placeholder") {
                if let Some(s) = v.as_str_like() {
                    if !s.trim().is_empty() {
                        texts.insert(s.trim().to_string());
                    }
                }
            }
        }
        let key = (normalize_path(&target_file), el.tag.clone());
        let list = out.entry(key).or_default();
        if let Some(existing) = list.iter_mut().find(|u| u.frame_id == frame_id) {
            for t in texts {
                if !existing.call_site_texts.contains(&t) && existing.call_site_texts.len() < 12 {
                    existing.call_site_texts.push(t);
                }
            }
        } else {
            list.push(ShowcaseUsage {
                frame_id: frame_id.to_string(),
                artboard: artboard_name.to_string(),
                file: artboard_file.to_string(),
                source_id: el.id.clone(),
                call_site_texts: texts.into_iter().take(12).collect(),
            });
        }
    }

    for child in &el.children {
        match child {
            ChildNode::Element(c) => {
                collect_usages(c, artboard_file, artboard_name, frame_id, import_targets, out);
            }
            ChildNode::Slot { children, .. } | ChildNode::Insert { children, .. } => {
                for nested in children {
                    if let ChildNode::Element(c) = nested {
                        collect_usages(
                            c,
                            artboard_file,
                            artboard_name,
                            frame_id,
                            import_targets,
                            out,
                        );
                    }
                }
            }
            ChildNode::Text { .. } => {}
        }
    }
}

fn collect_shallow_texts(children: &[ChildNode], depth: usize, out: &mut BTreeSet<String>) {
    if depth > 2 {
        return;
    }
    for ch in children {
        match ch {
            ChildNode::Text { value, .. } => {
                if let Some(s) = value.as_str_like() {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() && trimmed.len() <= 80 {
                        out.insert(trimmed.to_string());
                    }
                }
            }
            ChildNode::Insert { children, .. } | ChildNode::Slot { children, .. } => {
                collect_shallow_texts(children, depth + 1, out);
            }
            ChildNode::Element(e) => {
                collect_shallow_texts(&e.children, depth + 1, out);
            }
        }
    }
}

fn walk_component_ast(
    el: &ElementNode,
    slots: &mut BTreeSet<String>,
    tokens_used: &mut BTreeSet<String>,
    text_literals: &mut BTreeSet<String>,
    attr_labels: &mut BTreeSet<String>,
    named_nodes: &mut Vec<String>,
    traits: &mut BTreeSet<String>,
) {
    if let Some(ref name) = el.name {
        named_nodes.push(format!("{}#{name}", el.tag));
    }
    match el.tag.as_str() {
        "button" => {
            traits.insert("button".into());
        }
        "input" | "textarea" => {
            traits.insert("input".into());
            traits.insert("composer".into());
        }
        "aside" => {
            traits.insert("sidebar".into());
            traits.insert("panel".into());
        }
        "nav" | "header" => {
            traits.insert("toolbar".into());
            traits.insert("bar".into());
        }
        "dialog" => {
            traits.insert("modal".into());
            traits.insert("dialog".into());
        }
        _ => {}
    }

    for (k, v) in &el.args {
        if matches!(k.as_str(), "title" | "aria-label" | "role" | "placeholder") {
            if let Some(s) = v.as_str_like() {
                let t = s.trim();
                if !t.is_empty() {
                    attr_labels.insert(t.to_string());
                }
            }
        }
    }

    for sb in &el.styles {
        if sb
            .variant_combos
            .iter()
            .flatten()
            .any(|v| v.contains("light") || v.contains("dark") || v.contains("compact"))
        {
            traits.insert("themed".into());
        }
        for decl in &sb.declarations {
            collect_expr_tokens(&decl.value, tokens_used);
            match decl.name.as_str() {
                "backdropFilter" => {
                    traits.insert("glass".into());
                    traits.insert("floating".into());
                }
                "shadow" | "boxShadow" => {
                    traits.insert("floating".into());
                }
                "position" => {
                    if let Some(s) = decl.value.as_str_like() {
                        if s == "fixed" || s == "absolute" {
                            traits.insert("floating".into());
                            traits.insert("overlay".into());
                        }
                    }
                }
                "radius" | "borderRadius" => {
                    if let Expr::Reference(r) = &decl.value {
                        if r.display().to_ascii_lowercase().contains("pill") {
                            traits.insert("pill".into());
                        }
                    } else if decl.value.as_f64().unwrap_or(0.0) >= 99.0 {
                        traits.insert("pill".into());
                    }
                }
                "display" => {
                    if decl.value.as_str_like() == Some("grid") {
                        traits.insert("grid".into());
                    }
                }
                _ => {}
            }
        }
    }

    for child in &el.children {
        match child {
            ChildNode::Element(c) => walk_component_ast(
                c,
                slots,
                tokens_used,
                text_literals,
                attr_labels,
                named_nodes,
                traits,
            ),
            ChildNode::Text { value, .. } => {
                if let Some(s) = value.as_str_like() {
                    let t = s.trim();
                    if !t.is_empty() && t.len() <= 80 {
                        text_literals.insert(t.to_string());
                    }
                }
            }
            ChildNode::Slot { name, children, .. } => {
                slots.insert(name.clone());
                for sc in children {
                    match sc {
                        ChildNode::Element(c) => walk_component_ast(
                            c,
                            slots,
                            tokens_used,
                            text_literals,
                            attr_labels,
                            named_nodes,
                            traits,
                        ),
                        ChildNode::Text { value, .. } => {
                            if let Some(s) = value.as_str_like() {
                                let t = s.trim();
                                if !t.is_empty() && t.len() <= 80 {
                                    text_literals.insert(t.to_string());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            ChildNode::Insert { children, .. } => {
                for ic in children {
                    if let ChildNode::Element(c) = ic {
                        walk_component_ast(
                            c,
                            slots,
                            tokens_used,
                            text_literals,
                            attr_labels,
                            named_nodes,
                            traits,
                        );
                    }
                }
            }
        }
    }
}

fn collect_expr_tokens(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        Expr::Reference(r) | Expr::Var(r) => {
            if r.segments.len() >= 2 {
                out.insert(r.display());
            }
        }
        Expr::Map(entries) => {
            for (_, v) in entries {
                collect_expr_tokens(v, out);
            }
        }
        Expr::List(items) | Expr::Spaced(items) | Expr::Comma(items) => {
            for item in items {
                collect_expr_tokens(item, out);
            }
        }
        Expr::FunctionCall { args, .. } => {
            for a in args {
                collect_expr_tokens(&a.value, out);
            }
        }
        _ => {}
    }
}

fn infer_traits_from_name(name: &str, traits: &mut BTreeSet<String>) {
    let low = name.to_ascii_lowercase();
    for (needle, tr) in [
        ("btn", "button"),
        ("button", "button"),
        ("pill", "pill"),
        ("badge", "badge"),
        ("chip", "chip"),
        ("toolbar", "toolbar"),
        ("popover", "popover"),
        ("modal", "modal"),
        ("card", "card"),
        ("panel", "panel"),
        ("drawer", "drawer"),
        ("sidebar", "sidebar"),
        ("tab", "tab"),
        ("menu", "menu"),
        ("bubble", "bubble"),
        ("pin", "pin"),
        ("composer", "composer"),
        ("slider", "slider"),
        ("avatar", "avatar"),
    ] {
        if low.contains(needle) {
            traits.insert(tr.to_string());
        }
    }
}

fn span_line_range(
    source: Option<&str>,
    span: Span,
    doc: Option<&DocComment>,
) -> (usize, usize) {
    let Some(src) = source else {
        let start = span.line.max(1);
        return (start, start);
    };
    let start_byte = span.start.min(src.len());
    let end_byte = span.end.min(src.len()).max(start_byte);
    let mut start_line = src[..start_byte].bytes().filter(|&b| b == b'\n').count() + 1;
    let end_line = src[..end_byte].bytes().filter(|&b| b == b'\n').count() + 1;

    // Walk backward slightly to include immediately preceding `/** ... */` doc comment block.
    if doc.is_some() && start_line > 1 {
        let lines: Vec<&str> = src.lines().collect();
        let mut cursor = start_line - 1;
        while cursor > 0 && lines[cursor - 1].trim().is_empty() {
            cursor -= 1;
        }
        if cursor > 0 && lines[cursor - 1].trim_end().ends_with("*/") {
            while cursor > 0 {
                let l = lines[cursor - 1].trim_start();
                cursor -= 1;
                if l.starts_with("/**") || l.starts_with("/*") {
                    start_line = cursor + 1;
                    break;
                }
            }
        }
    }
    (start_line, end_line.max(start_line))
}

fn first_prose_sentence(text: &str) -> Option<String> {
    let mut parts = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('*').trim();
        if trimmed.is_empty() || trimmed.starts_with('@') {
            continue;
        }
        parts.push(trimmed);
        if parts.join(" ").len() >= 110 {
            break;
        }
    }
    let joined = parts.join(" ");
    if joined.is_empty() {
        None
    } else if joined.len() > 140 {
        Some(format!("{}…", joined.chars().take(139).collect::<String>()))
    } else {
        Some(joined)
    }
}

fn extract_list_annotation(doc: &DocComment, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for ann in &doc.annotations {
        if ann.name != name {
            continue;
        }
        for arg in &ann.args {
            if let Some(s) = arg.value.as_str_like() {
                for piece in s.split(',') {
                    let clean = piece.trim();
                    if !clean.is_empty() {
                        out.push(clean.to_string());
                    }
                }
            } else if let Expr::List(items) = &arg.value {
                for item in items {
                    if let Some(s) = item.as_str_like() {
                        let clean = s.trim();
                        if !clean.is_empty() {
                            out.push(clean.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

fn resolve_relative(from_file: &str, rel_path: &str) -> String {
    let cleaned = rel_path.trim_start_matches("./");
    if let Some((dir, _)) = from_file.rsplit_once('/') {
        if !dir.is_empty() && !cleaned.contains('/') {
            return normalize_path(&format!("{dir}/{cleaned}"));
        }
    }
    normalize_path(cleaned)
}

fn classify_token_category(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("surface") || lower.contains("bg") || lower.contains("glass") || lower.contains("backdrop") {
        "surface"
    } else if lower.contains("ink") || lower.contains("prose") || lower.contains("muted") || lower.contains("faint") {
        "ink"
    } else if lower.contains("border") || lower.contains("divider") || lower.contains("line") {
        "border"
    } else if lower.contains("space") || lower.contains("gap") || lower.contains("pad") {
        "space"
    } else if lower.contains("radius") || lower.contains("round") {
        "radius"
    } else if lower.contains("text") || lower.contains("font") || lower.contains("size") {
        "typography"
    } else if lower.contains("green") || lower.contains("blue") || lower.contains("accent") || lower.contains("danger") || lower.contains("component") {
        "accent"
    } else {
        "other"
    }
}

fn compact_expr(expr: &Expr) -> String {
    match expr {
        Expr::Number(n) => format!("{n}"),
        Expr::Measurement { value, unit } => format!("{value}{unit}"),
        Expr::HexColor(s) | Expr::Keyword(s) | Expr::Raw(s) => s.clone(),
        Expr::Str(s) => format!("\"{s}\""),
        Expr::Bool(b) => b.to_string(),
        Expr::Reference(r) | Expr::Var(r) => r.display(),
        Expr::FunctionCall { name, .. } => format!("{name}(…)"),
        _ => "…".to_string(),
    }
}

fn split_identifier(ident: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = ident.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(stem_word(&cur.to_ascii_lowercase()));
                cur.clear();
            }
            continue;
        }
        let split_camel = ch.is_ascii_uppercase()
            && !cur.is_empty()
            && (chars.get(i.wrapping_sub(1)).map(|p| p.is_ascii_lowercase()).unwrap_or(false)
                || chars.get(i + 1).map(|n| n.is_ascii_lowercase()).unwrap_or(false));
        if split_camel {
            tokens.push(stem_word(&cur.to_ascii_lowercase()));
            cur.clear();
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        tokens.push(stem_word(&cur.to_ascii_lowercase()));
    }
    tokens.retain(|t| !t.is_empty() && t != "pc");
    tokens
}

fn tokenize_query(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-') {
        if part.is_empty() {
            continue;
        }
        for tok in split_identifier(part) {
            if !out.contains(&tok) {
                out.push(tok);
            }
        }
    }
    out
}

fn tokenize_to_set(text: &str) -> BTreeSet<String> {
    tokenize_query(text).into_iter().collect()
}

fn stem_word(w: &str) -> String {
    if w.len() <= 3 {
        return w.to_string();
    }
    if let Some(base) = w.strip_suffix("ies") {
        if base.len() >= 2 {
            return format!("{base}y");
        }
    }
    if let Some(base) = w.strip_suffix("ing") {
        if base.len() >= 4 {
            return base.to_string();
        }
    }
    if let Some(base) = w.strip_suffix('s') {
        if !w.ends_with("ss") && !w.ends_with("us") && base.len() >= 3 {
            return base.to_string();
        }
    }
    w.to_string()
}

fn is_stop_word(w: &str) -> bool {
    matches!(
        w,
        "a" | "an"
            | "the"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "to"
            | "of"
            | "in"
            | "on"
            | "at"
            | "for"
            | "with"
            | "from"
            | "this"
            | "that"
            | "these"
            | "those"
            | "it"
            | "its"
            | "me"
            | "my"
            | "you"
            | "your"
            | "we"
            | "show"
            | "find"
            | "where"
            | "what"
            | "which"
            | "can"
            | "could"
            | "would"
            | "want"
            | "see"
            | "look"
            | "ui"
            | "little"
            | "small"
            | "thing"
            | "stuff"
            | "please"
            | "there"
            | "no"
            | "yes"
            | "component"
    )
}

/// Compact UI-domain synonym thesaurus mapping human visual words <-> engineering primitives.
fn expand_synonyms(terms: &[String]) -> BTreeSet<String> {
    const GROUPS: &[&[&str]] = &[
        &["chat", "comment", "message", "room", "pin", "thread", "note", "reply"],
        &["bubble", "popover", "composer", "balloon", "tooltip", "comment", "pin", "popup"],
        &["button", "btn", "tool", "action", "icon", "trigger", "control"],
        &["toolbar", "bar", "pill", "strip", "chrome", "dock", "nav"],
        &["popup", "popover", "modal", "dialog", "menu", "dropdown", "overlay", "floating", "sheet"],
        &["badge", "pill", "chip", "tag", "status", "indicator"],
        &["sidebar", "panel", "drawer", "rail", "inspector", "tree", "layer"],
        &["tab", "switcher", "segment", "header", "bar"],
        &["input", "textbox", "textarea", "composer", "field", "prompt", "box"],
        &["theme", "mode", "light", "dark", "compact", "variant", "token"],
        &["presence", "avatar", "profile", "user", "collaborator", "cursor", "agent"],
        &["slider", "dial", "knob", "range", "scrubber", "control"],
        &["card", "tile", "node", "item", "box", "surface"],
        &["doodle", "pencil", "draw", "sketch", "brush"],
        &["preview", "play", "present", "fullscreen", "viewport"],
        &["export", "share", "download", "save", "publish"],
    ];

    let mut out: BTreeSet<String> = terms.iter().cloned().collect();
    for term in terms {
        for group in GROUPS {
            if group.iter().any(|&w| w == term) {
                for &syn in *group {
                    out.insert(syn.to_string());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_document;

    #[test]
    fn hybrid_search_finds_chat_bubble_tool_and_unshowcased_composer_in_one_hop() {
        let stage_src = r#"target html
/**
 * Floating bottom canvas toolbar pill.
 * @region("bottom-toolbar")
 */
public component StageToolbarPill {
  render div root {
    style { radius: 10px; backdropFilter: blur(24px) }
    slot children
  }
}

/**
 * Icon button inside the bottom stage toolbar (Play, Comment pin, Doodle, Zoom).
 * @aka("toolbar button", "tool icon")
 * @region("bottom-toolbar")
 */
public component StageToolBtn {
  variant active
  render button root(type: "button") {
    slot children
  }
}
"#;
        let room_src = r#"target html
/**
 * Floating comment input bubble opened on canvas click when the Comment pin tool is active.
 * @aka("chat bubble", "comment popover", "pin bubble")
 */
public component CanvasPinComposer {
  render div root {
    style { backdropFilter: blur(18px); shadow: { x: 0, y: 18px, blur: 44px, color: rgba(0,0,0,0.6) } }
    div header { slot header { text "Pin on Canvas" } }
    slot body
    div footer { slot footer }
  }
}

/**
 * Top-right live diagnostics status pill.
 * @region("top-right")
 */
public component DiagnosticsBadge {
  variant clean
  render span root {
    style { radius: 999px }
    slot children { text "0 issues" }
  }
}
"#;
        let showcase_src = r#"target html
import "./stage-chrome.pc" as chrome
import "./chat-room.pc" as room

/**
 * Stage chrome & bottom toolbar showcase.
 * @frame(x: 0, y: 0, width: 600, height: 300)
 */
public component StageChromeCanvas {
  render div card {
    room.DiagnosticsBadge(clean: true) { text "0 issues" }
    chrome.StageToolbarPill {
      chrome.StageToolBtn { text "▶" }
      chrome.StageToolBtn { text "💬" }
    }
  }
}
"#;

        let mut docs = BTreeMap::new();
        docs.insert(
            "stage-chrome.pc".to_string(),
            (
                parse_document(stage_src, "stage-chrome.pc").unwrap(),
                Some(stage_src.to_string()),
            ),
        );
        docs.insert(
            "chat-room.pc".to_string(),
            (
                parse_document(room_src, "chat-room.pc").unwrap(),
                Some(room_src.to_string()),
            ),
        );
        docs.insert(
            "studio-showcase.pc".to_string(),
            (
                parse_document(showcase_src, "studio-showcase.pc").unwrap(),
                Some(showcase_src.to_string()),
            ),
        );

        let idx = PcSemanticIndex::build("studio-showcase.pc", &docs);

        // Verify unshowcased detection!
        let composer = idx
            .components
            .iter()
            .find(|c| c.name == "CanvasPinComposer")
            .expect("CanvasPinComposer indexed");
        assert!(composer.unshowcased);

        // Live spatial DOM node from running Studio app!
        let live_ui = vec![
            LiveUiNode {
                region: "bottom-toolbar".into(),
                role: "button".into(),
                label: "Comment pin".into(),
                icon_hint: Some("comment-bubble".into()),
                state: None,
                pc_file: "stage-chrome.pc".into(),
                pc_component: "StageToolBtn".into(),
                pc_source_id: "el:button#root".into(),
                rect: Some([0.48, 0.94, 0.03, 0.04]),
            },
            LiveUiNode {
                region: "top-right".into(),
                role: "status".into(),
                label: "0 issues".into(),
                icon_hint: None,
                state: Some("clean".into()),
                pc_file: "chat-room.pc".into(),
                pc_component: "DiagnosticsBadge".into(),
                pc_source_id: "el:span#root".into(),
                rect: Some([0.85, 0.03, 0.08, 0.03]),
            },
        ];

        // Query 1: Craig's exact words!
        let res = idx.search(&SearchRequest {
            query: "little chat bubble tool".into(),
            limit: 5,
            include_tokens: false,
            live_ui: live_ui.clone(),
            recent_targets: vec![],
        });
        let top_names: Vec<&str> = res.hits.iter().take(2).map(|h| h.name.as_str()).collect();
        assert!(
            top_names.contains(&"CanvasPinComposer") && top_names.contains(&"StageToolBtn"),
            "expected CanvasPinComposer and StageToolBtn in top 2, got: {:?}",
            res.hits
        );

        // Query 2: Spatial + label query hits DiagnosticsBadge with Exact confidence
        let res2 = idx.search(&SearchRequest {
            query: "top right issues badge".into(),
            limit: 5,
            include_tokens: false,
            live_ui: live_ui.clone(),
            recent_targets: vec![],
        });
        assert_eq!(res2.hits.first().map(|h| h.name.as_str()), Some("DiagnosticsBadge"));
        assert_eq!(res2.confidence, SearchConfidence::Exact);

        // Verify L0 skeleton compression & L2 surgical slice
        let map = idx.component_map_text(None);
        assert!(map.contains("CanvasPinComposer"));
        assert!(map.contains("[unshowcased]"));
        assert!(map.contains("StageToolBtn"));

        let slice = extract_component_slice(
            "chat-room.pc",
            room_src,
            &docs["chat-room.pc"].0,
            "CanvasPinComposer",
            &BTreeMap::new(),
            Some(&idx),
        )
        .unwrap();
        assert!(slice.source.contains("public component CanvasPinComposer"));
        assert!(!slice.source.contains("DiagnosticsBadge"));
        assert!(slice.compression_ratio >= 1.5);
    }
}
