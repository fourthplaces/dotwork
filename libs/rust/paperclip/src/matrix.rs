//! Target-agnostic static variant-matrix enumerator for zero-config component catalogs,
//! headless visual contact sheets, and CI visual regression testing (`T61`).
//!
//! Pure and zero-I/O: inspects any [`PcGraph`] (`html`, `swiftui`, `compose`, `dotwork/*`) and
//! produces a bounded, deterministic list of [`MatrixCase`] snapshots covering default desktop,
//! mobile responsive width, opposite theme modes (`light`/`dark`/`block`), and declared
//! component variants (boolean states + exclusive variant arms) with zero `.stories.tsx` files.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ast::{ComponentDecl, Document, PcFileKind, VariantKind};
use crate::semantic::PcGraph;

/// Default maximum number of tiles per component so contact sheets stay scannable for multimodal LLMs.
pub const DEFAULT_MAX_CASES_PER_COMPONENT: usize = 8;

/// One concrete state × theme × viewport cell in a component's visual verification matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixCase {
    /// Deterministic URL/filename-safe identifier (e.g. `"ActionCard__default_1024"`).
    pub id: String,
    /// Public component name being rendered.
    pub component: String,
    /// Human- and multimodal-LLM-readable tile caption (e.g. `"ActionCard · light · 1024px"`).
    pub label: String,
    /// Active document-level theme/mode variants (e.g. `["light"]` or `["dark", "block"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub theme_variants: Vec<String>,
    /// Active component-level variants (e.g. `["danger"]` or `["open"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component_variants: Vec<String>,
    /// Simulated viewport width in CSS px / pt / dp.
    pub viewport_width: u32,
    /// Simulated viewport height in CSS px / pt / dp.
    pub viewport_height: u32,
    /// Right-to-left text direction mode.
    #[serde(default)]
    pub rtl: bool,
    /// High-contrast accessibility mode.
    #[serde(default)]
    pub high_contrast: bool,
    /// Optional Chaos Monkey text-stress mode (`"german_2x"`, `"arabic_rtl"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_fuzz_mode: Option<String>,
    /// Accessibility Dynamic Type zoom percentage (default `100`).
    #[serde(default = "default_font_scale")]
    pub font_scale_percent: u32,
    /// True when the component declared an explicit `@frame(width, height)` canvas size.
    #[serde(default)]
    pub has_explicit_frame: bool,
}

fn default_font_scale() -> u32 {
    100
}

/// Options controlling matrix enumeration bounds.
#[derive(Debug, Clone)]
pub struct MatrixOptions {
    pub desktop_width: u32,
    pub desktop_height: u32,
    pub mobile_width: u32,
    pub mobile_height: u32,
    pub max_cases_per_component: usize,
    pub component_filter: Option<String>,
    /// Append hostile UI Chaos Monkey stress tiles (`320px`, 2× German, RTL Arabic, 135% zoom).
    pub fuzz: bool,
}

impl Default for MatrixOptions {
    fn default() -> Self {
        Self {
            desktop_width: 720,
            desktop_height: 420,
            mobile_width: 390,
            mobile_height: 420,
            max_cases_per_component: DEFAULT_MAX_CASES_PER_COMPONENT,
            component_filter: None,
            fuzz: false,
        }
    }
}

/// Statically enumerate the visual verification matrix for the entry document of `graph`.
pub fn enumerate_document_matrix(
    graph: &PcGraph,
    entry_path: &str,
    opts: &MatrixOptions,
) -> Vec<MatrixCase> {
    let Some(doc) = graph.documents.get(entry_path) else {
        return Vec::new();
    };
    let theme_modes = discover_primary_theme_modes(graph);
    let components = select_matrix_components(doc, opts.component_filter.as_deref());
    let mut out = Vec::new();

    for comp in components {
        let mut cases = enumerate_component_cases(comp, &theme_modes, opts);
        out.append(&mut cases);
    }
    out
}

fn select_matrix_components<'a>(
    doc: &'a Document,
    filter: Option<&str>,
) -> Vec<&'a ComponentDecl> {
    if let Some(name) = filter {
        return doc
            .components
            .iter()
            .filter(|c| c.name == name)
            .collect();
    }
    let publics: Vec<&ComponentDecl> = doc.components.iter().filter(|c| c.is_public).collect();
    if !publics.is_empty() {
        publics
    } else {
        doc.components.iter().take(1).collect()
    }
}

