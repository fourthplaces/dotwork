//! `WasmDotworkPlayer`: the canonical `.dotwork` player for the web (Phase 2). It is the same lean
//! core the Apple and Android SDKs wrap ([`dotwork_runtime::player::Player`]), so a web frame is
//! byte-for-byte a native one. That covers std140 params at each compiled shader's packed layout,
//! O(1) closed-form springs, per-pass `mm_per_px`, feedback instructions, and deterministic seeks and
//! offline frames. The legacy `WasmRenderPlayer` (`reader`) and its JSON wire are unchanged.
//!
//! **Loading.** `new WasmDotworkPlayer(bundleJson, optionsJson?)`, or `WasmDotworkPlayer.fromBytes`
//! for bytes. Both go through `Player::from_json_supporting` / `from_bytes_supporting`, with the
//! capabilities the host runs. By default those are all four web capabilities: `wgsl`,
//! `brushwork-gpu`, `brushwork-js` and `web-frame`. The player never runs a script: a `web-frame`
//! bundle is mounted by the host in a sandboxed frame, and `brushwork-js` passes are drawn by the
//! host's JS Brushwork engine, both from the canonical frame (`frameJson`). The static
//! `WasmDotworkPlayer.preflightJson` says, before loading, what a bundle needs, what's missing and
//! which poster to show instead.
//!
//! **Controls.** Params, roles, slots, scenes, layer states, cues, drivers, rolls, play/pause, calm,
//! the surface, the clock (`advance`) and deterministic seeks (`setTime`, `renderFrameAtJson`), as
//! the native player has them. Numbers and words cross as themselves; only structured values
//! cross as JSON.
//!
//! **The hot path.** No JSON crosses per frame, and nothing allocates per frame:
//! - `openFramePlan(ySign, offsetAlignment)` compiles the native frame plan, sizes the uniform
//!   arena, and returns its length. `framePlanJson()` describes it once: each pass's place in the
//!   arena, its size, format, colour space, feedback, inputs and packed layout.
//! - `evalFrame()` writes every pass's 48-byte frame record and packed params into the arena. It
//!   also fills the status table: per pass, [`STATUS_STRIDE`] `u32`s holding width, height, flags
//!   ([`PARAMS_DIRTY`], [`FEEDBACK`], [`FEEDBACK_CLEAR`], [`FEEDBACK_RESAMPLE`]) and warm-up frames.
//!   It returns how many passes' params changed.
//! - Both live in wasm linear memory, `WasmDotworkPlayer.memory()`, at `arenaPtr()` / `arenaLen()`
//!   (bytes; the start is 16-byte aligned) and `statusPtr()` / `statusLen()` (`u32`s). They stay
//!   at those addresses from `openFramePlan` until the next `openFramePlan` or `free()`.
//!
//!   Growing wasm memory detaches every view of the old `memory.buffer`, and any call may grow it.
//!   So before reading, check `view.buffer !== memory.buffer` and, if so, make a new view at the
//!   same pointer and length. Never keep a view past `openFramePlan` or `free()`.
//!
//! Every method has a plain-Rust twin on [`Artwork`] (`Result<_, String>`), which the native tests
//! call. wasm-bindgen's `JsError` can only be made inside a wasm runtime.

use dotwork_runtime::eval::value::{from_f64, number};
use dotwork_runtime::player::{
    BundleAsset, Capability, CueSource, DotworkBundle, InputSource, OnResize, ParamPacking, PassColorSpace, PassFormat,
    PassInput, PassLayout, Player, PlayerError, PlayerEvent, PlayerOptions, RollMode, SceneTransitionRequest,
    SlotInputValue, TimedEvent, FRAME_RECORD_BYTES,
};
use serde_json::{json, Value};

pub use bindings::WasmDotworkPlayer;

/// What the web runs by default: WGSL (WebGPU or WebGL2), the GPU and the JS Brushwork engines,
/// and a sandboxed frame for `web-frame` bundles.
pub const WEB_CAPABILITIES: &[Capability] =
    &[Capability::Wgsl, Capability::BrushworkGpu, Capability::BrushworkJs, Capability::WebFrame];

/// `u32`s per pass in the status table: width, height, flags, warm-up frames.
pub const STATUS_STRIDE: usize = 4;
/// Status flag: the pass's params bytes changed since its last frame (or this is its first frame).
pub const PARAMS_DIRTY: u32 = 1;
/// Status flag: the pass has feedback (its previous frame is bound as `prev`).
pub const FEEDBACK: u32 = 2;
/// Status flag: clear `prev` to transparent black before drawing.
pub const FEEDBACK_CLEAR: u32 = 4;
/// Status flag: resample `prev` to the pass's new size before drawing.
pub const FEEDBACK_RESAMPLE: u32 = 8;

/// The arena's first byte sits on this boundary in linear memory. A host may then view it as
/// `Float32Array` or `Uint32Array`, and every pass offset (a multiple of the device's offset
/// alignment, at least 16) stays aligned.
const ARENA_ALIGN: usize = 16;

fn message(e: PlayerError) -> String {
    e.message
}

fn parse_json(text: &str, what: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("{what} isn't JSON: {e}."))
}

/// `null` (the web's four), or a list of capability words. A word this build doesn't know is kept,
/// for a host that runs a newer capability.
fn read_capabilities(value: &Value) -> Result<Vec<Capability>, String> {
    let refused = || "capabilities is a list of words such as wgsl, brushwork-gpu, brushwork-js, web-frame.".to_owned();
    match value {
        Value::Null => Ok(WEB_CAPABILITIES.to_vec()),
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_str().filter(|word| !word.is_empty()).map(Capability::from).ok_or_else(refused))
            .collect(),
        _ => Err(refused()),
    }
}

