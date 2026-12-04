//! RenderPlan: what a render document draws on one frame, with the wire shapes of
//! libs/render-host/src/runtime/types.ts (`RenderPlan`, `EvaluatedPass`, `PackedDials`,
//! `FrameUniforms`, `RenderPlanTransition`, dice ledger, schedule).
//!
//! A pass's values are layered, later winning: the module's defaults, the node's preset, the node's
//! own params, the active scene's overrides, a runtime overlay (a candidate preview), and drivers
//! (through their lag filters); then each node's [`StateRun`] applies the module's states on the cue
//! clock, and every value is clamped to its param.
//!
//! Going to a scene freezes what shows now as the transition's `from_passes` and blends to the
//! scene's live `to_passes` along the transition's curve. Interrupting a running transition starts
//! the new one from the blended values, and a spring keeps the motion's velocity: the old velocity is
//! projected onto the new direction (each param measured against its range), which is exact when the
//! new target lies on the line of the old motion (a reversal) and the closest match otherwise. Camera
//! yaw and pitch in `to_passes` are unwrapped against `from_passes` so any linear blend takes the
//! shorter arc.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use serde_json::{json, Map, Value};

use crate::curves::{Curve, Progress, DEFAULT_TRANSITION_SECS};
use crate::dials::{clamp, resolved, roll, roll_plan, RollMode, RollResult};
use crate::num::{clamp01, swift_max};
use crate::pack::{lt_dial, pack_wgsl_params_into, wgsl_params_layout, PackedDials, WgslLayout};
use crate::rng::Rng;
use crate::spec::{DialSpec, DialType, InputKind, Look, SpecError};
use crate::color::{MixSpace, Rgba};
use crate::state_machine::{mix, mix_camera, mix_in, wrap_degrees, LayerStatus};
use crate::state_run::StateRun;
use crate::value::{from_f64, get_array, get_bool, get_f64, get_object, get_str, number};

/// Why a runtime command couldn't be carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanError {
    pub message: String,
}

impl PlanError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlanError {}

// MARK: - Document

/// One node of the render graph.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphNode {
    pub id: String,
    pub module: String,
    pub label: Option<String>,
    pub params: Map<String, Value>,
    pub preset: Option<String>,
}

/// A scene: param overrides and pinned layer states, by node.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Scene {
    pub id: String,
    pub label: Option<String>,
    pub params: BTreeMap<String, Map<String, Value>>,
    /// `(layer, state)` pins by node. A layer written `default` means the module's default layer.
    pub states: BTreeMap<String, Vec<(String, String)>>,
}

/// Which way a driver must cross a cue's `at_progress` to fire it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Crossing {
    Forward,
    Backward,
    #[default]
    Both,
}

/// What a cue does.
#[derive(Clone, Debug, PartialEq)]
pub enum CueAction {
    TriggerInput { node: String, input: String },
    GoToScene { scene: String },
    SetInput { node: String, input: String, value: Value },
    /// An action this evaluator doesn't run, kept as written.
    Other(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub id: String,
    pub label: Option<String>,
    pub at_progress: Option<f64>,
    pub crossing: Crossing,
    pub action: CueAction,
}

/// A driver's lag filter: exponential approach, `attack_secs` rising and `release_secs` falling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lag {
    pub attack_secs: f64,
    pub release_secs: f64,
}

/// A driver (`scroll`, ...) bound to a node's param.
#[derive(Clone, Debug, PartialEq)]
pub struct DriverBinding {
    pub id: String,
    /// The driver whose value this follows.
    pub driver: String,
    pub node: String,
    pub param: String,
    /// The driver values that map onto `output_range`; values outside it are held to its ends.
    /// `[0, 1]` when the binding doesn't say.
    pub input_range: [f64; 2],
    pub output_range: [f64; 2],
    pub curve: Curve,
    pub lag: Option<Lag>,
    /// The param takes the driver's value as it is, with no range or curve: an [`ASPECT_DRIVER`]
    /// binding that gives no `input_range`. A ratio has no 0-1 domain to read it over (the default
    /// `[0, 1]` would hold every landscape ratio at 1), so the param gets the ratio itself, held only
    /// by its own `min` and `max` like any value.
    pub passthrough: bool,
}

impl DriverBinding {
    /// The param value for a driver value, before the lag filter.
    pub fn map(&self, x: f64) -> f64 {
        if self.passthrough {
            return x;
        }
        let [in0, in1] = self.input_range;
        let u = if in1 == in0 {
            if x >= in0 {
                1.0
            } else {
                0.0
            }
        } else {
            clamp01((x - in0) / (in1 - in0))
        };
        let [out0, out1] = self.output_range;
        out0 + (out1 - out0) * self.curve.eval(u)
    }

    fn settle_epsilon(&self) -> f64 {
        let span = (self.output_range[1] - self.output_range[0]).abs();
        if span > 0.0 && span.is_finite() {
            span * 1e-4
        } else {
            1e-9
        }
    }
}

/// A render document (render-document/v2), read once for evaluation. A StudioDocument
/// (`{revision, published, locked_params}`) reads as its published document with its revision and
/// locks.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RenderDocument {
    pub id: String,
    pub revision: u64,
    pub nodes: Vec<GraphNode>,
    /// `(from node, to node)`: `from` is drawn first.
    pub edges: Vec<(String, String)>,
    pub scenes: Vec<Scene>,
    pub cues: Vec<Cue>,
    pub drivers: Vec<DriverBinding>,
    /// `(node, param)` the designer locked: rolls leave them alone.
    pub locked: Vec<(String, String)>,
}

impl RenderDocument {
    pub fn from_value(value: &Value) -> Result<Self, SpecError> {
        let o = value.as_object().ok_or_else(|| SpecError::new("a render document must be an object"))?;
        if let Some(published) = o.get("published") {
            let mut doc = Self::from_value(published)?;
            doc.revision = o.get("revision").and_then(Value::as_u64).unwrap_or(doc.revision);
            doc.locked = get_array(o, "locked_params")
                .map(|refs| {
                    refs.iter()
                        .filter_map(Value::as_object)
                        .filter_map(|r| Some((get_str(r, "node")?.to_owned(), get_str(r, "param")?.to_owned())))
                        .collect()
                })
                .unwrap_or_default();
            return Ok(doc);
        }
        let nodes = get_array(o, "nodes")
            .map(|nodes| nodes.iter().enumerate().map(|(i, n)| read_node(n, i)).collect::<Result<Vec<_>, _>>())
            .transpose()?
            .unwrap_or_default();
        let edges = get_array(o, "edges")
            .map(|edges| edges.iter().filter_map(read_edge).collect())
            .unwrap_or_default();
        let scenes = get_array(o, "scenes")
            .map(|scenes| scenes.iter().filter_map(read_scene).collect())
            .unwrap_or_default();
        let cues = get_array(o, "cues").map(|cues| cues.iter().filter_map(read_cue).collect()).unwrap_or_default();
        let drivers = get_array(o, "drivers")
            .map(|drivers| drivers.iter().filter_map(read_driver).collect())
            .unwrap_or_default();
        Ok(Self {
            id: get_str(o, "id").unwrap_or("").to_owned(),
            revision: o.get("revision").and_then(Value::as_u64).unwrap_or(0),
            nodes,
            edges,
            scenes,
            cues,
            drivers,
            locked: Vec::new(),
        })
    }

    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    pub fn cue(&self, id: &str) -> Option<&Cue> {
        self.cues.iter().find(|c| c.id == id)
    }

    /// Node indices in drawing order: document order, moved so every edge's `from` comes first.
    /// Nodes in a cycle keep document order.
    pub fn node_order(&self) -> Vec<usize> {
        let n = self.nodes.len();
        let index: HashMap<&str, usize> = self.nodes.iter().enumerate().map(|(i, node)| (node.id.as_str(), i)).collect();
        let mut before = vec![0usize; n];
        let mut after: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (from, to) in &self.edges {
            if let (Some(&a), Some(&b)) = (index.get(from.as_str()), index.get(to.as_str())) {
                if a != b {
                    after[a].push(b);
                    before[b] += 1;
                }
            }
        }
        let mut done = vec![false; n];
        let mut order = Vec::with_capacity(n);
        while order.len() < n {
            let next = (0..n)
                .find(|&i| !done[i] && before[i] == 0)
                .or_else(|| (0..n).find(|&i| !done[i]));
            let Some(i) = next else {
                break;
            };
            done[i] = true;
            order.push(i);
            for &j in &after[i] {
                before[j] = before[j].saturating_sub(1);
            }
        }
        order
    }
}