/// Discover primary theme modes (`light`, `dark`, `block`) declared across imported `TokenFile`s.
fn discover_primary_theme_modes(graph: &PcGraph) -> Vec<String> {
    let mut declared: BTreeSet<String> = BTreeSet::new();
    for doc in graph.documents.values() {
        if doc.classify_kind() == PcFileKind::TokenFile || !doc.token_variants.is_empty() {
            for v in &doc.variants {
                if v.is_public {
                    declared.insert(v.name.clone());
                }
            }
            for tv in &doc.token_variants {
                for combo in &tv.variant_combos {
                    if combo.len() == 1 {
                        if let Some(seg) = combo[0].segments.last() {
                            declared.insert(seg.clone());
                        }
                    }
                }
            }
        }
    }
    // Prefer canonical light/dark/block modes in deterministic order so 288-variant token files
    // don't explode the visual matrix.
    let mut modes = Vec::new();
    for preferred in ["light", "dark", "block"] {
        if declared.contains(preferred) {
            modes.push(preferred.to_string());
        }
    }
    modes
}

fn enumerate_component_cases(
    comp: &ComponentDecl,
    theme_modes: &[String],
    opts: &MatrixOptions,
) -> Vec<MatrixCase> {
    let cap = opts.max_cases_per_component.max(1);
    let mut cases: Vec<MatrixCase> = Vec::new();
    let cname = &comp.name;

    // Respect declared `@frame(width, height)` canvas bounds when present so desktop IDEs (`1280x800`),
    // hardware synths (`960x580`), and iPhone screens (`390x844`) are rendered at their true geometry!
    let explicit_frame = comp.doc.as_ref().and_then(|d| d.frame_bounds());
    let has_explicit_frame = explicit_frame.is_some();
    let (primary_w, primary_h) = match explicit_frame {
        Some((_, _, fw, fh)) if fw > 0.0 && fh > 0.0 => (
            (fw.round() as u32).clamp(280, 1600),
            (fh.round() as u32).clamp(240, 1200),
        ),
        _ => (opts.desktop_width, opts.desktop_height),
    };
    let is_dedicated_desktop_frame = explicit_frame.is_some_and(|(_, _, fw, _)| fw >= 960.0);

    // 1. Default primary state.
    cases.push(MatrixCase {
        id: format!("{cname}__default"),
        component: cname.clone(),
        label: format!("{cname} · default · {primary_w}px"),
        theme_variants: Vec::new(),
        component_variants: Vec::new(),
        viewport_width: primary_w,
        viewport_height: primary_h,
        rtl: false,
        high_contrast: false,
        text_fuzz_mode: None,
        font_scale_percent: 100,
        has_explicit_frame,
    });
    if cases.len() >= cap {
        return cases;
    }

    // 2. Primary opposite theme mode (e.g. `light` or `dark`).
    if let Some(theme) = theme_modes.first() {
        cases.push(MatrixCase {
            id: format!("{cname}__theme_{theme}"),
            component: cname.clone(),
            label: format!("{cname} · {theme} · {primary_w}px"),
            theme_variants: vec![theme.clone()],
            component_variants: Vec::new(),
            viewport_width: primary_w,
            viewport_height: primary_h,
            rtl: false,
            high_contrast: false,
            text_fuzz_mode: None,
            font_scale_percent: 100,
            has_explicit_frame,
        });
    }
    if cases.len() >= cap {
        return cases;
    }

    // 3. Mobile responsive viewport (`390px`) — skip if component is already a mobile-width frame
    //    or a dedicated desktop/hardware canvas (`>= 960px`) unless `--fuzz` is explicitly requested!
    if (!is_dedicated_desktop_frame || opts.fuzz) && primary_w != opts.mobile_width {
        cases.push(MatrixCase {
            id: format!("{cname}__mobile_{}", opts.mobile_width),
            component: cname.clone(),
            label: format!("{cname} · mobile · {}px", opts.mobile_width),
            theme_variants: Vec::new(),
            component_variants: Vec::new(),
            viewport_width: opts.mobile_width,
            viewport_height: opts.mobile_height,
            rtl: false,
            high_contrast: false,
            text_fuzz_mode: None,
            font_scale_percent: 100,
            has_explicit_frame: false,
        });
    }
    if cases.len() >= cap {
        return cases;
    }

    // 4. Component-declared interactive / tone / open / error variants.
    for v in &comp.variants {
        match &v.kind {
            VariantKind::Boolean { name, .. } => {
                if cases.len() >= cap {
                    break;
                }
                cases.push(MatrixCase {
                    id: format!("{cname}__var_{name}"),
                    component: cname.clone(),
                    label: format!("{cname} · {name} · {primary_w}px"),
                    theme_variants: Vec::new(),
                    component_variants: vec![name.clone()],
                    viewport_width: primary_w,
                    viewport_height: primary_h,
                    rtl: false,
                    high_contrast: false,
                    text_fuzz_mode: None,
                    font_scale_percent: 100,
                    has_explicit_frame,
                });
            }
            VariantKind::Exclusive {
                group,
                states,
                initial,
                ..
            } => {
                for state in states {
                    if state == initial {
                        continue;
                    }
                    if cases.len() >= cap {
                        break;
                    }
                    cases.push(MatrixCase {
                        id: format!("{cname}__var_{group}_{state}"),
                        component: cname.clone(),
                        label: format!("{cname} · {group}={state} · {primary_w}px"),
                        theme_variants: Vec::new(),
                        component_variants: vec![state.clone()],
                        viewport_width: primary_w,
                        viewport_height: primary_h,
                        rtl: false,
                        high_contrast: false,
                        text_fuzz_mode: None,
                        font_scale_percent: 100,
                        has_explicit_frame,
                    });
                }
            }
        }
    }

    // 5. Optional Chaos Monkey hostile layout fuzzing tiles.
    if opts.fuzz {
        cases.push(MatrixCase {
            id: format!("{cname}__fuzz_narrow_320"),
            component: cname.clone(),
            label: format!("{cname} · CHAOS narrow · 320px"),
            theme_variants: Vec::new(),
            component_variants: Vec::new(),
            viewport_width: 320,
            viewport_height: opts.mobile_height,
            rtl: false,
            high_contrast: false,
            text_fuzz_mode: None,
            font_scale_percent: 100,
            has_explicit_frame: false,
        });
        cases.push(MatrixCase {
            id: format!("{cname}__fuzz_german_2x"),
            component: cname.clone(),
            label: format!("{cname} · CHAOS German 2x · 390px"),
            theme_variants: Vec::new(),
            component_variants: Vec::new(),
            viewport_width: opts.mobile_width,
            viewport_height: opts.mobile_height,
            rtl: false,
            high_contrast: false,
            text_fuzz_mode: Some("german_2x".into()),
            font_scale_percent: 100,
            has_explicit_frame: false,
        });
        cases.push(MatrixCase {
            id: format!("{cname}__fuzz_rtl_arabic"),
            component: cname.clone(),
            label: format!("{cname} · CHAOS RTL Arabic · 390px"),
            theme_variants: Vec::new(),
            component_variants: Vec::new(),
            viewport_width: opts.mobile_width,
            viewport_height: opts.mobile_height,
            rtl: true,
            high_contrast: false,
            text_fuzz_mode: Some("arabic_rtl".into()),
            font_scale_percent: 100,
            has_explicit_frame: false,
        });
        cases.push(MatrixCase {
            id: format!("{cname}__fuzz_zoom_135"),
            component: cname.clone(),
            label: format!("{cname} · CHAOS 135% Zoom · 390px"),
            theme_variants: Vec::new(),
            component_variants: Vec::new(),
            viewport_width: opts.mobile_width,
            viewport_height: opts.mobile_height,
            rtl: false,
            high_contrast: false,
            text_fuzz_mode: None,
            font_scale_percent: 135,
            has_explicit_frame: false,
        });
    }

    cases
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::semantic::MemoryFileLoader;

    #[test]
    fn enumerates_default_theme_mobile_and_variant_arms_deterministically() {
        let tokens = "\
public token surface = #141820
public token ink = #f8fafc
public variant light
token variant light { surface: #ffffff; ink: #0f172a }
";
        let card = "\
target html
import \"./tokens.pc\" as t
public component ActionButton {
  prop label: string = \"Save\"
  variant tone = primary | secondary | danger
  variant disabled
  render button root(type: \"button\") { text label }
}
";
        let loader = MemoryFileLoader::default()
            .with_file("tokens.pc", tokens)
            .with_file("btn.pc", card);
        let graph = PcGraph::load("btn.pc", &loader).unwrap();
        let cases = enumerate_document_matrix(&graph, "btn.pc", &MatrixOptions::default());

        let ids: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "ActionButton__default",
                "ActionButton__theme_light",
                "ActionButton__mobile_390",
                "ActionButton__var_tone_secondary",
                "ActionButton__var_tone_danger",
                "ActionButton__var_disabled",
            ]
        );
        assert_eq!(cases[1].theme_variants, vec!["light".to_string()]);
        assert_eq!(cases[2].viewport_width, 390);
        assert_eq!(cases[4].component_variants, vec!["danger".to_string()]);
    }
}
