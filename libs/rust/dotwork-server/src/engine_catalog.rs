//! Built-in vetted Off-the-Shelf Engine Catalog (`dotwork_server::engine_catalog`).
//!
//! Gives AI agents and Studio a compact, platform-aware catalog of ready-to-install rendering
//! engines (e.g. `custom/scene-3d`, `custom/liquid-glass`, `custom/meridian-globe`) alongside
//! compiled built-ins (`dotwork/brushwork`, `dotwork/skin`, `html`) and workspace-local custom
//! engines (`engines/<name>/schema.json`).
//!
//! Installing a catalog engine via `dotwork_provision_engine` writes `engines/<slug>/schema.json`,
//! `engines/<slug>/engine.ts`, and `engines/<slug>/scene.pc` into the session workspace in one
//! atomic, undoable transaction with zero manual scaffolding.

use serde::{Deserialize, Serialize};

use crate::synthesis::{parse_custom_engine_pipeline, EnginePipelineSpec, PipelineClarifierSpec};

/// Compact 1-entry catalog summary exposed in `brief_session` (`engineCatalog`) so AI agents can
/// invisibly match the right visual medium across built-ins, installed custom engines, and vetted
/// off-the-shelf templates without bloating the prompt context.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEngineEntry {
    pub target_id: String,
    pub slug: String,
    pub label: String,
    pub summary: String,
    /// `"builtin"` | `"installed"` | `"catalog"`
    pub source: String,
    pub installed: bool,
    pub platforms: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intent_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doodle_semantics: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clarifiers: Vec<PipelineClarifierSpec>,
}

/// Complete file bundle for provisioning an off-the-shelf custom engine into `engines/<slug>/`.
#[derive(Debug, Clone)]
pub struct ProvisionedEngineBundle {
    pub slug: String,
    pub target_id: String,
    pub label: String,
    pub schema_json: String,
    pub engine_ts: String,
    pub scene_pc: String,
}

const SCENE_3D_SCHEMA: &str = r##"{
  "id": "custom/scene-3d",
  "label": "Interactive 3D Studio",
  "description": "Interactive drag-to-orbit WebGL2 PBR 3D studio showcase for sculpted forms, product turntables, crystal prisms, and 3D hero elements.",
  "runtime": "web-dom",
  "surface": "webgl2",
  "mountable": true,
  "embedModes": ["layer", "overlay"],
  "platforms": ["web"],
  "intentTags": ["3d", "3d-model", "turntable", "product", "pbr", "sculpture", "orb", "torus", "crystal", "interactive-3d"],
  "doodleSemantics": "Freehand strokes define the 3D subject placement or silhouette focus; motion arrows set orbit axis, spin direction, and turntable speed.",
  "clarifiers": [
    {
      "id": "scene3d-form",
      "when": "when the 3D subject or material feel is unspecified",
      "question": "What 3D form and finish should we sculpt here?",
      "options": [
        "Brushed titanium torus knot",
        "Frosted glass crystal prism",
        "Obsidian product pod with rim light",
        "Iridescent sculpted orb"
      ]
    }
  ],
  "pipeline": {
    "supportsDoodleInput": true,
    "supportsMotionArrows": true,
    "supportsLayerSlicing": false,
    "supportsPrivateDrafts": true,
    "promptGuide": "Mount <Scene3D /> inside an HTML container or standalone scene. Map material/lighting cues onto form, lighting, metallic, roughness, accentColor, and spinSpeed."
  },
  "elements": [
    {
      "tag": "Scene3D",
      "description": "Interactive PBR 3D turntable & raymarched studio sculpture.",
      "children": "none",
      "args": [
        { "name": "form", "label": "3D Form", "type": "enum", "options": ["torus-knot", "crystal-prism", "product-pod", "sculpted-orb"], "default": "torus-knot", "group": "Subject", "display": "segmented" },
        { "name": "lighting", "label": "Studio Light", "type": "enum", "options": ["studio", "rim-neon", "golden-hour", "obsidian"], "default": "studio", "group": "Lighting", "display": "pills" },
        { "name": "accentColor", "label": "Accent Light", "type": "color", "default": "#38bdf8", "group": "Lighting" },
        { "name": "baseColor", "label": "Surface Tint", "type": "color", "default": "#cbd5e1", "group": "Material" },
        { "name": "metallic", "label": "Metallic", "type": "number", "min": 0, "max": 1, "step": 0.02, "default": 0.82, "group": "Material" },
        { "name": "roughness", "label": "Roughness", "type": "number", "min": 0.05, "max": 0.95, "step": 0.02, "default": 0.22, "group": "Material" },
        { "name": "spinSpeed", "label": "Turntable Speed", "type": "number", "min": -2.0, "max": 2.0, "step": 0.05, "default": 0.45, "group": "Camera" },
        { "name": "elevation", "label": "Camera Tilt", "type": "number", "min": -0.9, "max": 0.9, "step": 0.02, "default": 0.24, "group": "Camera" },
        { "name": "zoom", "label": "Zoom", "type": "number", "min": 0.65, "max": 1.65, "step": 0.02, "default": 1.0, "group": "Camera" }
      ]
    }
  ]
}
"##;