fn read_node(value: &Value, index: usize) -> Result<GraphNode, SpecError> {
    let o = value
        .as_object()
        .ok_or_else(|| SpecError::new(format!("nodes[{index}]: a node must be an object")))?;
    let id = get_str(o, "id").ok_or_else(|| SpecError::new(format!("nodes[{index}]: no id")))?;
    let module = get_str(o, "module").ok_or_else(|| SpecError::new(format!("nodes[{index}] ({id}): no module")))?;
    Ok(GraphNode {
        id: id.to_owned(),
        module: module.to_owned(),
        label: get_str(o, "label").map(str::to_owned),
        params: get_object(o, "params").cloned().unwrap_or_default(),
        preset: get_str(o, "preset").map(str::to_owned),
    })
}

/// The node at one end of an edge: `"node"`, `{node}` or `{node, port}`.
fn edge_end(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => get_str(o, "node").map(str::to_owned),
        _ => None,
    }
}

fn read_edge(value: &Value) -> Option<(String, String)> {
    let o = value.as_object()?;
    Some((edge_end(o.get("from"))?, edge_end(o.get("to"))?))
}

fn read_scene(value: &Value) -> Option<Scene> {
    let o = value.as_object()?;
    let id = get_str(o, "id")?.to_owned();
    let body = get_object(o, "body").unwrap_or(o);
    let params = get_object(body, "params")
        .map(|p| {
            p.iter()
                .filter_map(|(node, values)| Some((node.clone(), values.as_object()?.clone())))
                .collect()
        })
        .unwrap_or_default();
    let states = get_object(body, "states")
        .map(|s| {
            s.iter()
                .filter_map(|(node, layers)| {
                    let pins: Vec<(String, String)> = layers
                        .as_object()?
                        .iter()
                        .filter_map(|(layer, state)| Some((layer.clone(), state.as_str()?.to_owned())))
                        .collect();
                    Some((node.clone(), pins))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Scene { id, label: get_str(o, "label").map(str::to_owned), params, states })
}

fn read_cue(value: &Value) -> Option<Cue> {
    let o = value.as_object()?;
    let id = get_str(o, "id")?.to_owned();
    let action = match o.get("action") {
        Some(Value::Object(a)) => match get_str(a, "action") {
            Some("trigger_input") => match (get_str(a, "node"), get_str(a, "input")) {
                (Some(node), Some(input)) => CueAction::TriggerInput { node: node.to_owned(), input: input.to_owned() },
                _ => CueAction::Other(Value::Object(a.clone())),
            },
            Some("go_to_scene") => match get_str(a, "scene").or_else(|| get_str(a, "scene_id")) {
                Some(scene) => CueAction::GoToScene { scene: scene.to_owned() },
                None => CueAction::Other(Value::Object(a.clone())),
            },
            Some("set_input") => match (get_str(a, "node"), get_str(a, "input"), a.get("value")) {
                (Some(node), Some(input), Some(value)) => {
                    CueAction::SetInput { node: node.to_owned(), input: input.to_owned(), value: value.clone() }
                }
                _ => CueAction::Other(Value::Object(a.clone())),
            },
            _ => CueAction::Other(Value::Object(a.clone())),
        },
        Some(other) => CueAction::Other(other.clone()),
        None => CueAction::Other(Value::Null),
    };
    Some(Cue {
        id,
        label: get_str(o, "label").map(str::to_owned),
        at_progress: get_f64(o, "at_progress"),
        crossing: match get_str(o, "crossing") {
            Some("forward") => Crossing::Forward,
            Some("backward") => Crossing::Backward,
            _ => Crossing::Both,
        },
        action,
    })
}

fn read_range(o: &Map<String, Value>, key: &str) -> Option<[f64; 2]> {
    let items = get_array(o, key)?;
    match items.as_slice() {
        [a, b, ..] => Some([number(a)?, number(b)?]),
        _ => None,
    }
}

fn read_driver(value: &Value) -> Option<DriverBinding> {
    let o = value.as_object()?;
    let id = get_str(o, "id")?.to_owned();
    let target = get_object(o, "target")?;
    let lag = get_object(o, "filter").and_then(|f| {
        (get_str(f, "filter") == Some("lag")).then(|| Lag {
            attack_secs: get_f64(f, "attack_secs").unwrap_or(0.0),
            release_secs: get_f64(f, "release_secs").unwrap_or(0.0),
        })
    });
    let driver = get_str(o, "driver").map_or_else(|| id.clone(), str::to_owned);
    let input_range = read_range(o, "input_range");
    Some(DriverBinding {
        node: get_str(target, "node")?.to_owned(),
        param: get_str(target, "param")?.to_owned(),
        passthrough: input_range.is_none() && driver == ASPECT_DRIVER,
        input_range: input_range.unwrap_or([0.0, 1.0]),
        output_range: read_range(o, "output_range").unwrap_or([0.0, 1.0]),
        curve: get_str(o, "curve").and_then(Curve::parse_transition).unwrap_or_default(),
        lag,
        driver,
        id,
    })
}

// MARK: - Modules

/// A module ready to evaluate: its manifest, its WGSL `Params` layout and its content fingerprint.
#[derive(Clone, Debug)]
pub struct Module {
    pub look: Look,
    pub layout: WgslLayout,
    /// FNV-1a of everything the evaluator reads from the module (see [`look_fingerprint`]).
    pub fingerprint: u64,
}

/// The modules a document's nodes name, by module id.
///
/// Hot reload: inserting a changed module under an id already in use replaces it, and every node
/// running that id notices on its next frame. A node keeps the fingerprint of the module its states
/// were started with; when the module under its id has a different fingerprint, the node's states
/// start over (cue clock 0) from the new module, and a scene transition in flight lands that node at
/// once, since values packed for the old layout can't be blended into the new one. Re-inserting
/// identical content keeps the fingerprint, so nothing restarts. Fingerprints depend only on content,
/// so this holds across `ModuleSet`s: a host may rebuild the whole set from re-read manifests.
#[derive(Clone, Debug, Default)]
pub struct ModuleSet {
    modules: HashMap<String, Module>,
}

/// A deterministic content fingerprint of a look: FNV-1a 64 over its `Debug` text, which writes
/// every field (maps in key order, floats as their shortest round-trip digits). It is an in-memory
/// identity only, never stored, so it need only be stable within one build.
pub fn look_fingerprint(look: &Look) -> u64 {
    use std::fmt::Write as _;
    struct Fnv(u64);
    impl fmt::Write for Fnv {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            for byte in s.bytes() {
                self.0 ^= u64::from(byte);
                self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
            }
            Ok(())
        }
    }
    let mut hash = Fnv(0xcbf2_9ce4_8422_2325);
    // Writing to Fnv never fails.
    let _ = write!(hash, "{look:?}");
    hash.0
}

impl ModuleSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or replace the module under `id`.
    pub fn insert(&mut self, id: impl Into<String>, look: Look) {
        let layout = wgsl_params_layout(&look.dials);
        let fingerprint = look_fingerprint(&look);
        self.modules.insert(id.into(), Module { look, layout, fingerprint });
    }

    /// Take a module out; nodes that use it stop drawing until it comes back.
    pub fn remove(&mut self, id: &str) -> Option<Module> {
        self.modules.remove(id)
    }

    /// The content fingerprint of the module under `id`.
    pub fn fingerprint(&self, id: &str) -> Option<u64> {
        self.modules.get(id).map(|m| m.fingerprint)
    }

    /// Read a render-module/v2 manifest and add it under its `id`, which is returned.
    pub fn insert_manifest(&mut self, manifest: &Value) -> Result<String, SpecError> {
        let look = Look::from_value(manifest)?;
        let id = look.id.clone().ok_or_else(|| SpecError::new("a module manifest needs an id"))?;
        self.insert(id.clone(), look);
        Ok(id)
    }

    pub fn get(&self, id: &str) -> Option<&Module> {
        self.modules.get(id)
    }
}

// MARK: - Clock and surface

/// Whether the cue clock runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CueClockMode {
    FreeRunning,
    #[default]
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct CueClock {
    pub mode: CueClockMode,
    pub secs: f64,
}

/// The host's clocks for one frame. `transition_secs` drives scene transitions and driver filters;
/// the cue clock drives module states (taps, loops).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct FrameClock {
    pub transition_secs: f64,
    pub cue_clock: CueClock,
    pub ambient_secs: f64,
    pub since_last_input_secs: f64,
    /// Reduced motion: transitions land at once and nothing animates on its own.
    pub calm: bool,
}

