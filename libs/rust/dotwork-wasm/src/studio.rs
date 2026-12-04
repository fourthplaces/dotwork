// `WasmRenderStudio`: the web designer's per-canvas studio session, the original pkg-studio class
// (libs/render-host/wasm/pkg-studio/runtime_wasm.d.ts):
//
//   constructor(studio_doc_json: string, modules_array_json: string);
//   registerCompiledShaderJson(module_id: string, shader_json: string): void;
//   registerBundledAssetJson(hash_str: string, asset_json: string, bind_slot?: string | null): void;
//   getDocumentJson(): string;
//   executeJson(actor: string, origin_json: string, command_json: string): string;
//   commandCatalogJson(): string;
//   invokeCommandJson(actor: string, origin_json: string, name: string, args_json: string): string;
//   evaluateLiveJson(viewport_json: string, clock_json: string): string;
//   exportBundleJson(): string;
//
// Every behaviour is dotwork_studio::render_document::RenderDocumentSession's; this file only
// crosses the wasm-bindgen boundary and uses the reader's shared `evaluate_wire` for live frames.
// Errors cross as JS exceptions. A command that can't apply is not an error but a `rejected`
// outcome.
//
// The exported items carry `//` comments only: a `///` comment would add JSDoc the original .d.ts
// doesn't have.
//
// The `#[wasm_bindgen]` expansion (`#[no_mangle]` exports, `unsafe fn` ABI conversions) is unsafe
// code; this module allows it so the crate can deny `unsafe_code` everywhere else.
#![allow(unsafe_code)]

use wasm_bindgen::prelude::*;

use crate::js_error;
use crate::reader::{parse_clock, parse_viewport, evaluate_wire, Drawn};
use dotwork_studio::RenderDocumentSession;

#[wasm_bindgen]
pub struct WasmRenderStudio {
    session: RenderDocumentSession,
    drawn: Drawn,
}

#[wasm_bindgen]
impl WasmRenderStudio {
    // A `StudioDocument` and a modules array (array of `ModuleManifest`).
    #[wasm_bindgen(constructor)]
    pub fn new(studio_doc_json: &str, modules_array_json: &str) -> Result<WasmRenderStudio, JsValue> {
        Self::from_json(studio_doc_json, modules_array_json).map_err(|e| JsValue::from_str(&e))
    }

    // Register a compiled shader for a module.
    #[wasm_bindgen(js_name = registerCompiledShaderJson)]
    pub fn register_compiled_shader_json(&mut self, module_id: &str, shader_json: &str) -> Result<(), JsError> {
        self.session.register_shader(module_id, shader_json).map_err(js_error)
    }

    // Register a bundled asset, optionally binding it to a slot.
    #[wasm_bindgen(js_name = registerBundledAssetJson)]
    pub fn register_bundled_asset_json(
        &mut self,
        hash_str: &str,
        asset_json: &str,
        bind_slot: Option<String>,
    ) -> Result<(), JsError> {
        self.session.register_asset(hash_str, asset_json, bind_slot.as_deref()).map_err(js_error)
    }

    // The current `StudioDocument` as JSON.
    #[wasm_bindgen(js_name = getDocumentJson)]
    pub fn get_document_json(&self) -> Result<String, JsError> {
        Ok(self.session.document_json())
    }

    // Execute a studio command. Returns `{outcome: {outcome, message?}, facts}`.
    #[wasm_bindgen(js_name = executeJson)]
    pub fn execute_json(&mut self, actor: &str, origin_json: &str, command_json: &str) -> Result<String, JsError> {
        self.session.execute(actor, origin_json, command_json).map_err(js_error)
    }

    // The command catalog as `{commands: [...]}`.
    #[wasm_bindgen(js_name = commandCatalogJson)]
    pub fn command_catalog_json(&self) -> Result<String, JsError> {
        Ok(self.session.command_catalog_json())
    }

    // Execute a named command with args.
    #[wasm_bindgen(js_name = invokeCommandJson)]
    pub fn invoke_command_json(
        &mut self,
        actor: &str,
        origin_json: &str,
        name: &str,
        args_json: &str,
    ) -> Result<String, JsError> {
        self.session.invoke_command(actor, origin_json, name, args_json).map_err(js_error)
    }