const SCENE_3D_ENGINE_TS: &str = r##"import { defineShaderEngine } from '@dotwork/code-runtime';
import schema from './schema.json';

const FRAGMENT_SHADER = `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 fragColor;
uniform vec2 uSize;
uniform float uTime;
uniform float u_form;
uniform float u_lighting;
uniform vec3 u_accentColor;
uniform vec3 u_baseColor;
uniform float u_metallic;
uniform float u_roughness;
uniform float u_yaw;
uniform float u_pitch;
uniform float u_zoom;

mat2 rot(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }
float smin(float a, float b, float k) { float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0); return mix(b, a, h) - k * h * (1.0 - h); }
float sdTorus(vec3 p, vec2 t) { vec2 q = vec2(length(p.xz) - t.x, p.y); return length(q) - t.y; }
float sdOctahedron(vec3 p, float s) { p = abs(p); return (p.x + p.y + p.z - s) * 0.57735027; }
float sdRoundBox(vec3 p, vec3 b, float r) { vec3 q = abs(p) - b; return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0) - r; }

float mapScene(vec3 p) {
  int form = int(floor(u_form + 0.5));
  if (form == 0) {
    vec3 q = p;
    float a = atan(q.z, q.x);
    vec2 ring = rot(a * 1.5 + uTime * 0.35) * vec2(length(q.xz) - 0.68, q.y);
    float d1 = length(ring - vec2(0.16, 0.0)) - 0.135;
    float d2 = length(ring + vec2(0.16, 0.0)) - 0.135;
    return smin(min(d1, d2), sdTorus(q.xzy, vec2(0.32, 0.085)), 0.14);
  } else if (form == 1) {
    vec3 q = vec3(p.x, p.y * 0.72, p.z);
    float crystal = max(sdOctahedron(q, 0.88), abs(p.y) - 0.82);
    float halo = sdTorus(p + vec3(0.0, 0.08 * sin(uTime * 1.4), 0.0), vec2(0.95, 0.03));
    return min(crystal, halo);
  } else if (form == 2) {
    float body = sdRoundBox(p, vec3(0.54, 0.66, 0.24), 0.18);
    float lens = length(p - vec3(0.0, 0.18, 0.34)) - 0.22;
    float dial = sdTorus((p - vec3(0.0, -0.26, 0.36)).xzy, vec2(0.16, 0.032));
    return smin(min(body, dial), lens, 0.06);
  }
  float disp = 0.095 * sin(5.0 * p.x + uTime * 1.2) * cos(5.0 * p.y - uTime * 0.9) * sin(5.0 * p.z + uTime * 0.7);
  return length(p) - (0.76 + disp);
}

vec3 calcNormal(vec3 p) {
  vec2 e = vec2(0.0018, -0.0018);
  return normalize(e.xyy * mapScene(p + e.xyy) + e.yyx * mapScene(p + e.yyx) + e.yxy * mapScene(p + e.yxy) + e.xxx * mapScene(p + e.xxx));
}

void main() {
  vec2 res = max(uSize, vec2(1.0));
  vec2 uv = (vUv - 0.5) * (res / min(res.x, res.y));
  int preset = int(floor(u_lighting + 0.5));
  vec3 bgTop = preset == 1 ? vec3(0.04, 0.03, 0.09) : preset == 2 ? vec3(0.12, 0.075, 0.055) : preset == 3 ? vec3(0.03, 0.035, 0.042) : vec3(0.055, 0.075, 0.115);
  vec3 bgBot = preset == 2 ? vec3(0.035, 0.022, 0.025) : vec3(0.015, 0.02, 0.035);
  vec3 keyColor = preset == 2 ? vec3(1.0, 0.82, 0.62) : vec3(0.98, 0.96, 0.94);
  vec3 rimColor = preset == 1 ? u_accentColor * 1.45 : u_accentColor;

  float radial = smoothstep(1.15, 0.0, length(uv));
  vec3 col = mix(bgBot, bgTop, clamp(vUv.y * 0.75 + radial * 0.45, 0.0, 1.0)) + rimColor * 0.09 * exp(-3.4 * dot(uv, uv));

  float camDist = 2.65 / clamp(u_zoom, 0.65, 1.65);
  vec3 ro = vec3(0.0, 0.0, camDist);
  vec3 rd = normalize(vec3(uv, -1.65));
  ro.yz = rot(u_pitch) * ro.yz; rd.yz = rot(u_pitch) * rd.yz;
  ro.xz = rot(u_yaw) * ro.xz; rd.xz = rot(u_yaw) * rd.xz;

  float t = 0.0; bool hit = false;
  for (int i = 0; i < 84; i++) {
    float d = mapScene(ro + rd * t);
    if (d < 0.0012) { hit = true; break; }
    t += d * 0.85;
    if (t > 8.0) break;
  }
  if (hit) {
    vec3 p = ro + rd * t;
    vec3 n = calcNormal(p);
    vec3 v = normalize(-rd);
    vec3 l1 = normalize(vec3(0.65, 0.85, 0.55));
    vec3 l2 = normalize(vec3(-0.8, 0.25, -0.6));
    float rough = clamp(u_roughness, 0.05, 0.95);
    float shin = mix(160.0, 10.0, rough * rough);
    float spec1 = pow(max(dot(n, normalize(l1 + v)), 0.0), shin);
    float spec2 = pow(max(dot(n, normalize(l2 + v)), 0.0), shin * 0.65);
    float fresnel = pow(1.0 - max(dot(n, v), 0.0), 3.6);
    vec3 env = mix(bgBot * 1.4, bgTop * 2.1, 0.5 + 0.5 * reflect(-v, n).y);
    vec3 albedo = mix(u_baseColor, u_baseColor * 0.42, u_metallic);
    vec3 specTint = mix(vec3(1.0), u_baseColor, u_metallic);
    col = albedo * (0.14 + 0.82 * max(dot(n, l1), 0.0) * keyColor + 0.34 * max(dot(n, l2), 0.0) * rimColor)
        + specTint * (1.25 * spec1 * keyColor + 0.72 * spec2 * rimColor) * (1.0 - 0.5 * rough)
        + env * (0.18 + 0.68 * u_metallic) * (0.35 + 0.65 * fresnel)
        + rimColor * fresnel * (preset == 1 ? 0.95 : 0.58);
  }
  col = (col * (2.51 * col + 0.03)) / (col * (2.43 * col + 0.59) + 0.14);
  fragColor = vec4(pow(clamp(col, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
}
`;