impl FrameClock {
    /// Every clock at `secs`, the cue clock running.
    pub fn running(secs: f64) -> Self {
        Self {
            transition_secs: secs,
            cue_clock: CueClock { mode: CueClockMode::FreeRunning, secs },
            ambient_secs: secs,
            since_last_input_secs: 0.0,
            calm: false,
        }
    }

    /// `{transition_secs, cue_clock: {mode, secs}, ambient_secs, since_last_input_secs, calm}`;
    /// missing members read as 0, paused and false.
    pub fn from_value(value: &Value) -> Self {
        let o = value.as_object();
        let f = |key: &str| o.and_then(|o| get_f64(o, key)).unwrap_or(0.0);
        let cue = o.and_then(|o| get_object(o, "cue_clock"));
        Self {
            transition_secs: f("transition_secs"),
            cue_clock: CueClock {
                mode: match cue.and_then(|c| get_str(c, "mode")) {
                    Some("free_running") => CueClockMode::FreeRunning,
                    _ => CueClockMode::Paused,
                },
                secs: cue.and_then(|c| get_f64(c, "secs")).unwrap_or(0.0),
            },
            ambient_secs: f("ambient_secs"),
            since_last_input_secs: f("since_last_input_secs"),
            calm: o.and_then(|o| get_bool(o, "calm")).unwrap_or(false),
        }
    }

    fn cue_running(&self) -> bool {
        self.cue_clock.mode == CueClockMode::FreeRunning
    }
}

/// The built-in continuous driver a surface sets (docs/export-and-player-api.md, section 7, case 5):
/// its aspect ratio, width / height (1 square, above 1 landscape, below 1 portrait), so a skin can
/// adapt its framing as a view resizes or rotates. Bindings and module number inputs take it like any
/// driver ([`LiveRuntime::follow_surface`]); the ratio itself is never squeezed into 0-1 (see
/// [`DriverBinding::passthrough`]). It describes the view, not progress through the piece, so it
/// fires no `at_progress` cues.
pub const ASPECT_DRIVER: &str = "aspect";

/// The surface a plan draws on: its size in points, backing pixels per point, and millimetres per
/// backing pixel when the host knows the display's physical size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub width: f64,
    pub height: f64,
    pub backing_scale: f64,
    pub mm_per_px: Option<f64>,
}

impl Default for Surface {
    fn default() -> Self {
        Self { width: 0.0, height: 0.0, backing_scale: 1.0, mm_per_px: None }
    }
}

impl Surface {
    /// The [`ASPECT_DRIVER`] value: width / height, from points, so the backing scale never changes
    /// it. `None` for a surface with no area (a side that is zero, negative or not a finite number),
    /// which has no ratio.
    pub fn aspect(&self) -> Option<f64> {
        let side = |x: f64| x.is_finite() && x > 0.0;
        (side(self.width) && side(self.height)).then_some(self.width / self.height).filter(|a| a.is_finite() && *a > 0.0)
    }

    /// The physical scale in millimetres per point: the same at any backing scale (a backing pixel
    /// covers `mm_per_px`, and there are `backing_scale` of them to a point).
    pub fn mm_per_point(&self) -> Option<f64> {
        self.mm_per_px.map(|mm| mm * self.backing_scale)
    }
}

// MARK: - Plan

/// A param's value with its kind (render-core's `ParamValue`).
#[derive(Clone, Debug, PartialEq)]
pub struct ParamValue {
    pub id: String,
    pub ty: DialType,
    pub value: Value,
}

impl ParamValue {
    pub fn to_value(&self) -> Value {
        json!({ "kind": self.ty.param_value_kind(), "value": self.value })
    }
}

/// One node evaluated for the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct EvaluatedPass {
    pub node_id: String,
    pub module_id: String,
    /// Every param of the module, in manifest order.
    pub values: Vec<ParamValue>,
    pub packed: PackedDials,
    pub layers: BTreeMap<String, LayerStatus>,
    pub resolved_slots: Map<String, Value>,
    pub needs_prepare: bool,
}

impl EvaluatedPass {
    pub fn value(&self, id: &str) -> Option<&Value> {
        self.values.iter().find(|p| p.id == id).map(|p| &p.value)
    }

    pub fn to_value(&self) -> Value {
        json!({
            "node_id": self.node_id,
            "module_id": self.module_id,
            "values": Value::Object(self.values.iter().map(|p| (p.id.clone(), p.to_value())).collect()),
            "packed": self.packed.to_value(),
            "layers": Value::Object(self.layers.iter().map(|(k, s)| (k.clone(), s.to_value())).collect()),
            "resolved_slots": self.resolved_slots,
            "needs_prepare": self.needs_prepare,
        })
    }
}

/// A scene transition in flight.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderPlanTransition {
    /// The scene it leaves (`""` when no scene was active).
    pub from_scene: String,
    pub to_scene: String,
    pub mode: String,
    /// Eased progress; a spring may overshoot past 1.
    pub progress: f64,
    /// Seconds past the nominal duration a spring carrying velocity needs to settle.
    pub settle_tail_secs: Option<f64>,
    pub from_passes: Vec<EvaluatedPass>,
    pub to_passes: Vec<EvaluatedPass>,
    /// d(progress)/d(seconds) now. Not on the wire.
    pub velocity: f64,
}

impl RenderPlanTransition {
    pub fn to_value(&self) -> Value {
        let mut out = json!({
            "from_scene": self.from_scene,
            "to_scene": self.to_scene,
            "mode": self.mode,
            "progress": from_f64(self.progress),
            "from_passes": self.from_passes.iter().map(EvaluatedPass::to_value).collect::<Vec<Value>>(),
            "to_passes": self.to_passes.iter().map(EvaluatedPass::to_value).collect::<Vec<Value>>(),
        });
        if let (Some(tail), Some(o)) = (self.settle_tail_secs, out.as_object_mut()) {
            o.insert("settle_tail_secs".to_owned(), from_f64(tail));
        }
        out
    }
}

/// One rolled param in the dice ledger.
#[derive(Clone, Debug, PartialEq)]
pub struct LedgerEntry {
    pub param: String,
    pub value: ParamValue,
    pub explored_outside_sweet: bool,
}

/// Whether the host should keep drawing frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Schedule {
    Idle,
    /// `scene_transition`, `state_transition`, `driver_filter` or `continuous`.
    Animate(String),
}