/// `{capabilities?, sweetGuard?, maxScale?, historySecs?}`. Missing members take the player's
/// defaults, and `capabilities` the web's four. Any other key is refused.
fn read_options(text: Option<&str>) -> Result<(PlayerOptions, Vec<Capability>), String> {
    let mut options = PlayerOptions::default();
    let mut supported = WEB_CAPABILITIES.to_vec();
    let value = match text.map(str::trim).filter(|t| !t.is_empty()) {
        None => return Ok((options, supported)),
        Some(text) => parse_json(text, "options_json")?,
    };
    let object = match &value {
        Value::Null => return Ok((options, supported)),
        Value::Object(object) => object,
        _ => return Err("options_json is an object: {capabilities, sweetGuard, maxScale, historySecs}.".to_owned()),
    };
    for (key, v) in object {
        match key.as_str() {
            "capabilities" => supported = read_capabilities(v)?,
            "sweetGuard" => options.sweet_guard = v.as_bool().ok_or_else(|| "sweetGuard is true or false.".to_owned())?,
            "maxScale" => {
                options.max_scale = number(v)
                    .filter(|x| x.is_finite() && *x > 0.0)
                    .ok_or_else(|| "maxScale is a positive number of pixels per point.".to_owned())?;
            }
            "historySecs" => {
                options.history_secs = match v {
                    Value::Null => None,
                    other => Some(
                        number(other)
                            .filter(|x| x.is_finite() && *x >= 0.0)
                            .ok_or_else(|| "historySecs is a number of seconds, or null to keep every control.".to_owned())?,
                    ),
                };
            }
            other => {
                return Err(format!(
                    "options_json has no option {other:?}; it takes capabilities, sweetGuard, maxScale and historySecs."
                ))
            }
        }
    }
    Ok((options, supported))
}

fn words(list: &[Capability]) -> Vec<&str> {
    list.iter().map(Capability::as_str).collect()
}

/// An asset as a host fetches it, without its inline bytes (`inline` says whether the bundle
/// carries them).
fn poster_value(key: &str, asset: &BundleAsset) -> Value {
    json!({
        "key": key,
        "mimeType": asset.mime_type,
        "hash": asset.hash,
        "chunk": asset.chunk,
        "inline": asset.data_base64.is_some(),
        "bytes": asset.bytes,
    })
}

fn event_value(event: &PlayerEvent) -> Value {
    match event {
        PlayerEvent::Cue { id, source } => {
            let source = match source {
                CueSource::Host => "host",
                CueSource::Crossing => "crossing",
            };
            json!({ "kind": "cue", "id": id, "source": source })
        }
        PlayerEvent::Scene { id } => json!({ "kind": "scene", "id": id }),
    }
}

fn timed_value(timed: &TimedEvent) -> Value {
    let mut value = event_value(&timed.event);
    if let Some(o) = value.as_object_mut() {
        o.insert("secs".to_owned(), from_f64(timed.secs));
    }
    value
}

fn input_value(input: &PassInput) -> Value {
    let from = match &input.from {
        InputSource::Pass { pass, port } => json!({ "kind": "pass", "pass": pass, "port": port }),
        InputSource::Baked { pass, port } => json!({ "kind": "baked", "pass": pass, "port": port }),
        InputSource::Slot(slot) => json!({ "kind": "slot", "slot": slot }),
        InputSource::Feedback => json!({ "kind": "feedback" }),
    };
    json!({ "port": input.port, "textureSlot": input.texture_slot, "from": from })
}

/// Where the first byte of `buffer` that sits on [`ARENA_ALIGN`] is.
fn aligned_start(buffer: &[u8]) -> usize {
    let address = buffer.as_ptr() as usize;
    (ARENA_ALIGN - address % ARENA_ALIGN) % ARENA_ALIGN
}

/// The player behind `WasmDotworkPlayer`, with the uniform arena and status table its hot path
/// writes. Not `Clone`: a copy's arena would sit at another address and alignment.
#[derive(Debug)]
pub(crate) struct Artwork {
    player: Player,
    /// The arena plus `ARENA_ALIGN - 1` spare bytes, so its aligned start fits. Allocated once per
    /// `openFramePlan` and never resized, so its address holds until the next one.
    arena: Vec<u8>,
    arena_start: usize,
    arena_len: usize,
    /// [`STATUS_STRIDE`] `u32`s per pass, as the last `evalFrame` wrote them.
    status: Vec<u32>,
}

impl Artwork {
    fn new(player: Player) -> Self {
        Self { player, arena: Vec::new(), arena_start: 0, arena_len: 0, status: Vec::new() }
    }

    /// A `.dotwork` (or a `render-bundle/v2`) as JSON text.
    pub(crate) fn from_json(bundle_json: &str, options_json: Option<&str>) -> Result<Self, String> {
        let (options, supported) = read_options(options_json)?;
        Player::from_json_supporting(bundle_json, options, &supported).map(Self::new).map_err(message)
    }

    /// The same, as bytes. A ZIP container is refused: the host unpacks it.
    pub(crate) fn from_bytes(bytes: &[u8], options_json: Option<&str>) -> Result<Self, String> {
        let (options, supported) = read_options(options_json)?;
        Player::from_bytes_supporting(bytes, options, &supported).map(Self::new).map_err(message)
    }

    /// What a `.dotwork` needs, what of it a host with `capabilities_json` (the web's four when
    /// absent) lacks, and the poster to show instead:
    /// `{playable, required, declared, missing, poster: {key, mimeType, hash, chunk, inline, bytes} | null}`.
    pub(crate) fn preflight_json(bundle_json: &str, capabilities_json: Option<&str>) -> Result<String, String> {
        let supported = match capabilities_json.map(str::trim).filter(|t| !t.is_empty()) {
            None => WEB_CAPABILITIES.to_vec(),
            Some(text) => read_capabilities(&parse_json(text, "capabilities_json")?)?,
        };
        let bundle =
            DotworkBundle::from_json(bundle_json).map_err(|e| format!("The .dotwork bundle can't be read: {e}."))?;
        let preflight = Player::preflight(&bundle, &supported).map_err(message)?;
        Ok(json!({
            "playable": preflight.playable(),
            "required": words(&preflight.required.capabilities),
            "declared": preflight.required.declared,
            "missing": words(&preflight.missing),
            "poster": preflight.poster.map(|(key, asset)| poster_value(key, asset)),
        })
        .to_string())
    }

    // MARK: The bundle

    pub(crate) fn runtime_class(&self) -> String {
        self.player.runtime_class().to_owned()
    }

    pub(crate) fn skin_hash(&self) -> Option<String> {
        self.player.skin_hash().map(str::to_owned)
    }

    pub(crate) fn interface_json(&self) -> String {
        self.player.interface().to_value().to_string()
    }

    pub(crate) fn media_json(&self) -> String {
        Value::Array(self.player.media().iter().map(|asset| asset.to_value()).collect()).to_string()
    }

    pub(crate) fn poster_json(&self) -> String {
        self.player.poster().map_or(Value::Null, |(key, asset)| poster_value(key, asset)).to_string()
    }

    pub(crate) fn snapshot_json(&self) -> String {
        self.player.snapshot().to_string()
    }

    // MARK: Controls

    /// A public param's value as JSON. Returns the value applied, as JSON.
    pub(crate) fn set_param_json(&mut self, id: &str, value_json: &str) -> Result<String, String> {
        let value = parse_json(value_json, "value_json")?;
        self.player.set_param(id, value).map(|applied| applied.to_string()).map_err(message)
    }