const FORM_INDEX: Record<string, number> = { 'torus-knot': 0, 'crystal-prism': 1, 'product-pod': 2, 'sculpted-orb': 3 };
const LIGHTING_INDEX: Record<string, number> = { studio: 0, 'rim-neon': 1, 'golden-hour': 2, obsidian: 3 };
function hexToRgb(hex: unknown, fallback: [number, number, number]): [number, number, number] {
  if (typeof hex !== 'string') return fallback;
  const c = hex.trim().replace(/^#/, '');
  if (/^[0-9a-f]{3}$/i.test(c)) {
    return [parseInt(c[0]! + c[0]!, 16) / 255, parseInt(c[1]! + c[1]!, 16) / 255, parseInt(c[2]! + c[2]!, 16) / 255];
  }
  if (/^[0-9a-f]{6,8}$/i.test(c)) {
    return [parseInt(c.slice(0, 2), 16) / 255, parseInt(c.slice(2, 4), 16) / 255, parseInt(c.slice(4, 6), 16) / 255];
  }
  return fallback;
}

export default defineShaderEngine({
  schema,
  fragment: FRAGMENT_SHADER,
  uniforms(ctx) {
    const node = ctx.scene.nodes.find((n) => n.tag === 'Scene3D') ?? ctx.scene.nodes[0];
    const args = (node?.args ?? {}) as Record<string, unknown>;
    const spin = typeof args.spinSpeed === 'number' ? args.spinSpeed : 0.45;
    const elev = typeof args.elevation === 'number' ? args.elevation : 0.24;
    const ptr = ctx.ui?.pointer;
    const dragX = ptr?.pressed ? ((ptr.x ?? 0.5) - 0.5) * 4.2 : 0;
    const dragY = ptr?.pressed ? ((ptr.y ?? 0.5) - 0.5) * 1.4 : 0;
    return {
      u_form: FORM_INDEX[String(args.form ?? 'torus-knot')] ?? 0,
      u_lighting: LIGHTING_INDEX[String(args.lighting ?? 'studio')] ?? 0,
      u_accentColor: hexToRgb(args.accentColor, [0.22, 0.74, 0.97]),
      u_baseColor: hexToRgb(args.baseColor, [0.8, 0.84, 0.88]),
      u_metallic: typeof args.metallic === 'number' ? args.metallic : 0.82,
      u_roughness: typeof args.roughness === 'number' ? args.roughness : 0.22,
      u_yaw: ctx.time * spin + dragX,
      u_pitch: Math.max(-1.1, Math.min(1.1, elev + dragY)),
      u_zoom: typeof args.zoom === 'number' ? args.zoom : 1.0,
    };
  },
});
"##;

const SCENE_3D_SCENE_PC: &str = r##"target custom/scene-3d

public component StudioHero3D {
  prop form: string = "torus-knot"
  prop lighting: string = "studio"
  prop accentColor: color = #38bdf8
  prop baseColor: color = #cbd5e1
  prop metallic: number = 0.82
  prop roughness: number = 0.22
  prop spinSpeed: number = 0.45
  prop elevation: number = 0.24
  prop zoom: number = 1.0

  render Scene3D sculpture(
    form: form,
    lighting: lighting,
    accentColor: accentColor,
    baseColor: baseColor,
    metallic: metallic,
    roughness: roughness,
    spinSpeed: spinSpeed,
    elevation: elevation,
    zoom: zoom
  )
}
"##;

const LIQUID_GLASS_SCHEMA: &str = r##"{
  "id": "custom/liquid-glass",
  "label": "Liquid Glass Material",
  "description": "Refractive WebGL2 glass surface wrapper that wraps live HTML controls with liquid specular sheen, refraction, and optical rim light.",
  "runtime": "web-dom",
  "surface": "webgl2",
  "layer": "both",
  "mountable": true,
  "embedModes": ["layer", "wrapper"],
  "acceptsChildrenFrom": ["html"],
  "platforms": ["web"],
  "intentTags": ["glass", "liquid-glass", "frosted", "refraction", "specular", "crystal-ui", "shader-wrapper", "mixed-media"],
  "doodleSemantics": "Freehand strokes highlight where specular caustic shimmer should concentrate; motion arrows set sheen sweep direction.",
  "clarifiers": [
    {
      "id": "glass-finish",
      "when": "when glass tint or refraction mood is unspecified",
      "question": "Which glass finish fits best here?",
      "options": ["Clear arctic prism", "Warm smoked obsidian", "Iridescent opal sheen"]
    }
  ],
  "elements": [
    {
      "tag": "GlassPane",
      "description": "Refractive liquid glass surface container.",
      "children": "any",
      "args": [
        { "name": "tint", "label": "Glass Tint", "type": "color", "default": "#38bdf8", "group": "Optics" },
        { "name": "refraction", "label": "Refraction", "type": "number", "min": 0, "max": 1, "step": 0.02, "default": 0.55, "group": "Optics" },
        { "name": "frost", "label": "Frost", "type": "number", "min": 0, "max": 1, "step": 0.02, "default": 0.35, "group": "Optics" },
        { "name": "sheenSpeed", "label": "Sheen Speed", "type": "number", "min": 0, "max": 3, "step": 0.05, "default": 0.65, "group": "Motion" }
      ]
    }
  ]
}
"##;