impl Schedule {
    pub fn to_value(&self) -> Value {
        match self {
            Self::Idle => json!({ "schedule": "idle" }),
            Self::Animate(reason) => json!({ "schedule": "animate", "reason": reason }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameUniforms {
    pub width: f64,
    pub height: f64,
    pub backing_scale: f64,
    pub mm_per_px: Option<f64>,
    pub transition_secs: f64,
    pub cue_secs: f64,
    pub cue_remaining_secs: Option<f64>,
    pub ambient_secs: f64,
    pub since_last_input_secs: f64,
    pub calm: bool,
}

impl FrameUniforms {
    pub fn to_value(&self) -> Value {
        json!({
            "width": from_f64(self.width),
            "height": from_f64(self.height),
            "backing_scale": from_f64(self.backing_scale),
            "mm_per_px": self.mm_per_px.map(from_f64),
            "transition_secs": from_f64(self.transition_secs),
            "cue_secs": from_f64(self.cue_secs),
            "cue_remaining_secs": self.cue_remaining_secs.map(from_f64),
            "ambient_secs": from_f64(self.ambient_secs),
            "since_last_input_secs": from_f64(self.since_last_input_secs),
            "calm": self.calm,
        })
    }
}

/// What a document draws on one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderPlan {
    pub document_revision: u64,
    pub frame_uniforms: FrameUniforms,
    pub active_scene: Option<String>,
    /// The passes to draw: the live passes, or during a transition the blend of `from_passes` and
    /// `to_passes`.
    pub passes: Vec<EvaluatedPass>,
    pub transition: Option<RenderPlanTransition>,
    /// The last roll, by node and param.
    pub dice_ledger: BTreeMap<String, BTreeMap<String, LedgerEntry>>,
    pub schedule: Schedule,
}

impl RenderPlan {
    pub fn pass(&self, node: &str) -> Option<&EvaluatedPass> {
        self.passes.iter().find(|p| p.node_id == node)
    }

    /// A pass's packed WGSL `Params` floats. Allocates nothing.
    pub fn packed_floats(&self, node: &str) -> Option<&[f32]> {
        self.pass(node).map(|p| p.packed.floats.as_slice())
    }

    /// Copy a pass's packed floats into a host buffer (a mapped uniform buffer), as
    /// [`LiveRuntime::write_packed`] does from the runtime's cache: for a plan kept apart from the
    /// runtime, such as a frame rendered for a controlled time. Returns how many floats the pass has;
    /// when `out` is shorter, only that many were copied. Allocates nothing.
    pub fn write_packed(&self, node: &str, out: &mut [f32]) -> Option<usize> {
        let floats = self.packed_floats(node)?;
        let n = floats.len().min(out.len());
        out[..n].copy_from_slice(&floats[..n]);
        Some(floats.len())
    }

    pub fn to_value(&self) -> Value {
        let ledger: Map<String, Value> = self
            .dice_ledger
            .iter()
            .map(|(node, entries)| {
                let entries: Map<String, Value> = entries
                    .iter()
                    .map(|(param, e)| {
                        (
                            param.clone(),
                            json!({
                                "param": e.param,
                                "value": e.value.to_value(),
                                "explored_outside_sweet": e.explored_outside_sweet,
                            }),
                        )
                    })
                    .collect();
                (node.clone(), Value::Object(entries))
            })
            .collect();
        json!({
            "document_revision": self.document_revision,
            "frame_uniforms": self.frame_uniforms.to_value(),
            "active_scene": self.active_scene,
            "passes": self.passes.iter().map(EvaluatedPass::to_value).collect::<Vec<Value>>(),
            "transition": self.transition.as_ref().map(RenderPlanTransition::to_value),
            "dice_ledger": Value::Object(ledger),
            "schedule": self.schedule.to_value(),
        })
    }
}

// MARK: - Runtime

/// How to go to a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneTransitionRequest {
    pub duration_secs: f64,
    pub curve: Curve,
    /// `auto`, `native_engine`, `cross_dissolve` or `cut` (lands at once).
    pub mode: String,
}

impl Default for SceneTransitionRequest {
    /// `Smooth`, 0.55 s.
    fn default() -> Self {
        Self { duration_secs: DEFAULT_TRANSITION_SECS, curve: Curve::Spring { bounce: 0.0 }, mode: "auto".to_owned() }
    }
}

impl SceneTransitionRequest {
    /// `{duration_secs, curve, mode}`; missing members take the defaults.
    pub fn from_value(value: &Value) -> Self {
        let d = Self::default();
        let Some(o) = value.as_object() else {
            return d;
        };
        Self {
            duration_secs: get_f64(o, "duration_secs").unwrap_or(d.duration_secs),
            curve: get_str(o, "curve").map_or(d.curve, |c| Curve::parse_transition(c).unwrap_or_default()),
            mode: get_str(o, "mode").map_or(d.mode, str::to_owned),
        }
    }
}

/// What a driver update did.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DriverOutcome {
    /// Some binding or module input took the value.
    pub bound: bool,
    /// Cues whose `at_progress` the value crossed, which were fired.
    pub crossed: Vec<String>,
}

/// A roll for one node: its new values (for the caller to apply as param mutations) and what it
/// left alone.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeRoll {
    pub node: String,
    pub result: RollResult,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LagState {
    pub(crate) from: f64,
    pub(crate) target: f64,
    pub(crate) since: f64,
    pub(crate) tau: f64,
}

impl LagState {
    fn settled(value: f64) -> Self {
        Self { from: value, target: value, since: 0.0, tau: 0.0 }
    }

    /// Whether the filter still moves (its value is not its target at every later time).
    pub(crate) fn moving(&self) -> bool {
        self.tau > 0.0 && self.tau.is_finite() && self.from != self.target
    }

    pub(crate) fn value_at(&self, t: f64) -> f64 {
        if self.tau <= 0.0 || !self.tau.is_finite() {
            return self.target;
        }
        let dt = t - self.since;
        if dt <= 0.0 {
            return self.from;
        }
        self.target + (self.from - self.target) * (-dt / self.tau).exp()
    }

    fn retarget(&mut self, target: f64, t: f64, lag: Option<Lag>) {
        let current = self.value_at(t);
        let tau = match lag {
            Some(l) if target > current => l.attack_secs,
            Some(l) => l.release_secs,
            None => 0.0,
        };
        *self = Self { from: current, target, since: t, tau: swift_max(0.0, tau) };
    }
}

#[derive(Clone, Debug)]
struct NodeRuntime {
    module: String,
    /// The fingerprint of the module the states were started with.
    fingerprint: u64,
    run: StateRun,
}

impl NodeRuntime {
    /// A node's states, its clock started at cue time 0.
    fn start(node: &GraphNode, module: &Module, base: &Map<String, Value>) -> Self {
        let mut run = StateRun::new(&module.look, Map::new());
        run.start_clock(base, 0.0);
        Self { module: node.module.clone(), fingerprint: module.fingerprint, run }
    }

    fn runs(&self, node: &GraphNode, module: &Module) -> bool {
        self.module == node.module && self.fingerprint == module.fingerprint
    }
}

/// The last frame's packed uniforms for one node, kept for hosts that upload them every frame.
#[derive(Clone, Debug, Default)]
struct PackedCache {
    /// WGSL `Params`, one `vec4<f32>` row per 16 bytes.
    params: Vec<[f32; 4]>,
    /// LTDials, one `float4` per dial.
    lt_dials: Vec<[f32; 4]>,
}

impl PackedCache {
    /// Refill from a pass, reusing the buffers: once they have grown to the module's size, this
    /// allocates nothing.
    fn fill(&mut self, pass: &EvaluatedPass, module: Option<&Module>) {
        self.params.clear();
        for chunk in pass.packed.floats.chunks(4) {
            let mut row = [0.0f32; 4];
            row[..chunk.len()].copy_from_slice(chunk);
            self.params.push(row);
        }
        self.lt_dials.clear();
        let Some(module) = module else {
            return;
        };
        if module.look.dials.is_empty() {
            self.lt_dials.push([0.0; 4]);
            return;
        }
        // A pass lists every param in manifest order, so its values line up with the specs.
        for (spec, value) in module.look.dials.iter().zip(&pass.values) {
            self.lt_dials.push(lt_dial(spec, &value.value));
        }
    }
}

#[derive(Clone, Debug)]
struct SceneTransition {
    from_scene: Option<String>,
    to_scene: String,
    mode: String,
    start_secs: f64,
    duration_secs: f64,
    progress: Progress,
    from_passes: Vec<EvaluatedPass>,
}

impl SceneTransition {
    fn tau(&self, now: f64) -> f64 {
        if self.duration_secs > 0.0 {
            (now - self.start_secs) / self.duration_secs
        } else {
            f64::INFINITY
        }
    }
}

/// The live state a document runs with between frames: each node's states, the active scene and
/// transition, drivers, overlays, slots, the dice ledger and the last frame's packed uniforms.
///
/// Two ways to read a frame:
/// - **Editor / desktop path:** [`LiveRuntime::evaluate`] returns a whole [`RenderPlan`] (every
///   value with its kind, layers, transition passes, ledger, schedule), ready for `to_value`. It
///   allocates per frame; designers and previews want everything.
/// - **Player / FFI hot path:** every `evaluate` also refreshes a per-node cache of the packed
///   uniforms, in buffers reused from frame to frame. [`LiveRuntime::packed_rows`] (WGSL `Params` as
///   `vec4<f32>` rows), [`LiveRuntime::packed_floats`], [`LiveRuntime::lt_dials`] (one `float4`
///   per dial) and [`LiveRuntime::write_packed`] read it without allocating, so a host's render loop
///   can copy uniforms straight into its GPU buffers.
#[derive(Clone, Debug, Default)]
pub struct LiveRuntime {
    active_scene: Option<String>,
    transition: Option<SceneTransition>,
    nodes: BTreeMap<String, NodeRuntime>,
    lags: BTreeMap<String, LagState>,
    driver_inputs: BTreeMap<String, f64>,
    overlays: BTreeMap<String, Map<String, Value>>,
    slots: BTreeMap<String, Map<String, Value>>,
    ledger: BTreeMap<String, BTreeMap<String, LedgerEntry>>,
    packed: BTreeMap<String, PackedCache>,
}

/// `runtime.evaluate(doc, modules, clock, surface)`.
pub fn evaluate_render_plan(
    doc: &RenderDocument,
    modules: &ModuleSet,
    runtime: &mut LiveRuntime,
    clock: &FrameClock,
    surface: &Surface,
) -> RenderPlan {
    runtime.evaluate(doc, modules, clock, surface)
}

impl LiveRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_scene(&self) -> Option<&str> {
        self.active_scene.as_deref()
    }