    /// A number param. Returns the number applied.
    pub(crate) fn set_param_number(&mut self, id: &str, value: f64) -> Result<f64, String> {
        let applied = self.player.set_param(id, from_f64(value)).map_err(message)?;
        Ok(number(&applied).unwrap_or(f64::NAN))
    }

    pub(crate) fn clear_param(&mut self, id: &str) -> Result<(), String> {
        self.player.clear_param(id).map_err(message)
    }

    /// Returns the colour applied (`#rrggbb` or `#rrggbbaa`, lowercase).
    pub(crate) fn set_role(&mut self, role: &str, colour: &str) -> Result<String, String> {
        self.player.set_role(role, colour).map_err(message)
    }

    /// `{kind: text|asset|json|clear, ...}`.
    pub(crate) fn set_slot_json(&mut self, id: &str, input_json: &str) -> Result<(), String> {
        let input: SlotInputValue =
            serde_json::from_value(parse_json(input_json, "input_json")?).map_err(|e| format!("{id}: {e}."))?;
        self.player.set_slot(id, &input).map_err(message)
    }

    /// With `{duration_secs, curve, mode}`, or the bundle's transition when absent or `null`.
    pub(crate) fn go_to_scene(&mut self, id: &str, transition_json: Option<&str>) -> Result<(), String> {
        let request = match transition_json.map(str::trim).filter(|t| !t.is_empty()) {
            None => None,
            Some(text) => match parse_json(text, "transition_json")? {
                Value::Null => None,
                value => Some(SceneTransitionRequest::from_value(&value)),
            },
        };
        self.player.go_to_scene(id, request.as_ref()).map_err(message)
    }

    pub(crate) fn active_scene(&self) -> Option<String> {
        self.player.active_scene().map(str::to_owned)
    }

    /// `{"layer": "state", ...}` (`default` names a module's default layer).
    pub(crate) fn set_states_json(&mut self, states_json: &str) -> Result<(), String> {
        let refused = || "states_json is an object of layer to state: {\"water\": \"calm\"}.".to_owned();
        let pairs: Vec<(String, String)> = match parse_json(states_json, "states_json")? {
            Value::Object(pins) => pins
                .iter()
                .map(|(layer, state)| state.as_str().map(|s| (layer.clone(), s.to_owned())))
                .collect::<Option<_>>()
                .ok_or_else(refused)?,
            _ => return Err(refused()),
        };
        let pins: Vec<(&str, &str)> = pairs.iter().map(|(l, s)| (l.as_str(), s.as_str())).collect();
        self.player.set_states(&pins).map_err(message)
    }

    /// Returns whether something changed.
    pub(crate) fn fire_cue(&mut self, id: &str) -> Result<bool, String> {
        self.player.fire_cue(id).map_err(message)
    }

    pub(crate) fn set_driver(&mut self, id: &str, value: f64) -> Result<(), String> {
        self.player.set_driver(id, value).map_err(message)
    }

    pub(crate) fn driver_value(&self, id: &str) -> Option<f64> {
        self.player.driver_value(id)
    }

    /// Roll from `seed` (the bundle's when absent) by `mode` (`sweet_only`, `explore15`,
    /// `full_range`; `sweet_only` when empty). Returns
    /// `[{node, rolled: [{param, value, exploredOutsideSweet}]}]`.
    pub(crate) fn roll_json(&mut self, seed: Option<&str>, mode: &str) -> Result<String, String> {
        let mode = match mode.trim() {
            "" => RollMode::SweetOnly,
            word => RollMode::parse(word)
                .ok_or_else(|| format!("A roll's mode is sweet_only, explore15 or full_range; {word:?} isn't one."))?,
        };
        let rolls: Vec<Value> = self
            .player
            .roll(seed, mode)
            .iter()
            .map(|r| {
                let rolled: Vec<Value> = r
                    .result
                    .rolled
                    .iter()
                    .map(|d| json!({ "param": d.id, "value": d.value, "exploredOutsideSweet": d.explored_outside_sweet }))
                    .collect();
                json!({ "node": r.node, "rolled": rolled })
            })
            .collect();
        Ok(Value::Array(rolls).to_string())
    }

    pub(crate) fn seed(&self) -> String {
        self.player.seed().to_owned()
    }

    /// What happened since the last call, oldest first: `[{kind: "cue", id, source: host|crossing} |
    /// {kind: "scene", id}]`.
    pub(crate) fn take_events_json(&mut self) -> String {
        Value::Array(self.player.take_events().iter().map(event_value).collect()).to_string()
    }

    // MARK: Clock, lifecycle, surface

    pub(crate) fn advance(&mut self, dt_secs: f64) {
        self.player.advance(dt_secs);
    }

    pub(crate) fn set_time(&mut self, secs: f64) {
        self.player.set_time(secs);
    }

    pub(crate) fn time(&self) -> f64 {
        self.player.time()
    }

    pub(crate) fn earliest_time(&self) -> f64 {
        self.player.earliest_time()
    }

    pub(crate) fn play(&mut self) {
        self.player.play();
    }

    pub(crate) fn pause(&mut self) {
        self.player.pause();
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.player.is_playing()
    }

    pub(crate) fn set_calm(&mut self, calm: bool) {
        self.player.set_calm(calm);
    }

    pub(crate) fn is_calm(&self) -> bool {
        self.player.is_calm()
    }

    pub(crate) fn set_surface(&mut self, width_pts: f64, height_pts: f64, scale: f64, mm_per_point: Option<f64>) {
        self.player.set_surface(width_pts, height_pts, scale, mm_per_point);
    }

    pub(crate) fn drawable_size(&self) -> [u32; 2] {
        let (w, h) = self.player.drawable_size();
        [w, h]
    }

    /// 0 (idle), 60 (ambient) or 120 (interactive).
    pub(crate) fn frame_rate(&self) -> u32 {
        self.player.frame_rate().hz()
    }

    // MARK: Canonical frames

    /// The whole frame at the player's clock (`RenderPlan`), for what the hot path doesn't draw: a
    /// host's JS Brushwork passes, a `web-frame` page, inspection. It allocates; `evalFrame`
    /// doesn't.
    pub(crate) fn frame_json(&mut self) -> String {
        self.player.frame().to_value().to_string()
    }

    /// The canonical frame at `secs`, made without changing the player (`renderFrameAt(t)`):
    /// `{secs, plan, events: [{secs, kind, ...}]}`.
    pub(crate) fn render_frame_at_json(&self, secs: f64) -> Result<String, String> {
        let at = self.player.render_frame_at(secs).map_err(message)?;
        let events: Vec<Value> = at.events.iter().map(timed_value).collect();
        Ok(json!({ "secs": from_f64(at.secs), "plan": at.plan.to_value(), "events": events }).to_string())
    }