const LIQUID_GLASS_ENGINE_TS: &str = r##"import { defineShaderEngine } from '@dotwork/code-runtime';
import schema from './schema.json';

const FRAG = `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 fragColor;
uniform float uTime;
uniform vec3 u_tint;
uniform float u_refraction;
uniform float u_frost;
uniform float u_sheenSpeed;
uniform vec2 u_pointer;

void main() {
  vec2 p = vUv - 0.5;
  float edge = smoothstep(0.32, 0.5, max(abs(p.x), abs(p.y)));
  float sweep = sin((vUv.x * 3.8 - vUv.y * 2.4) + uTime * u_sheenSpeed * 1.4) * 0.5 + 0.5;
  float pointerGlow = exp(-6.5 * dot(vUv - u_pointer, vUv - u_pointer));
  vec3 base = mix(vec3(0.05, 0.08, 0.14), u_tint * 0.42, 0.35 + 0.35 * u_frost);
  vec3 rim = mix(u_tint, vec3(1.0), 0.55) * (edge * (0.45 + 0.55 * u_refraction));
  vec3 caustic = u_tint * pow(sweep, 3.0) * (0.22 + 0.35 * u_refraction) + vec3(0.95, 0.98, 1.0) * pointerGlow * 0.28;
  vec3 col = base + rim + caustic;
  fragColor = vec4(col, clamp(0.45 + 0.35 * u_frost + 0.25 * edge, 0.0, 0.96));
}
`;