    pub fn is_transitioning(&self) -> bool {
        self.transition.is_some()
    }

    /// Land any scene transition in flight at once, as calm (reduced motion) asks: the active scene
    /// shows from the next frame. Returns whether one was running. A frame evaluated while calm lands
    /// it too; a host landing it as calm begins makes what follows independent of whether a frame was
    /// drawn before calm ended.
    pub fn land_transition(&mut self) -> bool {
        self.transition.take().is_some()
    }

    /// The scene transition in flight: its start on the transition clock, its duration, its
    /// progress curve and the frozen passes it leaves. For [`crate::frame`].
    pub(crate) fn scene_motion(&self) -> Option<(f64, f64, Progress, &[EvaluatedPass])> {
        self.transition.as_ref().map(|t| (t.start_secs, t.duration_secs, t.progress, t.from_passes.as_slice()))
    }

    /// A driver binding's lag filter. For [`crate::frame`].
    pub(crate) fn lag(&self, binding: &str) -> Option<LagState> {
        self.lags.get(binding).copied()
    }

    /// A node's base values (defaults, preset, params, active scene, overlay, drivers) at
    /// `transition_secs`. For [`crate::frame`].
    pub(crate) fn base_at(&self, doc: &RenderDocument, look: &Look, node: &GraphNode, transition_secs: f64) -> Map<String, Value> {
        let scene = self.active_scene.as_deref().and_then(|id| doc.scene(id));
        self.node_base(doc, look, node, scene, transition_secs)
    }

    /// The last value each driver was set to.
    pub fn driver_value(&self, driver: &str) -> Option<f64> {
        self.driver_inputs.get(driver).copied()
    }

    /// The node's states runtime, once a frame has evaluated it.
    pub fn state_run(&self, node: &str) -> Option<&StateRun> {
        self.nodes.get(node).map(|rt| &rt.run)
    }

    /// The last evaluated frame's WGSL `Params` for a node, as `vec4<f32>` rows (the uniform's
    /// 16-byte rows, padding included). Allocates nothing.
    pub fn packed_rows(&self, node: &str) -> Option<&[[f32; 4]]> {
        self.packed.get(node).map(|c| c.params.as_slice())
    }

    /// [`LiveRuntime::packed_rows`] as flat floats. Allocates nothing.
    pub fn packed_floats(&self, node: &str) -> Option<&[f32]> {
        self.packed.get(node).map(|c| c.params.as_flattened())
    }

    /// The last evaluated frame's LTDials for a node: one `float4` per dial in spec order (one zero
    /// `float4` for a module with no dials). Allocates nothing.
    pub fn lt_dials(&self, node: &str) -> Option<&[[f32; 4]]> {
        self.packed.get(node).map(|c| c.lt_dials.as_slice())
    }

    /// Copy a node's last packed `Params` floats into a host buffer (a mapped uniform buffer).
    /// Returns how many floats the node has; when `out` is shorter, only that many were copied.
    /// `None` when the last frame didn't draw the node.
    pub fn write_packed(&self, node: &str, out: &mut [f32]) -> Option<usize> {
        let floats = self.packed_floats(node)?;
        let n = floats.len().min(out.len());
        out[..n].copy_from_slice(&floats[..n]);
        Some(floats.len())
    }

    fn cache_packed(&mut self, passes: &[EvaluatedPass], modules: &ModuleSet) {
        self.packed.retain(|node, _| passes.iter().any(|p| p.node_id == *node));
        for pass in passes {
            let module = modules.get(&pass.module_id);
            match self.packed.get_mut(&pass.node_id) {
                Some(cache) => cache.fill(pass, module),
                None => {
                    let mut cache = PackedCache::default();
                    cache.fill(pass, module);
                    self.packed.insert(pass.node_id.clone(), cache);
                }
            }
        }
    }