    // The frame at exactly this viewport and clock, in the original runtime's wire.
    #[wasm_bindgen(js_name = evaluateLiveJson)]
    pub fn evaluate_live_json(&mut self, viewport_json: &str, clock_json: &str) -> Result<String, JsError> {
        self.evaluate_live_text(viewport_json, clock_json).map_err(js_error)
    }

    // Build a `render-bundle/v2` from the current document, modules, shaders and assets.
    #[wasm_bindgen(js_name = exportBundleJson)]
    pub fn export_bundle_json(&self) -> Result<String, JsError> {
        self.session.export_bundle_json().map_err(js_error)
    }
}

// Rust-side methods (for native callers and tests).
impl WasmRenderStudio {
    pub fn from_json(studio_doc_json: &str, modules_array_json: &str) -> Result<Self, String> {
        RenderDocumentSession::from_json(studio_doc_json, modules_array_json)
            .map(|session| Self { session, drawn: Drawn::default() })
    }

    pub fn evaluate_live_text(&mut self, viewport_json: &str, clock_json: &str) -> Result<String, String> {
        let surface = parse_viewport(viewport_json)?;
        let clock = parse_clock(clock_json)?;
        self.session.set_clock(clock);
        let (runtime, document, modules) = self.session.eval_parts();
        let plan = evaluate_wire(
            runtime,
            document,
            modules,
            &clock,
            &surface,
            None,
            &mut self.drawn,
        );
        Ok(plan.to_string())
    }