function hexRgb(hex: unknown): [number, number, number] {
  if (typeof hex !== 'string') return [0.22, 0.74, 0.97];
  const c = hex.trim().replace(/^#/, '');
  if (/^[0-9a-f]{6,8}$/i.test(c)) {
    return [parseInt(c.slice(0, 2), 16) / 255, parseInt(c.slice(2, 4), 16) / 255, parseInt(c.slice(4, 6), 16) / 255];
  }
  return [0.22, 0.74, 0.97];
}

export default defineShaderEngine({
  schema,
  fragment: FRAG,
  uniforms(ctx) {
    const node = ctx.scene.nodes[0];
    const args = (node?.args ?? {}) as Record<string, unknown>;
    return {
      u_tint: hexRgb(args.tint),
      u_refraction: typeof args.refraction === 'number' ? args.refraction : 0.55,
      u_frost: typeof args.frost === 'number' ? args.frost : 0.35,
      u_sheenSpeed: typeof args.sheenSpeed === 'number' ? args.sheenSpeed : 0.65,
      u_pointer: [ctx.ui?.pointer?.x ?? 0.5, 1.0 - (ctx.ui?.pointer?.y ?? 0.5)],
    };
  },
});
"##;

const LIQUID_GLASS_SCENE_PC: &str = r##"target custom/liquid-glass

public component LiquidGlassCard {
  prop tint: color = #38bdf8
  prop refraction: number = 0.55
  prop frost: number = 0.35
  prop sheenSpeed: number = 0.65

  render GlassPane surface(
    tint: tint,
    refraction: refraction,
    frost: frost,
    sheenSpeed: sheenSpeed
  )
}
"##;

/// Return all vetted built-in off-the-shelf engine bundles that can be provisioned on demand.
pub fn builtin_catalog_bundles() -> Vec<ProvisionedEngineBundle> {
    vec![
        ProvisionedEngineBundle {
            slug: "scene-3d".to_string(),
            target_id: "custom/scene-3d".to_string(),
            label: "Interactive 3D Studio".to_string(),
            schema_json: SCENE_3D_SCHEMA.to_string(),
            engine_ts: SCENE_3D_ENGINE_TS.to_string(),
            scene_pc: SCENE_3D_SCENE_PC.to_string(),
        },
        ProvisionedEngineBundle {
            slug: "liquid-glass".to_string(),
            target_id: "custom/liquid-glass".to_string(),
            label: "Liquid Glass Material".to_string(),
            schema_json: LIQUID_GLASS_SCHEMA.to_string(),
            engine_ts: LIQUID_GLASS_ENGINE_TS.to_string(),
            scene_pc: LIQUID_GLASS_SCENE_PC.to_string(),
        },
    ]
}

/// Resolve an off-the-shelf catalog template by target ID (`"custom/scene-3d"`) or slug (`"scene-3d"`).
pub fn resolve_catalog_bundle(id_or_slug: &str) -> Option<ProvisionedEngineBundle> {
    let needle = id_or_slug.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    builtin_catalog_bundles().into_iter().find(|b| {
        b.target_id.eq_ignore_ascii_case(&needle)
            || b.slug.eq_ignore_ascii_case(&needle)
            || format!("custom/{}", b.slug).eq_ignore_ascii_case(&needle)
    })
}

/// Build the compact, deduplicated Engine Catalog combining built-in synthesizers,
/// workspace-installed custom engines, and un-installed vetted off-the-shelf templates.
pub fn build_unified_engine_catalog(
    active_pipelines: &[EnginePipelineSpec],
) -> Vec<CatalogEngineEntry> {
    let mut out = Vec::new();
    let mut seen_targets = std::collections::BTreeSet::new();

    for spec in active_pipelines {
        seen_targets.insert(spec.target_id.clone());
        let slug = spec
            .target_id
            .rsplit('/')
            .next()
            .unwrap_or(&spec.target_id)
            .to_string();
        let source = if spec.kind == "builtin" {
            "builtin".to_string()
        } else {
            "installed".to_string()
        };
        out.push(CatalogEngineEntry {
            target_id: spec.target_id.clone(),
            slug,
            label: spec.label.clone(),
            summary: spec
                .description
                .clone()
                .unwrap_or_else(|| format!("{} rendering engine.", spec.label)),
            source,
            installed: true,
            platforms: if spec.platforms.is_empty() {
                vec!["web".to_string()]
            } else {
                spec.platforms.clone()
            },
            intent_tags: spec.intent_tags.clone(),
            doodle_semantics: spec.doodle_semantics.clone(),
            clarifiers: spec.clarifiers.clone(),
        });
    }

    for bundle in builtin_catalog_bundles() {
        if seen_targets.contains(&bundle.target_id) {
            continue;
        }
        let parsed = parse_custom_engine_pipeline(&bundle.schema_json);
        let (summary, platforms, intent_tags, doodle_semantics, clarifiers) = match parsed {
            Some(spec) => (
                spec.description
                    .unwrap_or_else(|| format!("{} off-the-shelf engine.", bundle.label)),
                spec.platforms,
                spec.intent_tags,
                spec.doodle_semantics,
                spec.clarifiers,
            ),
            None => (
                format!("{} off-the-shelf engine.", bundle.label),
                vec!["web".to_string()],
                Vec::new(),
                None,
                Vec::new(),
            ),
        };
        out.push(CatalogEngineEntry {
            target_id: bundle.target_id,
            slug: bundle.slug,
            label: bundle.label,
            summary,
            source: "catalog".to_string(),
            installed: false,
            platforms,
            intent_tags,
            doodle_semantics,
            clarifiers,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_includes_scene_3d_and_parses_craft_card() {
        let bundle = resolve_catalog_bundle("custom/scene-3d").expect("scene-3d bundle");
        assert_eq!(bundle.slug, "scene-3d");
        let spec = parse_custom_engine_pipeline(&bundle.schema_json).expect("valid pipeline spec");
        assert_eq!(spec.target_id, "custom/scene-3d");
        assert_eq!(spec.platforms, vec!["web"]);
        assert!(spec.intent_tags.iter().any(|t| t == "3d-model"));
        assert!(spec.doodle_semantics.is_some());
        assert_eq!(spec.clarifiers.len(), 1);
    }

    #[test]
    fn unified_catalog_deduplicates_installed_engines() {
        let installed = parse_custom_engine_pipeline(SCENE_3D_SCHEMA).expect("spec");
        let catalog = build_unified_engine_catalog(&[installed]);
        let scene3d_entries: Vec<_> = catalog
            .iter()
            .filter(|e| e.target_id == "custom/scene-3d")
            .collect();
        assert_eq!(scene3d_entries.len(), 1);
        assert!(scene3d_entries[0].installed);
        assert_eq!(scene3d_entries[0].source, "installed");
        assert!(catalog
            .iter()
            .any(|e| e.target_id == "custom/liquid-glass" && !e.installed));
    }
}