    /// Drop the simulation: states start over at the cue clock's 0, transitions and driver filters
    /// end. The active scene, overlays, slots and dice ledger stay.
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.transition = None;
        self.lags.clear();
        self.driver_inputs.clear();
    }

    /// Values shown over a node's own (a candidate preview). Empty clears.
    pub fn set_overlay(&mut self, node: &str, values: Map<String, Value>) {
        if values.is_empty() {
            self.overlays.remove(node);
        } else {
            self.overlays.insert(node.to_owned(), values);
        }
    }

    pub fn clear_overlays(&mut self) {
        self.overlays.clear();
    }

    /// Set a node's input slot (`{kind: text|asset|json, ...}`); `{kind: clear}` empties it.
    pub fn set_slot(&mut self, node: &str, slot: &str, value: Value) {
        let clear = value.get("kind").and_then(Value::as_str) == Some("clear");
        let slots = self.slots.entry(node.to_owned()).or_default();
        if clear {
            slots.remove(slot);
        } else {
            slots.insert(slot.to_owned(), value);
        }
    }

    /// The plan for this frame.
    pub fn evaluate(&mut self, doc: &RenderDocument, modules: &ModuleSet, clock: &FrameClock, surface: &Surface) -> RenderPlan {
        let scene = self.active_scene.clone();
        let live = self.live_passes(doc, modules, scene.as_deref(), clock);
        let transition = self.current_transition(&live, clock);
        let passes = match &transition {
            Some(t) => blend_passes_in(&t.from_passes, &t.to_passes, t.progress, |pass| {
                modules.get(&pass.module_id).map_or(MixSpace::Srgb, |m| m.look.mix_space)
            }),
            None => live,
        };
        self.cache_packed(&passes, modules);
        let schedule = self.schedule(doc, modules, clock, transition.is_some());
        RenderPlan {
            document_revision: doc.revision,
            frame_uniforms: FrameUniforms {
                width: surface.width,
                height: surface.height,
                backing_scale: surface.backing_scale,
                mm_per_px: surface.mm_per_px,
                transition_secs: clock.transition_secs,
                cue_secs: clock.cue_clock.secs,
                cue_remaining_secs: None,
                ambient_secs: clock.ambient_secs,
                since_last_input_secs: clock.since_last_input_secs,
                calm: clock.calm,
            },
            active_scene: self.active_scene.clone(),
            passes,
            transition,
            dice_ledger: self.ledger.clone(),
            schedule,
        }
    }

    fn schedule(&self, doc: &RenderDocument, modules: &ModuleSet, clock: &FrameClock, transitioning: bool) -> Schedule {
        if transitioning {
            return Schedule::Animate("scene_transition".to_owned());
        }
        let states_moving =
            doc.nodes.iter().filter_map(|n| self.nodes.get(&n.id)).any(|rt| rt.run.is_transitioning());
        if clock.cue_running() && states_moving {
            return Schedule::Animate("state_transition".to_owned());
        }
        let filtering = doc.drivers.iter().any(|b| {
            self.lags.get(&b.id).is_some_and(|lag| {
                (lag.value_at(clock.transition_secs) - lag.target).abs() > b.settle_epsilon()
            })
        });
        if filtering {
            return Schedule::Animate("driver_filter".to_owned());
        }
        let continuous = doc.nodes.iter().any(|n| modules.get(&n.module).is_some_and(|m| m.look.is_continuous()));
        if continuous && clock.cue_running() && !clock.calm {
            return Schedule::Animate("continuous".to_owned());
        }
        Schedule::Idle
    }

    /// The running transition at this frame, or `None` (a finished one ends here).
    fn current_transition(&mut self, live: &[EvaluatedPass], clock: &FrameClock) -> Option<RenderPlanTransition> {
        let finished = match &self.transition {
            Some(t) => clock.calm || t.tau(clock.transition_secs) >= t.progress.settle(),
            None => return None,
        };
        if finished {
            self.transition = None;
            return None;
        }
        let t = self.transition.as_ref()?;
        let tau = t.tau(clock.transition_secs);
        let settle = t.progress.settle();
        Some(RenderPlanTransition {
            from_scene: t.from_scene.clone().unwrap_or_default(),
            to_scene: t.to_scene.clone(),
            mode: t.mode.clone(),
            progress: t.progress.at(tau),
            settle_tail_secs: (settle > 1.0).then_some((settle - 1.0) * t.duration_secs),
            from_passes: t.from_passes.clone(),
            to_passes: unwrap_arcs(&t.from_passes, live),
            velocity: t.progress.velocity(tau) / t.duration_secs,
        })
    }

    /// Every node evaluated for `scene` at this frame.
    fn live_passes(
        &mut self,
        doc: &RenderDocument,
        modules: &ModuleSet,
        scene: Option<&str>,
        clock: &FrameClock,
    ) -> Vec<EvaluatedPass> {
        let scene = scene.and_then(|id| doc.scene(id));
        let mut passes = Vec::with_capacity(doc.nodes.len());
        for i in doc.node_order() {
            let node = &doc.nodes[i];
            let Some(module) = modules.get(&node.module) else {
                continue;
            };
            let base = self.node_base(doc, &module.look, node, scene, clock.transition_secs);
            let rt = self.node_runtime(node, module, &base);
            rt.run.refresh(&base, clock.cue_clock.secs);
            let rendered = rt.run.rendered();
            let values: Vec<ParamValue> = module
                .look
                .dials
                .iter()
                .map(|spec| ParamValue {
                    id: spec.id.clone(),
                    ty: spec.ty,
                    value: clamp(spec, rendered.get(&spec.id).unwrap_or(&spec.default)),
                })
                .collect();
            let layers = rt.run.layer_status().clone();
            let slots = self.slots.get(&node.id).cloned().unwrap_or_default();
            passes.push(make_pass(node, module, values, layers, slots));
        }
        passes
    }

    /// A node's param values before states: defaults, preset, params, scene, overlay, drivers.
    fn node_base(
        &self,
        doc: &RenderDocument,
        look: &Look,
        node: &GraphNode,
        scene: Option<&Scene>,
        transition_secs: f64,
    ) -> Map<String, Value> {
        let mut merged = Map::new();
        if let Some(preset) = node.preset.as_deref().and_then(|id| look.preset(id)) {
            extend(&mut merged, &preset.values);
        }
        extend(&mut merged, &node.params);
        if let Some(params) = scene.and_then(|s| s.params.get(&node.id)) {
            extend(&mut merged, params);
        }
        if let Some(overlay) = self.overlays.get(&node.id) {
            extend(&mut merged, overlay);
        }
        for binding in doc.drivers.iter().filter(|b| b.node == node.id) {
            if let Some(lag) = self.lags.get(&binding.id) {
                merged.insert(binding.param.clone(), from_f64(lag.value_at(transition_secs)));
            }
        }
        resolved(&look.dials, Some(&merged))
    }

    /// The node's runtime, made (clock started at cue time 0) when it is new, its node now names
    /// another module, or the module under that id was reloaded with different content. A restarted
    /// node leaves any scene transition in flight: its frozen values were packed for the old module.
    fn node_runtime(&mut self, node: &GraphNode, module: &Module, base: &Map<String, Value>) -> &mut NodeRuntime {
        let stale = self.nodes.get(&node.id).is_some_and(|rt| !rt.runs(node, module));
        if stale {
            if let Some(t) = self.transition.as_mut() {
                t.from_passes.retain(|p| p.node_id != node.id);
            }
        }
        let rt = self.nodes.entry(node.id.clone()).or_insert_with(|| NodeRuntime::start(node, module, base));
        if stale {
            *rt = NodeRuntime::start(node, module, base);
        }
        rt
    }

    /// Pin a node's layers to states, as a scene does: `(layer, state)` pairs, `default` naming the
    /// module's default layer. Each pinned layer arrives at its state now and runs on from there
    /// (automatic transitions and loops continue); blend layers and unknown states are left alone.
    /// Returns whether the node exists and its module is loaded.
    pub fn pin_states(
        &mut self,
        doc: &RenderDocument,
        modules: &ModuleSet,
        node_id: &str,
        pins: &[(String, String)],
        clock: &FrameClock,
    ) -> bool {
        let Some(node) = doc.node(node_id) else {
            return false;
        };
        let Some(module) = modules.get(&node.module) else {
            return false;
        };
        let scene = self.active_scene.as_deref().and_then(|id| doc.scene(id));
        let base = self.node_base(doc, &module.look, node, scene, clock.transition_secs);
        let rt = self.node_runtime(node, module, &base);
        rt.run.pin_layers(&base, pins, clock.cue_clock.secs);
        true
    }

    /// Go to a scene: freeze what shows now and blend to the scene, keeping a spring's velocity.
    /// The scene's pinned states land at once (the blend covers them). Calm, a `cut`, or no duration
    /// lands at once.
    pub fn go_to_scene(
        &mut self,
        doc: &RenderDocument,
        modules: &ModuleSet,
        scene_id: &str,
        request: &SceneTransitionRequest,
        clock: &FrameClock,
    ) -> Result<(), PlanError> {
        let Some(scene) = doc.scene(scene_id) else {
            return Err(PlanError::new(format!("No scene {scene_id}.")));
        };
        let now = self.evaluate(doc, modules, clock, &Surface::default());
        let old_scene = self.active_scene.replace(scene_id.to_owned());
        for (node_id, pins) in &scene.states {
            let Some(node) = doc.node(node_id) else {
                continue;
            };
            let Some(module) = modules.get(&node.module) else {
                continue;
            };
            let base = self.node_base(doc, &module.look, node, Some(scene), clock.transition_secs);
            let rt = self.node_runtime(node, module, &base);
            rt.run.pin_layers(&base, pins, clock.cue_clock.secs);
        }
        let duration = request.duration_secs;
        if clock.calm || request.mode == "cut" || !duration.is_finite() || duration <= 0.0 {
            self.transition = None;
            return Ok(());
        }
        let target = self.live_passes(doc, modules, Some(scene_id), clock);
        let v0 = match &now.transition {
            Some(old) if old.velocity != 0.0 => {
                let target = unwrap_arcs(&now.passes, &target);
                project_velocity(modules, &now.passes, &old.from_passes, &old.to_passes, old.velocity, &target, duration)
            }
            _ => 0.0,
        };
        self.transition = Some(SceneTransition {
            from_scene: old_scene,
            to_scene: scene_id.to_owned(),
            mode: request.mode.clone(),
            start_secs: clock.transition_secs,
            duration_secs: duration,
            progress: Progress::new(request.curve, v0),
            from_passes: now.passes,
        });
        Ok(())
    }

    /// Fire a cue. A cue id the document doesn't list fires the trigger input of that name on every
    /// node whose module has one. Returns whether something changed.
    pub fn fire_cue(&mut self, doc: &RenderDocument, modules: &ModuleSet, cue_id: &str, clock: &FrameClock) -> Result<bool, PlanError> {
        match doc.cue(cue_id).map(|c| c.action.clone()) {
            Some(CueAction::TriggerInput { node, input }) => Ok(self.trigger_input(doc, modules, &node, &input, clock)),
            Some(CueAction::GoToScene { scene }) => {
                self.go_to_scene(doc, modules, &scene, &SceneTransitionRequest::default(), clock)?;
                Ok(true)
            }
            Some(CueAction::SetInput { node, input, value }) => {
                Ok(self.set_state_input(doc, modules, &node, &input, value, clock))
            }
            Some(CueAction::Other(action)) => Err(PlanError::new(format!("Cue {cue_id} has an action this evaluator doesn't run: {action}"))),
            None => {
                let mut found = false;
                let mut changed = false;
                for node in &doc.nodes {
                    let is_trigger = modules
                        .get(&node.module)
                        .and_then(|m| m.look.input(cue_id))
                        .is_some_and(|i| i.kind == InputKind::Trigger);
                    if is_trigger {
                        found = true;
                        changed |= self.trigger_input(doc, modules, &node.id, cue_id, clock);
                    }
                }
                if found {
                    Ok(changed)
                } else {
                    Err(PlanError::new(format!("No cue {cue_id}.")))
                }
            }
        }
    }

    /// Fire a node's trigger input on the cue clock. Whether a transition fired.
    pub fn trigger_input(&mut self, doc: &RenderDocument, modules: &ModuleSet, node_id: &str, input: &str, clock: &FrameClock) -> bool {
        let Some(node) = doc.node(node_id) else {
            return false;
        };
        let Some(module) = modules.get(&node.module) else {
            return false;
        };
        let scene = self.active_scene.as_deref().and_then(|id| doc.scene(id));
        let base = self.node_base(doc, &module.look, node, scene, clock.transition_secs);
        let rt = self.node_runtime(node, module, &base);
        rt.run.trigger(&base, input, clock.cue_clock.secs)
    }

    /// Set a node's state input (number, bool, choice) on the cue clock. Whether it changed.
    pub fn set_state_input(
        &mut self,
        doc: &RenderDocument,
        modules: &ModuleSet,
        node_id: &str,
        input: &str,
        value: Value,
        clock: &FrameClock,
    ) -> bool {
        let Some(node) = doc.node(node_id) else {
            return false;
        };
        let Some(module) = modules.get(&node.module) else {
            return false;
        };
        let scene = self.active_scene.as_deref().and_then(|id| doc.scene(id));
        let base = self.node_base(doc, &module.look, node, scene, clock.transition_secs);
        let rt = self.node_runtime(node, module, &base);
        let mut values = Map::new();
        values.insert(input.to_owned(), value);
        rt.run.set_inputs(&base, &values, clock.cue_clock.secs).is_some()
    }

    /// Set a driver's value. Bindings that follow it retarget their lag filters on the transition
    /// clock; a driver with no binding feeds the number input of the same id on every node that has
    /// one (a module's own scroll blend). Cues whose `at_progress` the value crosses (from the last
    /// value, 0 at first) fire, except for [`ASPECT_DRIVER`], which describes the view rather than
    /// progress through the piece.
    pub fn set_driver(
        &mut self,
        doc: &RenderDocument,
        modules: &ModuleSet,
        driver: &str,
        value: f64,
        clock: &FrameClock,
    ) -> Result<DriverOutcome, PlanError> {
        if !value.is_finite() {
            return Err(PlanError::new(format!("{driver} takes a number.")));
        }
        let previous = self.driver_inputs.insert(driver.to_owned(), value).unwrap_or(0.0);
        let mut outcome = DriverOutcome::default();
        for binding in doc.drivers.iter().filter(|b| b.driver == driver) {
            outcome.bound = true;
            let out = binding.map(value);
            let t = clock.transition_secs;
            self.lags
                .entry(binding.id.clone())
                .and_modify(|lag| lag.retarget(out, t, binding.lag))
                .or_insert_with(|| LagState::settled(out));
        }
        if !outcome.bound {
            for node in &doc.nodes {
                let takes = modules
                    .get(&node.module)
                    .and_then(|m| m.look.input(driver))
                    .is_some_and(|i| i.kind == InputKind::Number);
                if takes {
                    outcome.bound = true;
                    self.set_state_input(doc, modules, &node.id, driver, from_f64(value), clock);
                }
            }
        }
        let progress_cues: &[Cue] = if driver == ASPECT_DRIVER { &[] } else { &doc.cues };
        for cue in progress_cues {
            let Some(at) = cue.at_progress else {
                continue;
            };
            let forward = previous < at && value >= at;
            let backward = previous > at && value <= at;
            let hit = match cue.crossing {
                Crossing::Forward => forward,
                Crossing::Backward => backward,
                Crossing::Both => forward || backward,
            };
            if hit {
                outcome.crossed.push(cue.id.clone());
            }
        }
        for cue in outcome.crossed.clone() {
            // A crossing cue that can't run is not the driver's failure.
            let _ = self.fire_cue(doc, modules, &cue, clock);
        }
        Ok(outcome)
    }

    /// Follow the surface a host draws on: when its aspect ratio ([`Surface::aspect`]) is new, set
    /// the built-in [`ASPECT_DRIVER`] to it now, through [`LiveRuntime::set_driver`], so bindings
    /// (and their lag filters) and module `aspect` inputs follow a resize or a rotation. A surface
    /// with no area (a zero height, say) has no ratio and leaves the driver where it was, so nothing
    /// downstream ever reads an infinite or NaN ratio. Only the ratio moves anything here: a resize
    /// that keeps it, a new backing scale or a new physical scale reach the shaders through the frame
    /// uniforms instead. Returns what the driver update did (nothing, when there was none).
    pub fn follow_surface(&mut self, doc: &RenderDocument, modules: &ModuleSet, surface: &Surface, clock: &FrameClock) -> DriverOutcome {
        match surface.aspect() {
            Some(aspect) if self.driver_inputs.get(ASPECT_DRIVER) != Some(&aspect) => {
                self.set_driver(doc, modules, ASPECT_DRIVER, aspect, clock).unwrap_or_default()
            }
            _ => DriverOutcome::default(),
        }
    }

    /// Roll every node's live, visible, unlocked params that no state is setting at `clock`, from
    /// `seed` (each node from `seed:node`). The dice ledger records the roll; the caller applies
    /// the values as param mutations. Which dials states are setting is read at the roll's own time,
    /// not as of whichever frame came last, so a roll is the same however many frames came before it.
    pub fn roll(&mut self, doc: &RenderDocument, modules: &ModuleSet, seed: &str, mode: RollMode, clock: &FrameClock) -> Vec<NodeRoll> {
        let scene = self.active_scene.clone();
        let mut out = Vec::new();
        for node in &doc.nodes {
            let Some(module) = modules.get(&node.module) else {
                continue;
            };
            let look = &module.look;
            let scene_ref = scene.as_deref().and_then(|id| doc.scene(id));
            let base = self.node_base(doc, look, node, scene_ref, clock.transition_secs);
            let locked: HashSet<String> =
                doc.locked.iter().filter(|(n, _)| *n == node.id).map(|(_, p)| p.clone()).collect();
            let driven: HashSet<String> = {
                let rt = self.node_runtime(node, module, &base);
                rt.run.refresh(&base, clock.cue_clock.secs);
                rt.run.dial_drivers().keys().cloned().collect()
            };
            let plan = roll_plan(&look.dials, None, &locked, &HashSet::new(), &driven);
            let mut rng = Rng::from_seed_str(&format!("{seed}:{}", node.id));
            let mut result = roll(&look.dials, &base, Some(plan.ids.as_slice()), &HashSet::new(), mode, &mut rng);
            result.skipped.extend(plan.skipped);
            let entries = self.ledger.entry(node.id.clone()).or_default();
            entries.clear();
            for rolled in &result.rolled {
                let ty = look.dial(&rolled.id).map_or(DialType::Number, |s| s.ty);
                entries.insert(
                    rolled.id.clone(),
                    LedgerEntry {
                        param: rolled.id.clone(),
                        value: ParamValue { id: rolled.id.clone(), ty, value: rolled.value.clone() },
                        explored_outside_sweet: rolled.explored_outside_sweet,
                    },
                );
            }
            out.push(NodeRoll { node: node.id.clone(), result });
        }
        out
    }
}