    pub fn session(&self) -> &RenderDocumentSession {
        &self.session
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");
    const VIEWPORT: &str = r#"{"width": 640, "height": 400, "backing_scale": 2}"#;

    fn manifest_json(id: &str) -> String {
        let path = format!("{MODULES}/{id}/module.json");
        let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        crate::upgrade_legacy_module_json(&raw).unwrap_or_else(|_| panic!("upgrade {id}"))
    }

    fn build_default_doc(manifest: &Value) -> Value {
        // Minimal buildDefaultRenderDocument: one node "main", output to it, the manifest's presets
        // as scenes, its interface params/roles/slots/cues/drivers from the manifest.
        let id = manifest["id"].as_str().unwrap_or("mod");
        let presets = manifest.get("presets").and_then(Value::as_object);
        let first_preset = presets.and_then(|p| p.keys().next().cloned());

        let mut params = serde_json::Map::new();
        if let Some(preset_id) = &first_preset {
            if let Some(preset) = presets.and_then(|p| p.get(preset_id)).and_then(Value::as_object) {
                if let Some(vals) = preset.get("values").and_then(Value::as_object) {
                    params = vals.clone();
                }
            }
        }

        let mut scenes = Vec::new();
        if let Some(presets) = presets {
            for (pid, _) in presets {
                scenes.push(json!({
                    "id": pid,
                    "label": pid,
                    "body": { "kind": "overrides", "params": {} }
                }));
            }
        }

        // Build interface from manifest.
        let iface_params: Vec<Value> = manifest
            .get("params")
            .and_then(Value::as_array)
            .map(|params| {
                params
                    .iter()
                    .filter(|p| !p.get("hidden").and_then(Value::as_bool).unwrap_or(false))
                    .map(|p| {
                        json!({
                            "id": p["id"],
                            "label": p.get("label").cloned().unwrap_or(p["id"].clone()),
                            "target": { "node": "main", "param": p["id"] }
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let iface_cues: Vec<Value> = manifest
            .get("inputs")
            .and_then(Value::as_array)
            .map(|inputs| {
                inputs
                    .iter()
                    .filter(|i| {
                        i.get("kind").and_then(Value::as_str).unwrap_or("") == "trigger"
                            || i.get("type").and_then(Value::as_str).unwrap_or("") == "trigger"
                    })
                    .map(|i| json!({ "id": i["id"] }))
                    .collect()
            })
            .unwrap_or_default();

        let iface_drivers: Vec<Value> = manifest
            .get("inputs")
            .and_then(Value::as_array)
            .map(|inputs| {
                inputs
                    .iter()
                    .filter(|i| {
                        let kind = i.get("kind").and_then(Value::as_str).unwrap_or("");
                        kind == "number" || kind == "scalar"
                    })
                    .map(|i| json!({ "id": i["id"], "kind": "scalar" }))
                    .collect()
            })
            .unwrap_or_default();

        let iface_slots: Vec<Value> = manifest
            .get("inputs")
            .and_then(Value::as_array)
            .map(|inputs| {
                inputs
                    .iter()
                    .filter(|i| {
                        let kind = i.get("kind").and_then(Value::as_str).unwrap_or("");
                        kind == "text" || kind == "image" || kind == "mask"
                    })
                    .map(|i| {
                        let kind = i.get("kind").and_then(Value::as_str).unwrap_or("text");
                        json!({
                            "id": i["id"],
                            "kind": kind,
                            "target": { "node": "main", "port": i["id"] }
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        json!({
            "schema": "render-document/v2",
            "id": format!("doc-{id}"),
            "nodes": [{
                "id": "main",
                "module": id,
                "params": params,
                "preset": first_preset,
            }],
            "edges": [],
            "output": { "node": "main", "port": "out" },
            "interface": {
                "params": iface_params,
                "roles": [],
                "slots": iface_slots,
                "cues": iface_cues,
                "drivers": iface_drivers,
            },
            "scenes": scenes,
            "cues": [],
            "drivers": [],
        })
    }

    fn clock(t: f64, mode: &str) -> String {
        json!({
            "transition_secs": t,
            "cue_clock": { "mode": mode, "secs": t },
            "ambient_secs": t,
            "since_last_input_secs": t,
            "calm": false,
        })
        .to_string()
    }

    #[test]
    fn studio_constructs_evaluates_and_exports_for_tide_wgsl() {
        let manifest_text = manifest_json("tide-wgsl");
        let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
        let doc = build_default_doc(&manifest);
        let studio_doc = json!({
            "revision": 0,
            "published": doc,
            "locked_params": [],
        });

        let mut studio =
            WasmRenderStudio::from_json(&studio_doc.to_string(), &json!([manifest]).to_string()).expect("constructor");

        // evaluateLiveJson at clock 0 (paused).
        let plan_text = studio
            .evaluate_live_text(VIEWPORT, &clock(0.0, "paused"))
            .expect("evaluateLiveJson at t=0");
        let plan: Value = serde_json::from_str(&plan_text).unwrap();
        assert!(plan.get("passes").and_then(Value::as_array).is_some(), "plan has passes");
        assert!(plan.get("frame_uniforms").is_some(), "plan has frame_uniforms");

        // evaluateLiveJson at clock 0.5.
        let plan_text = studio
            .evaluate_live_text(VIEWPORT, &clock(0.5, "free_running"))
            .expect("evaluateLiveJson at t=0.5");
        let plan: Value = serde_json::from_str(&plan_text).unwrap();
        assert!(plan.get("passes").and_then(Value::as_array).is_some());

        // getDocumentJson.
        let doc_text = studio.session.document_json();
        let doc: Value = serde_json::from_str(&doc_text).unwrap();
        assert!(doc.get("published").is_some(), "document has published");
        assert!(doc.get("revision").is_some(), "document has revision");

        // commandCatalogJson.
        let catalog_text = studio.session.command_catalog_json();
        let catalog: Value = serde_json::from_str(&catalog_text).unwrap();
        assert!(catalog.get("commands").and_then(Value::as_array).is_some(), "catalog has commands");

        // exportBundleJson.
        let bundle_text = studio.session.export_bundle_json().expect("exportBundleJson");
        let bundle: Value = serde_json::from_str(&bundle_text).unwrap();
        assert_eq!(bundle.get("schema").and_then(Value::as_str), Some("render-bundle/v2"));
        assert!(bundle.get("document").is_some(), "bundle has document");
        assert!(bundle.get("modules").is_some(), "bundle has modules");
    }

    #[test]
    fn studio_executes_set_input_text() {
        let manifest_text = manifest_json("tide-wgsl");
        let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
        let doc = build_default_doc(&manifest);
        let studio_doc = json!({
            "revision": 0,
            "published": doc,
            "locked_params": [],
        });

        let mut studio =
            WasmRenderStudio::from_json(&studio_doc.to_string(), &json!([manifest]).to_string()).expect("constructor");

        let result = studio
            .session
            .execute("designer", "\"human\"", r#"{"cmd": "set_input", "slot": "headline", "value": {"kind": "text", "text": "Hello"}}"#)
            .expect("executeJson");
        let reply: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(reply["outcome"]["outcome"], json!("applied"));
    }
}