    // MARK: The hot path

    /// Compile the native frame plan and size the arena and status table. `y_sign` is +1 for
    /// WebGL2 and -1 for WebGPU; `offset_alignment` is the device's uniform offset alignment
    /// (WebGPU's `minUniformBufferOffsetAlignment`, 256 by default). Returns the arena's length.
    pub(crate) fn open_frame_plan(&mut self, y_sign: f32, offset_alignment: usize) -> Result<usize, String> {
        let len = self.player.open_frame_plan(y_sign, offset_alignment).map_err(message)?;
        let passes = self.player.frame_plan().map_or(0, |plan| plan.layouts().count());
        self.arena = vec![0; len + ARENA_ALIGN - 1];
        self.arena_start = aligned_start(&self.arena);
        self.arena_len = len;
        self.status = vec![0; passes * STATUS_STRIDE];
        Ok(len)
    }

    /// The open plan, once: `{arenaLen, frameRecordBytes, status: {stride, paramsDirty, feedback,
    /// clear, resample}, passes: [{id, node, output, shader, packing, format, scale, colorSpace,
    /// feedback: {onResize, warmupFrames} | null, inputs: [{port, textureSlot, from}], frame:
    /// {offset, size}, params: {offset, size}, frameLayoutBytes, packedLayout}]}`, in drawing order.
    pub(crate) fn frame_plan_json(&self) -> Result<String, String> {
        let plan = self.player.frame_plan().ok_or_else(|| "The hot path isn't open: call openFramePlan first.".to_owned())?;
        let passes: Vec<Value> = plan.layouts().map(|layout| self.layout_value(layout)).collect();
        Ok(json!({
            "arenaLen": plan.arena_len(),
            "frameRecordBytes": FRAME_RECORD_BYTES,
            "status": {
                "stride": STATUS_STRIDE,
                "paramsDirty": PARAMS_DIRTY,
                "feedback": FEEDBACK,
                "clear": FEEDBACK_CLEAR,
                "resample": FEEDBACK_RESAMPLE,
            },
            "passes": passes,
        })
        .to_string())
    }

    fn layout_value(&self, layout: &PassLayout) -> Value {
        let spec = &layout.spec;
        // The plan packs by the pass's shader, else its node's module (see FramePlan::compile).
        let shader = spec.shader.clone().or_else(|| self.node_module(&spec.node));
        let packing = match spec.packing {
            ParamPacking::Std140 => "std140",
            ParamPacking::Float4PerDial => "float4_per_dial",
        };
        let format = match spec.format {
            PassFormat::Rgba8Unorm => "rgba8_unorm",
            PassFormat::Rgba16Float => "rgba16_float",
        };
        let color_space = match spec.color_space() {
            PassColorSpace::Srgb => "srgb",
            PassColorSpace::Linear => "linear",
        };
        let feedback = spec.feedback.map(|fb| {
            let on_resize = match fb.on_resize {
                OnResize::Clear => "clear",
                OnResize::Resample => "resample",
            };
            json!({ "onResize": on_resize, "warmupFrames": fb.warmup_frames })
        });
        let shader_ref = shader.as_deref();
        json!({
            "id": spec.id,
            "node": spec.node,
            "output": spec.output,
            "shader": shader_ref,
            "packing": packing,
            "format": format,
            "scale": spec.scale,
            "colorSpace": color_space,
            "feedback": feedback,
            "inputs": spec.inputs.iter().map(input_value).collect::<Vec<Value>>(),
            "frame": { "offset": layout.frame.start, "size": layout.frame.len() },
            "params": { "offset": layout.params.start, "size": layout.params.len() },
            "frameLayoutBytes": shader_ref.and_then(|key| self.player.frame_layout_bytes(key)),
            "packedLayout": shader_ref.and_then(|key| self.player.packed_layout(key)).map(|table| table.to_value()),
        })
    }

    fn node_module(&self, node: &str) -> Option<String> {
        let doc = match (self.player.dotwork(), self.player.published()) {
            (Some(bundle), _) => &bundle.skin.document,
            (None, Some(bundle)) => &bundle.document,
            (None, None) => return None,
        };
        doc.node(node).map(|n| n.module.clone())
    }

    /// Write the frame at the player's clock into the arena and the status table, with no heap
    /// allocation. Returns how many passes' params changed.
    pub(crate) fn eval_frame(&mut self) -> Result<u32, String> {
        let arena = &mut self.arena[self.arena_start..self.arena_start + self.arena_len];
        let write = self.player.eval_frame_into(arena).map_err(message)?;
        let mut dirty = 0;
        for (row, pass) in self.status.chunks_exact_mut(STATUS_STRIDE).zip(write.passes) {
            let mut flags = 0;
            if pass.params_dirty {
                flags |= PARAMS_DIRTY;
                dirty += 1;
            }
            let mut warmup = 0;
            if let Some(fb) = pass.feedback {
                flags |= FEEDBACK;
                if fb.clear {
                    flags |= FEEDBACK_CLEAR;
                }
                if fb.resample {
                    flags |= FEEDBACK_RESAMPLE;
                }
                warmup = fb.warmup_frames;
            }
            row.copy_from_slice(&[pass.pixels[0], pass.pixels[1], flags, warmup]);
        }
        Ok(dirty)
    }

    /// The arena's address in linear memory (16-byte aligned).
    pub(crate) fn arena_ptr(&self) -> usize {
        self.arena.as_ptr() as usize + self.arena_start
    }

    pub(crate) fn arena_len(&self) -> usize {
        self.arena_len
    }

    /// The status table's address in linear memory.
    pub(crate) fn status_ptr(&self) -> usize {
        self.status.as_ptr() as usize
    }

    /// The status table's length in `u32`s.
    pub(crate) fn status_len(&self) -> usize {
        self.status.len()
    }

    #[cfg(test)]
    fn arena(&self) -> &[u8] {
        &self.arena[self.arena_start..self.arena_start + self.arena_len]
    }
}

// MARK: - The JS class

// wasm-bindgen's generated glue is unsafe code; the player above is safe Rust. Plain `//` comments
// only on the exported items: a doc comment would add JSDoc to runtime_wasm.d.ts.
#[allow(unsafe_code)]
mod bindings {
    use wasm_bindgen::prelude::*;

    use super::Artwork;
    use crate::js_error;

    #[wasm_bindgen]
    pub struct WasmDotworkPlayer {
        inner: Artwork,
    }