fn extend(into: &mut Map<String, Value>, from: &Map<String, Value>) {
    for (k, v) in from {
        into.insert(k.clone(), v.clone());
    }
}

fn make_pass(
    node: &GraphNode,
    module: &Module,
    values: Vec<ParamValue>,
    layers: BTreeMap<String, LayerStatus>,
    slots: Map<String, Value>,
) -> EvaluatedPass {
    let map: Map<String, Value> = values.iter().map(|p| (p.id.clone(), p.value.clone())).collect();
    let mut floats = vec![0.0f32; module.layout.floats];
    pack_wgsl_params_into(&map, &module.look.dials, &module.layout, &mut floats);
    let needs_prepare = module.look.inputs.iter().any(|i| {
        i.required == Some(true) && i.port.as_deref() != Some("signal") && !slots.contains_key(&i.id)
    });
    EvaluatedPass {
        node_id: node.id.clone(),
        module_id: node.module.clone(),
        values,
        packed: PackedDials { floats, layout: module.layout.fields.clone() },
        layers,
        resolved_slots: slots,
        needs_prepare,
    }
}

fn find<'a>(passes: &'a [EvaluatedPass], node: &str) -> Option<&'a EvaluatedPass> {
    passes.iter().find(|p| p.node_id == node)
}

/// `to` with each camera's yaw and pitch moved by whole turns to within half a turn of `from`'s, in
/// both its values and its packed floats.
pub fn unwrap_arcs(from: &[EvaluatedPass], to: &[EvaluatedPass]) -> Vec<EvaluatedPass> {
    to.iter()
        .map(|t| {
            let mut t = t.clone();
            let Some(f) = find(from, &t.node_id) else {
                return t;
            };
            for pv in t.values.iter_mut().filter(|v| v.ty == DialType::Camera3d) {
                let Some(fv) = f.values.iter().find(|v| v.id == pv.id && v.ty == DialType::Camera3d) else {
                    continue;
                };
                let offset = t.packed.layout.iter().find(|l| l.param == pv.id).map(|l| l.offset);
                for (lane, field) in ["yaw_deg", "pitch_deg"].into_iter().enumerate() {
                    let (Some(a), Some(b)) = (fv.value.get(field).and_then(number), pv.value.get(field).and_then(number))
                    else {
                        continue;
                    };
                    let unwrapped = a + wrap_degrees(b - a);
                    if let Some(o) = pv.value.as_object_mut() {
                        o.insert(field.to_owned(), from_f64(unwrapped));
                    }
                    if let Some(slot) = offset.and_then(|o| t.packed.floats.get_mut(o + lane)) {
                        *slot = unwrapped as f32;
                    }
                }
            }
            t
        })
        .collect()
}

/// The passes between `from` and `to` at progress `p`, node by node (a node only in `to` shows as
/// it is). Packed floats: seeds, choices and bools switch at 0.5; colours follow `p` held to 0-1;
/// everything else follows `p` itself, overshoot included, never crossing 0 between two positives.
/// Values: numbers and vectors as their floats, colours per channel with `p` held to 0-1, cameras
/// along the shorter arc, the rest switching at 0.5. Layer states and slots are always `to`'s, at
/// progress 0 too, where the values and floats are still `from`'s.
pub fn blend_passes(from: &[EvaluatedPass], to: &[EvaluatedPass], p: f64) -> Vec<EvaluatedPass> {
    blend_passes_in(from, to, p, |_| MixSpace::Srgb)
}

/// [`blend_passes`] with each pass's colours mixed in its module's [`MixSpace`] (OKLab for a
/// `dotwork.skin/v1` module, sRGB for legacy ones).
pub fn blend_passes_in(
    from: &[EvaluatedPass],
    to: &[EvaluatedPass],
    p: f64,
    space: impl Fn(&EvaluatedPass) -> MixSpace,
) -> Vec<EvaluatedPass> {
    to.iter()
        .map(|t| match find(from, &t.node_id) {
            Some(f) => blend_pass(f, t, p, space(t)),
            None => t.clone(),
        })
        .collect()
}

fn blend_scalar(a: f64, b: f64, p: f64) -> f64 {
    let v = a + (b - a) * p;
    if a > 0.0 && b > 0.0 && v <= 0.0 {
        1e-4
    } else {
        v
    }
}

fn blend_pass(f: &EvaluatedPass, t: &EvaluatedPass, p: f64, space: MixSpace) -> EvaluatedPass {
    if p == 0.0 {
        // Nothing has moved yet: the frozen values and uniforms show. Layer states, slots and the
        // rest are facts about now, not blended, so they are live, as at every other progress (a
        // state input set the moment a transition starts shows at once).
        if f.module_id != t.module_id || f.packed.floats.len() != t.packed.floats.len() {
            return f.clone();
        }
        let mut out = t.clone();
        out.values.clone_from(&f.values);
        out.packed.floats.clone_from(&f.packed.floats);
        return out;
    }
    let pc = clamp01(p);
    let late = p >= 0.5;
    let mut out = t.clone();
    let (ff, tf) = (&f.packed.floats, &t.packed.floats);
    if ff.len() == tf.len() && !t.packed.layout.is_empty() {
        for field in &t.packed.layout {
            if field.offset + field.width > tf.len() {
                continue;
            }
            let ty = t.values.iter().find(|v| v.id == field.param).map(|v| v.ty);
            if ty == Some(DialType::Color) && space != MixSpace::Srgb && field.width == 4 {
                let rgba = |s: &[f32]| Rgba { r: f64::from(s[0]), g: f64::from(s[1]), b: f64::from(s[2]), a: f64::from(s[3]) };
                let o = field.offset;
                let c = space.mix(rgba(&ff[o..o + 4]), rgba(&tf[o..o + 4]), pc);
                out.packed.floats[o..o + 4].copy_from_slice(&[c.r as f32, c.g as f32, c.b as f32, c.a as f32]);
                continue;
            }
            let lanes = field.offset..field.offset + field.width;
            let pairs = ff[lanes.clone()].iter().zip(&tf[lanes.clone()]);
            for (slot, (&a, &b)) in out.packed.floats[lanes].iter_mut().zip(pairs) {
                let (a, b) = (f64::from(a), f64::from(b));
                let v = match ty {
                    Some(DialType::Seed | DialType::Bool | DialType::Choice) => {
                        if late {
                            b
                        } else {
                            a
                        }
                    }
                    Some(DialType::Color) => clamp01(a + (b - a) * pc),
                    _ => blend_scalar(a, b, p),
                };
                *slot = v as f32;
            }
        }
    }
    for (i, tv) in t.values.iter().enumerate() {
        let fv = f.values.iter().find(|v| v.id == tv.id);
        let snap = || match fv {
            Some(fv) if !late => fv.value.clone(),
            _ => tv.value.clone(),
        };
        let value = match fv {
            Some(fv) if fv.ty == tv.ty => match tv.ty {
                DialType::Number => match (number(&fv.value), number(&tv.value)) {
                    (Some(a), Some(b)) => from_f64(blend_scalar(a, b, p)),
                    _ => snap(),
                },
                DialType::Color => mix_in(&fv.value, &tv.value, pc, Some(DialType::Color), false, space),
                DialType::Vec2 | DialType::Vec3 => mix(&fv.value, &tv.value, p, Some(tv.ty), false),
                DialType::Camera3d => mix_camera(&fv.value, &tv.value, p).unwrap_or_else(snap),
                DialType::Bool | DialType::Choice | DialType::Seed => snap(),
            },
            _ => snap(),
        };
        out.values[i].value = value;
    }
    out
}

/// How much one packed lane counts when matching velocities: lanes are measured against their
/// param's range, so a 0-1 dial and a 25-80 dial weigh alike. Discrete lanes don't count.
fn lane_weight(spec: &DialSpec, lane: usize) -> f64 {
    let ranged = || match (spec.min, spec.max) {
        (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() && hi > lo => 1.0 / ((hi - lo) * (hi - lo)),
        _ => 1.0,
    };
    match spec.ty {
        DialType::Number | DialType::Vec2 | DialType::Vec3 => ranged(),
        DialType::Color => 1.0,
        // yaw, pitch, distance, fov, target xyz: angles per half turn.
        DialType::Camera3d => {
            if lane == 0 || lane == 1 || lane == 3 {
                1.0 / (180.0 * 180.0)
            } else {
                1.0
            }
        }
        DialType::Seed | DialType::Bool | DialType::Choice => 0.0,
    }
}

/// The new transition's starting progress velocity (per unit of its normalized time) that best
/// keeps the old motion's velocity: the old per-second velocity of every lane, projected onto the
/// new direction `target - current`.
fn project_velocity(
    modules: &ModuleSet,
    current: &[EvaluatedPass],
    old_from: &[EvaluatedPass],
    old_to: &[EvaluatedPass],
    old_rate: f64,
    target: &[EvaluatedPass],
    duration: f64,
) -> f64 {
    let mut dot = 0.0;
    let mut norm = 0.0;
    for cur in current {
        let (Some(a), Some(b), Some(t), Some(module)) = (
            find(old_from, &cur.node_id),
            find(old_to, &cur.node_id),
            find(target, &cur.node_id),
            modules.get(&cur.module_id),
        ) else {
            continue;
        };
        let len = cur.packed.floats.len();
        if a.packed.floats.len() != len || b.packed.floats.len() != len || t.packed.floats.len() != len {
            continue;
        }
        for member in &module.layout.members {
            let Some(spec) = member.param.and_then(|i| module.look.dials.get(i)) else {
                continue;
            };
            for lane in 0..member.width {
                let o = member.offset + lane;
                if o >= len {
                    continue;
                }
                let w = lane_weight(spec, lane);
                if w == 0.0 {
                    continue;
                }
                let v = (f64::from(b.packed.floats[o]) - f64::from(a.packed.floats[o])) * old_rate;
                let d = f64::from(t.packed.floats[o]) - f64::from(cur.packed.floats[o]);
                dot += w * v * d;
                norm += w * d * d;
            }
        }
    }
    if norm.is_nan() || norm <= 1e-18 || !dot.is_finite() {
        return 0.0;
    }
    (duration * dot / norm).clamp(-50.0, 50.0)
}