    fn wrap(inner: Result<Artwork, String>) -> Result<WasmDotworkPlayer, JsError> {
        inner.map(|inner| WasmDotworkPlayer { inner }).map_err(js_error)
    }

    #[wasm_bindgen]
    impl WasmDotworkPlayer {
        // A .dotwork's JSON; options_json: {capabilities?, sweetGuard?, maxScale?, historySecs?}.
        #[wasm_bindgen(constructor)]
        pub fn new(bundle_json: &str, options_json: Option<String>) -> Result<WasmDotworkPlayer, JsError> {
            wrap(Artwork::from_json(bundle_json, options_json.as_deref()))
        }

        #[wasm_bindgen(js_name = fromBytes)]
        pub fn from_bytes(bytes: &[u8], options_json: Option<String>) -> Result<WasmDotworkPlayer, JsError> {
            wrap(Artwork::from_bytes(bytes, options_json.as_deref()))
        }

        #[wasm_bindgen(js_name = preflightJson)]
        pub fn preflight_json(bundle_json: &str, capabilities_json: Option<String>) -> Result<String, JsError> {
            Artwork::preflight_json(bundle_json, capabilities_json.as_deref()).map_err(js_error)
        }

        // The WebAssembly.Memory the arena and status table live in.
        pub fn memory() -> JsValue {
            wasm_bindgen::memory()
        }

        // The bundle.

        #[wasm_bindgen(js_name = runtimeClass)]
        pub fn runtime_class(&self) -> String {
            self.inner.runtime_class()
        }

        #[wasm_bindgen(js_name = skinHash)]
        pub fn skin_hash(&self) -> Option<String> {
            self.inner.skin_hash()
        }

        #[wasm_bindgen(js_name = interfaceJson)]
        pub fn interface_json(&self) -> String {
            self.inner.interface_json()
        }

        #[wasm_bindgen(js_name = mediaJson)]
        pub fn media_json(&self) -> String {
            self.inner.media_json()
        }

        #[wasm_bindgen(js_name = posterJson)]
        pub fn poster_json(&self) -> String {
            self.inner.poster_json()
        }

        #[wasm_bindgen(js_name = snapshotJson)]
        pub fn snapshot_json(&self) -> String {
            self.inner.snapshot_json()
        }

        // Controls.

        #[wasm_bindgen(js_name = setParamJson)]
        pub fn set_param_json(&mut self, id: &str, value_json: &str) -> Result<String, JsError> {
            self.inner.set_param_json(id, value_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setParamNumber)]
        pub fn set_param_number(&mut self, id: &str, value: f64) -> Result<f64, JsError> {
            self.inner.set_param_number(id, value).map_err(js_error)
        }

        #[wasm_bindgen(js_name = clearParam)]
        pub fn clear_param(&mut self, id: &str) -> Result<(), JsError> {
            self.inner.clear_param(id).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setRole)]
        pub fn set_role(&mut self, role: &str, colour: &str) -> Result<String, JsError> {
            self.inner.set_role(role, colour).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setSlotJson)]
        pub fn set_slot_json(&mut self, id: &str, input_json: &str) -> Result<(), JsError> {
            self.inner.set_slot_json(id, input_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = goToScene)]
        pub fn go_to_scene(&mut self, id: &str, transition_json: Option<String>) -> Result<(), JsError> {
            self.inner.go_to_scene(id, transition_json.as_deref()).map_err(js_error)
        }

        #[wasm_bindgen(js_name = activeScene)]
        pub fn active_scene(&self) -> Option<String> {
            self.inner.active_scene()
        }

        #[wasm_bindgen(js_name = setStatesJson)]
        pub fn set_states_json(&mut self, states_json: &str) -> Result<(), JsError> {
            self.inner.set_states_json(states_json).map_err(js_error)
        }

        #[wasm_bindgen(js_name = fireCue)]
        pub fn fire_cue(&mut self, id: &str) -> Result<bool, JsError> {
            self.inner.fire_cue(id).map_err(js_error)
        }

        #[wasm_bindgen(js_name = setDriver)]
        pub fn set_driver(&mut self, id: &str, value: f64) -> Result<(), JsError> {
            self.inner.set_driver(id, value).map_err(js_error)
        }

        #[wasm_bindgen(js_name = driverValue)]
        pub fn driver_value(&self, id: &str) -> Option<f64> {
            self.inner.driver_value(id)
        }

        #[wasm_bindgen(js_name = rollJson)]
        pub fn roll_json(&mut self, seed: Option<String>, mode: &str) -> Result<String, JsError> {
            self.inner.roll_json(seed.as_deref(), mode).map_err(js_error)
        }

        pub fn seed(&self) -> String {
            self.inner.seed()
        }

        #[wasm_bindgen(js_name = takeEventsJson)]
        pub fn take_events_json(&mut self) -> String {
            self.inner.take_events_json()
        }

        // Clock, lifecycle, surface.

        pub fn advance(&mut self, dt_secs: f64) {
            self.inner.advance(dt_secs);
        }

        #[wasm_bindgen(js_name = setTime)]
        pub fn set_time(&mut self, secs: f64) {
            self.inner.set_time(secs);
        }

        pub fn time(&self) -> f64 {
            self.inner.time()
        }

        #[wasm_bindgen(js_name = earliestTime)]
        pub fn earliest_time(&self) -> f64 {
            self.inner.earliest_time()
        }

        pub fn play(&mut self) {
            self.inner.play();
        }

        pub fn pause(&mut self) {
            self.inner.pause();
        }

        #[wasm_bindgen(js_name = isPlaying)]
        pub fn is_playing(&self) -> bool {
            self.inner.is_playing()
        }

        #[wasm_bindgen(js_name = setCalm)]
        pub fn set_calm(&mut self, calm: bool) {
            self.inner.set_calm(calm);
        }

        #[wasm_bindgen(js_name = isCalm)]
        pub fn is_calm(&self) -> bool {
            self.inner.is_calm()
        }

        #[wasm_bindgen(js_name = setSurface)]
        pub fn set_surface(&mut self, width_pts: f64, height_pts: f64, scale: f64, mm_per_point: Option<f64>) {
            self.inner.set_surface(width_pts, height_pts, scale, mm_per_point);
        }

        #[wasm_bindgen(js_name = drawableSize)]
        pub fn drawable_size(&self) -> Vec<u32> {
            self.inner.drawable_size().to_vec()
        }

        #[wasm_bindgen(js_name = frameRate)]
        pub fn frame_rate(&self) -> u32 {
            self.inner.frame_rate()
        }

        // Canonical frames.

        #[wasm_bindgen(js_name = frameJson)]
        pub fn frame_json(&mut self) -> String {
            self.inner.frame_json()
        }

        #[wasm_bindgen(js_name = renderFrameAtJson)]
        pub fn render_frame_at_json(&self, secs: f64) -> Result<String, JsError> {
            self.inner.render_frame_at_json(secs).map_err(js_error)
        }

        // The hot path.

        #[wasm_bindgen(js_name = openFramePlan)]
        pub fn open_frame_plan(&mut self, y_sign: f32, offset_alignment: usize) -> Result<usize, JsError> {
            self.inner.open_frame_plan(y_sign, offset_alignment).map_err(js_error)
        }

        #[wasm_bindgen(js_name = framePlanJson)]
        pub fn frame_plan_json(&self) -> Result<String, JsError> {
            self.inner.frame_plan_json().map_err(js_error)
        }

        #[wasm_bindgen(js_name = evalFrame)]
        pub fn eval_frame(&mut self) -> Result<u32, JsError> {
            self.inner.eval_frame().map_err(js_error)
        }

        #[wasm_bindgen(js_name = arenaPtr)]
        pub fn arena_ptr(&self) -> usize {
            self.inner.arena_ptr()
        }

        #[wasm_bindgen(js_name = arenaLen)]
        pub fn arena_len(&self) -> usize {
            self.inner.arena_len()
        }

        #[wasm_bindgen(js_name = statusPtr)]
        pub fn status_ptr(&self) -> usize {
            self.inner.status_ptr()
        }

        #[wasm_bindgen(js_name = statusLen)]
        pub fn status_len(&self) -> usize {
            self.inner.status_len()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotwork_runtime::player::FrameRecord;

    const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");

    fn manifest(id: &str) -> Value {
        let path = format!("{MODULES}/{id}/module.json");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// Harbor: a `prepare` ml pass, then two live wgsl passes. `sim` (currents) is half scale,
    /// `rgba16_float`, with feedback that resamples on a resize and 30 warm-up frames. `paint`
    /// (tide) samples the `photo` slot, the cutout's baked output and `sim`'s field. With no
    /// compiled shaders, each pass packs by its module's reflection.
    fn harbor() -> Value {
        json!({
            "format": "dotwork.bundle",
            "version": 1,
            "runtimeClass": "sandboxed-gpu",
            "skinHash": "harbor",
            "skin": {
                "document": {
                    "schema": "render-document/v2",
                    "id": "harbor",
                    "nodes": [
                        {"id": "sim", "module": "currents-wgsl", "preset": "cyan-wake"},
                        {"id": "paint", "module": "tide-wgsl", "params": {"bands": 10}}
                    ],
                    "edges": [{"from": {"node": "sim", "port": "out"}, "to": {"node": "paint", "port": "in"}}],
                    "output": {"node": "paint", "port": "out"},
                    "interface": {
                        "params": [{"id": "bands", "target": {"node": "paint", "param": "bands"}}],
                        "roles": [{"role": "accent", "targets": [{"node": "paint", "param": "top"}]}],
                        "cues": [{"id": "lift"}],
                        "drivers": [{"id": "progress", "kind": "scalar"}]
                    },
                    "scenes": [{"id": "dusk", "label": "Dusk", "body": {"kind": "overrides", "params": {"sim": {"tilt": 70}}}}],
                    "cues": [{"id": "lift", "action": {"action": "trigger_input", "node": "paint", "input": "tap"}}],
                    "drivers": [{"id": "wobble-follows-progress", "driver": "progress", "kind": "scalar",
                                 "target": {"node": "paint", "param": "wobble"}, "input_range": [0, 1], "output_range": [0.2, 0.8]}]
                },
                "modules": {"currents-wgsl": manifest("currents-wgsl"), "tide-wgsl": manifest("tide-wgsl")},
                "slots": [],
                "stages": [],
                "recipe": {
                    "format": "dotwork.skin", "version": 1, "id": "harbor", "name": "Harbor",
                    "slots": [{"id": "photo", "kind": "image"}],
                    "passes": [
                        {"id": "cutout", "stage": "prepare", "kind": "ml", "op": "foreground-cutout"},
                        {"id": "paint", "kind": "wgsl", "entry": "paint.wgsl", "output": {"id": "out", "format": "rgba8_unorm", "scale": 1.0}},
                        {"id": "sim", "kind": "wgsl", "entry": "sim.wgsl", "output": {"id": "field", "format": "rgba16_float", "scale": 0.5},
                         "feedback": true, "onResize": "resample", "warmupFrames": 30}
                    ],
                    "edges": [
                        {"from": "photo", "to": "cutout.image"},
                        {"from": "photo", "to": "paint.image"},
                        {"from": "cutout.out", "to": "paint.mask"},
                        {"from": "sim.field", "to": "paint.field"}
                    ],
                    "output": "paint.out"
                }
            },
            "baked": {
                "assets": {"poster": {"mimeType": "image/webp", "hash": "poster-hash", "chunk": "poster.webp"}},
                "poster": "poster"
            }
        })
    }

    fn artwork(bundle: &Value) -> Artwork {
        Artwork::from_json(&bundle.to_string(), None).expect("the web plays it")
    }

    fn parse(text: &str) -> Value {
        serde_json::from_str(text).expect("JSON")
    }

    fn row(a: &Artwork, pass: usize) -> [u32; STATUS_STRIDE] {
        let mut out = [0; STATUS_STRIDE];
        out.copy_from_slice(&a.status[pass * STATUS_STRIDE..(pass + 1) * STATUS_STRIDE]);
        out
    }

    fn record(a: &Artwork, plan: &Value, pass: usize) -> FrameRecord {
        let offset = plan["passes"][pass]["frame"]["offset"].as_u64().expect("offset") as usize;
        let bytes: &[u8; FRAME_RECORD_BYTES] = a.arena()[offset..offset + FRAME_RECORD_BYTES].try_into().expect("48 bytes");
        FrameRecord::from_bytes(bytes)
    }

    #[test]
    fn the_hot_path_lays_out_and_writes_the_native_frame() {
        let mut a = artwork(&harbor());
        assert!(a.eval_frame().is_err(), "no frame before the plan is open");
        assert!(a.frame_plan_json().is_err());
        assert!(a.open_frame_plan(0.5, 256).is_err(), "y_sign is +1 or -1");
        assert!(a.open_frame_plan(-1.0, 8).is_err(), "an alignment of at least 16");

        a.set_surface(390.0, 844.0, 2.0, Some(0.2));
        let len = a.open_frame_plan(-1.0, 256).expect("the plan opens");
        assert_eq!((a.arena_len(), a.status_len()), (len, 2 * STATUS_STRIDE));
        assert_eq!(a.arena_ptr() % ARENA_ALIGN, 0, "the arena starts 16-byte aligned");
        assert_eq!(a.status_ptr() % 4, 0);

        let plan = parse(&a.frame_plan_json().expect("open"));
        assert_eq!(plan["arenaLen"], json!(len));
        assert_eq!(plan["frameRecordBytes"], json!(48));
        assert_eq!(plan["status"], json!({"stride": 4, "paramsDirty": 1, "feedback": 2, "clear": 4, "resample": 8}));
        let ids: Vec<&str> = plan["passes"].as_array().expect("passes").iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["sim", "paint"], "drawing order: paint samples sim");
        let sim = &plan["passes"][0];
        assert_eq!((sim["format"].clone(), sim["colorSpace"].clone(), sim["scale"].clone()), (json!("rgba16_float"), json!("linear"), json!(0.5)));
        assert_eq!(sim["feedback"], json!({"onResize": "resample", "warmupFrames": 30}));
        assert_eq!(sim["shader"], json!("currents-wgsl"), "no compiled shader: the node's module packs it");
        assert_eq!(sim["inputs"], json!([{"port": "prev", "textureSlot": null, "from": {"kind": "feedback"}}]));
        let paint = &plan["passes"][1];
        assert_eq!(paint["packing"], json!("std140"));
        assert_eq!(paint["feedback"], Value::Null);
        let froms: Vec<Value> = paint["inputs"].as_array().unwrap().iter().map(|i| i["from"].clone()).collect();
        assert_eq!(froms, [
            json!({"kind": "slot", "slot": "photo"}),
            json!({"kind": "baked", "pass": "cutout", "port": "out"}),
            json!({"kind": "pass", "pass": 0, "port": "field"}),
        ]);
        for pass in plan["passes"].as_array().unwrap() {
            assert_eq!(pass["frame"]["size"], json!(48));
            assert_eq!(pass["frame"]["offset"].as_u64().unwrap() % 256, 0);
            assert_eq!(pass["params"]["offset"].as_u64().unwrap() % 256, 0);
        }

        // The first frame: every pass's params, and the feedback pass starts from clear.
        assert_eq!(a.eval_frame(), Ok(2));
        assert_eq!(row(&a, 0), [390, 844, PARAMS_DIRTY | FEEDBACK | FEEDBACK_CLEAR, 30]);
        assert_eq!(row(&a, 1), [780, 1688, PARAMS_DIRTY, 0]);
        let (sim, paint) = (record(&a, &plan, 0), record(&a, &plan, 1));
        assert_eq!((sim.resolution, paint.resolution), ([390.0, 844.0], [780.0, 1688.0]));
        assert!((sim.mm_per_px - 0.2).abs() < 1e-6 && (paint.mm_per_px - 0.1).abs() < 1e-6, "mm_per_px per pass scale");
        assert_eq!((sim.y_sign, sim.frame_index), (-1.0, 0));

        // Nothing changed: no params to upload, and feedback keeps its last frame.
        assert_eq!(a.eval_frame(), Ok(0));
        assert_eq!(row(&a, 0), [390, 844, FEEDBACK, 30]);
        assert_eq!(record(&a, &plan, 0).frame_index, 1);

        // A param marks only its pass; a resize resamples the feedback pass.
        assert_eq!(a.set_param_number("bands", 12.0), Ok(12.0));
        assert_eq!(a.eval_frame(), Ok(1));
        assert_eq!(row(&a, 1)[2] & PARAMS_DIRTY, PARAMS_DIRTY);
        a.set_surface(400.0, 844.0, 2.0, Some(0.2));
        a.eval_frame().expect("a frame");
        assert_eq!(row(&a, 0), [400, 844, FEEDBACK | FEEDBACK_RESAMPLE, 30]);
        // A seek is a cut: feedback starts from clear.
        a.set_time(0.5);
        a.eval_frame().expect("a frame");
        assert_eq!(row(&a, 0)[2] & FEEDBACK_CLEAR, FEEDBACK_CLEAR);
    }

    #[test]
    fn web_frames_are_the_native_cores_bytes() {
        let text = harbor().to_string();
        let mut a = artwork(&harbor());
        let mut native = Player::from_json_supporting(&text, PlayerOptions::default(), WEB_CAPABILITIES).expect("native");
        let len = a.open_frame_plan(-1.0, 256).expect("open");
        assert_eq!(native.open_frame_plan(-1.0, 256), Ok(len));
        let mut arena = vec![0u8; len];
        a.set_surface(390.0, 844.0, 2.0, Some(0.2));
        native.set_surface(390.0, 844.0, 2.0, Some(0.2));
        a.set_driver("progress", 0.8).expect("driver");
        native.set_driver("progress", 0.8).expect("driver");
        a.advance(0.25);
        native.advance(0.25);
        a.go_to_scene("dusk", None).expect("scene");
        native.go_to_scene("dusk", None).expect("scene");
        for _ in 0..3 {
            a.advance(0.1);
            native.advance(0.1);
            a.eval_frame().expect("web frame");
            native.eval_frame_into(&mut arena).expect("native frame");
            assert_eq!(a.arena(), arena.as_slice(), "the same frame records and std140 params, byte for byte");
        }
    }

    #[test]
    fn seeks_and_offline_frames_are_deterministic() {
        let controls = |a: &mut Artwork| {
            a.set_surface(320.0, 240.0, 2.0, None);
            a.open_frame_plan(1.0, 256).expect("open");
            a.set_driver("progress", 0.8).expect("driver");
            a.advance(0.25);
            a.go_to_scene("dusk", None).expect("scene");
        };
        let (mut stepped, mut seeked) = (artwork(&harbor()), artwork(&harbor()));
        controls(&mut stepped);
        controls(&mut seeked);
        for _ in 0..3 {
            stepped.advance(0.25);
        }
        for _ in 0..8 {
            seeked.advance(0.25);
        }
        seeked.set_time(1.0);
        assert_eq!((stepped.time(), seeked.time()), (1.0, 1.0));
        stepped.eval_frame().expect("frame");
        seeked.eval_frame().expect("frame");
        assert_eq!(stepped.arena(), seeked.arena(), "the frame at a time is the same however the clock got there");

        let at = parse(&stepped.render_frame_at_json(1.0).expect("offline frame"));
        assert_eq!(at, parse(&seeked.render_frame_at_json(1.0).expect("offline frame")));
        assert_eq!(at["secs"], json!(1));
        assert!(at["events"].as_array().unwrap().iter().any(|e| e == &json!({"kind": "scene", "id": "dusk", "secs": 0.25})));
        assert!(stepped.render_frame_at_json(-1.0).is_err());
    }

    #[test]
    fn controls_and_state_cross_as_plain_values() {
        let mut a = artwork(&harbor());
        assert_eq!(a.runtime_class(), "sandboxed-gpu");
        assert_eq!(a.skin_hash().as_deref(), Some("harbor"));
        assert_eq!(parse(&a.interface_json())["params"][0]["id"], json!("bands"));
        assert_eq!(parse(&a.poster_json())["chunk"], json!("poster.webp"));
        assert!(parse(&a.media_json()).as_array().unwrap().iter().any(|m| m["uses"] == json!([{"use": "poster"}])));

        assert_eq!(parse(&a.set_param_json("bands", "11").expect("bands")), json!(11));
        assert!(a.set_param_json("bands", r#""loud""#).is_err());
        assert!(a.set_param_json("bands", "{").is_err());
        assert!(a.set_param_number("nope", 1.0).is_err());
        a.clear_param("bands").expect("clear");
        assert_eq!(a.set_role("accent", "#FF0000").as_deref(), Ok("#ff0000"));
        assert!(a.set_role("accent", "red").is_err());
        assert!(a.set_slot_json("nope", r#"{"kind": "clear"}"#).is_err());

        a.go_to_scene("dusk", Some(r#"{"mode": "cut"}"#)).expect("scene");
        assert_eq!(a.active_scene().as_deref(), Some("dusk"));
        assert!(a.go_to_scene("nowhere", None).is_err());
        assert!(a.go_to_scene("dusk", Some("{")).is_err());
        a.set_states_json(r#"{"water": "calm"}"#).expect("states");
        assert!(a.set_states_json(r#"{"water": 1}"#).is_err());
        assert!(a.fire_cue("lift").is_ok());
        a.set_driver("progress", 0.5).expect("driver");
        assert_eq!(a.driver_value("progress"), Some(0.5));
        assert!(a.set_driver("aspect", 1.0).is_err(), "the surface sets aspect");

        let events = parse(&a.take_events_json());
        assert!(events.as_array().unwrap().contains(&json!({"kind": "scene", "id": "dusk"})), "{events}");
        assert!(events.as_array().unwrap().contains(&json!({"kind": "cue", "id": "lift", "source": "host"})), "{events}");
        assert_eq!(a.take_events_json(), "[]");

        let rolled = parse(&a.roll_json(Some("press1"), "sweet_only").expect("roll"));
        assert!(rolled.as_array().is_some_and(|nodes| !nodes.is_empty()), "{rolled}");
        assert_eq!(a.seed(), "press1");
        assert!(a.roll_json(None, "sideways").is_err());

        a.pause();
        a.set_calm(true);
        assert!(!a.is_playing() && a.is_calm());
        a.play();
        assert!(a.is_playing());
        a.advance(0.25);
        assert_eq!(a.time(), 0.25);
        assert_eq!(a.earliest_time(), 0.0);
        assert!(matches!(a.frame_rate(), 0 | 60 | 120));
        assert_eq!(parse(&a.frame_json())["passes"].as_array().map(Vec::len), Some(2));
        assert_eq!(parse(&a.snapshot_json())["scene"], json!("dusk"));
    }

    #[test]
    fn every_web_capability_plays_and_a_host_can_ask_for_fewer() {
        let mut painted = harbor();
        painted["capabilities"] = json!(["wgsl", "brushwork-js"]);
        painted["runtimeClass"] = json!("brushwork");
        painted["skin"]["recipe"]["passes"].as_array_mut().unwrap().push(json!({"id": "strokes", "kind": "brushwork"}));
        let text = painted.to_string();

        let preflight = parse(&Artwork::preflight_json(&text, None).expect("reads"));
        assert_eq!(preflight["playable"], json!(true));
        assert_eq!(preflight["required"], json!(["wgsl", "brushwork-js"]));
        let fewer = parse(&Artwork::preflight_json(&text, Some(r#"["wgsl"]"#)).expect("reads"));
        assert_eq!((fewer["playable"].clone(), fewer["missing"].clone()), (json!(false), json!(["brushwork-js"])));
        assert_eq!(fewer["poster"]["key"], json!("poster"));
        assert!(Artwork::preflight_json(&text, Some("\"wgsl\"")).is_err());

        // The web runs it: the canonical frame plays, and the hot path names the pass the host's
        // Brushwork engine draws.
        let mut a = Artwork::from_json(&text, None).expect("the web runs brushwork-js");
        assert_eq!(a.runtime_class(), "brushwork");
        let refused = a.open_frame_plan(-1.0, 256).expect_err("a brushwork pass");
        assert!(refused.contains("brushwork pass"), "{refused}");
        assert_eq!(parse(&a.frame_json())["passes"].as_array().map(Vec::len), Some(2));
        let narrow = Artwork::from_json(&text, Some(r#"{"capabilities": ["wgsl"]}"#)).expect_err("no brushwork-js");
        assert!(narrow.contains("brushwork-js"), "{narrow}");

        // A web-frame bundle plays here; the host mounts its page in a sandboxed frame.
        let mut framed = harbor();
        framed["runtimeClass"] = json!("web-frame");
        assert_eq!(artwork(&framed).runtime_class(), "web-frame");
        assert!(Artwork::from_bytes(framed.to_string().as_bytes(), None).is_ok());
        assert!(Artwork::from_bytes(b"PK\x03\x04zip", None).is_err(), "the host unpacks ZIP containers");
    }

    #[test]
    fn options_are_checked() {
        let text = harbor().to_string();
        let mut roomy = Artwork::from_json(&text, Some(r#"{"maxScale": 3, "sweetGuard": false, "historySecs": 2}"#)).expect("options");
        roomy.set_surface(100.0, 100.0, 3.0, None);
        assert_eq!(roomy.drawable_size(), [300, 300]);
        let mut capped = Artwork::from_json(&text, Some("null")).expect("defaults");
        capped.set_surface(100.0, 100.0, 3.0, None);
        assert_eq!(capped.drawable_size(), [200, 200], "the default holds the scale to 2");
        for bad in [r#"{"nope": 1}"#, r#"{"capabilities": "wgsl"}"#, r#"{"sweetGuard": "yes"}"#, r#"{"maxScale": 0}"#, "[]", "{"] {
            assert!(Artwork::from_json(&text, Some(bad)).is_err(), "{bad}");
        }
        assert!(Artwork::from_json("{", None).is_err());
    }
}
