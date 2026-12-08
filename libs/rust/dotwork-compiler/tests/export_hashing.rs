//! Stable hashing (docs/skin-dsl-and-springs.md section 7, crack 7): stage inputs, runner
//! fingerprints, `skinHash` and the receipt hash quantized StableJSON, so a float a few ULPs off on
//! another machine changes nothing, while a change a person could see, a slot payload, a big integer
//! and every byte stay exact. A bundle written before stable hashing (exact, unversioned hashes)
//! still writes, reads and remixes, and comes out restamped. A stage after one that ran again and
//! made other bytes runs again too, though its declared inputs hash the same.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use dotwork_compiler::export::{
    bundle_from_module_dir, compile, content_hash, legacy_skin_hash, legacy_stage_input_hash, parse_platforms,
    skin_hash, stable_value_hash, stage_input_hash, value_hash, BuildOptions, Container, ExportError, NewAsset,
    PackedBundle, ReadLimits, Remix, Runners, ShaderStage, SlotFill, StageOutput, StageRunner, MAIN_NODE,
};
use dotwork_runtime::schema::{CostTier, DotworkBundle, ParamTarget, SlotInputValue, SlotKind, SlotSpec, StageSpec};
use serde_json::{json, Map, Value};

fn glow_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/glow"))
}

fn spices() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../libs/spices"))
}

fn one_ulp_up(x: f64) -> f64 {
    f64::from_bits(x.to_bits() + 1)
}

fn one_ulp_down(x: f64) -> f64 {
    f64::from_bits(x.to_bits() - 1)
}

fn param(key: &str, value: Value) -> Remix {
    Remix { params: BTreeMap::from([(key.to_string(), value)]), ..Remix::default() }
}

fn fill(slot: &str, fill: SlotFill) -> Remix {
    Remix { slots: BTreeMap::from([(slot.to_string(), fill)]), ..Remix::default() }
}

/// A stand-in for an AI/ML stage that counts its runs. Its fingerprint carries a float, as a model's
/// sampling temperature would.
struct Counting {
    model: &'static str,
    temperature: f64,
    runs: Cell<u32>,
}

impl Counting {
    fn new(model: &'static str, temperature: f64) -> Counting {
        Counting { model, temperature, runs: Cell::new(0) }
    }
}

impl StageRunner for Counting {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<Value> {
        Ok(json!({ "model": self.model, "temperature": self.temperature }))
    }

    fn run(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<StageOutput> {
        self.runs.set(self.runs.get() + 1);
        Ok(StageOutput::default())
    }
}

/// The runners of the two ML stages [`staged`] adds.
struct Rig {
    bake: Counting,
    cutout: Counting,
}

impl Rig {
    fn new() -> Rig {
        Rig { bake: Counting::new("bake-1", 0.7), cutout: Counting::new("cutout-1", 0.2) }
    }

    fn runners(&self) -> Runners<'_> {
        Runners::new().with("ml/bake", &self.bake).with("ml/cutout", &self.cutout)
    }
}

/// The glow web bundle, plus a `bake` stage that reads the gain and a JSON mesh slot `points`, and a
/// `cutout` stage that reads the headline.
fn staged() -> PackedBundle {
    let options = BuildOptions { platforms: parse_platforms("web").unwrap(), ..BuildOptions::default() };
    let mut base = bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new()).unwrap().0;
    base.bundle.skin.slots.push(SlotSpec {
        id: "points".into(),
        kind: SlotKind::Mesh,
        label: None,
        target: None,
        accepts: None,
        requires_cutout: None,
        min_chars: None,
        max_chars: None,
        fallback: None,
        cost_estimate: None,
        unknown: Map::new(),
    });
    let stage = |id: &str, tier: CostTier, run: &str, slot: &str, params: Vec<ParamTarget>| StageSpec {
        id: id.into(),
        tier,
        node: None,
        after: Vec::new(),
        slots: vec![slot.into()],
        params,
        run: Some(run.into()),
        unknown: Map::new(),
    };
    base.bundle.skin.stages.push(stage("bake", CostTier::Rebake, "ml/bake", "points", vec![ParamTarget::new(MAIN_NODE, "gain")]));
    base.bundle.skin.stages.push(stage("cutout", CostTier::Prepare, "ml/cutout", "headline", Vec::new()));
    base.rehash_skin();
    base
}

/// [`staged`] compiled with gain 0.3 and a few points: every stage current.
fn compiled(rig: &Rig) -> PackedBundle {
    let remix = Remix {
        params: BTreeMap::from([("gain".to_string(), json!(0.3))]),
        slots: BTreeMap::from([("points".to_string(), SlotFill::Json(json!({ "xs": [0.3, 1.0e-7] })))]),
        ..Remix::default()
    };
    let (packed, report) = compile(&staged(), &remix, &rig.runners()).unwrap();
    assert_eq!(report.ran, ["bake", "cutout"]);
    assert_eq!(report.kept, ["shaders"]);
    packed
}

fn output<'b>(bundle: &'b DotworkBundle, stage: &str) -> &'b dotwork_runtime::schema::BakedOutput {
    bundle.baked.outputs.iter().find(|output| output.stage == stage).unwrap()
}

fn input_hashes(packed: &PackedBundle) -> &BTreeMap<String, String> {
    &packed.bundle.receipt.as_ref().unwrap().input_hashes
}

/// What fills a slot, as builds before stable hashing hashed it (the config's input, else the
/// fallback, else nothing), rebuilt here so the test doesn't lean on the crate's own copy.
fn legacy_slot_value(bundle: &DotworkBundle, slot: &str) -> Value {
    match bundle.config.slots.get(slot) {
        Some(input) if *input != SlotInputValue::Clear => serde_json::to_value(input).unwrap(),
        _ => match bundle.skin.slots.iter().find(|spec| spec.id == slot).and_then(|spec| spec.fallback.as_ref()) {
            Some(fallback) => json!({ "fallback": fallback }),
            None => Value::Null,
        },
    }
}

/// The same bundle as a build from before stable hashing wrote it: every `inputHash`, runner hash and
/// receipt hash, and the `skinHash`, exact and unversioned.
fn downgraded(current: &PackedBundle, rig: &Rig) -> PackedBundle {
    let bundle = &current.bundle;
    let shaders = ShaderStage::default();
    let mut upstream: BTreeMap<String, String> = BTreeMap::new();
    let mut stamps = Vec::new();
    // None of the stages runs after another, so the skin's order is the compile's.
    for stage in &bundle.skin.stages {
        let input_hash = legacy_stage_input_hash(bundle, stage, &upstream);
        upstream.insert(stage.id.clone(), input_hash.clone());
        let runner: &dyn StageRunner = match stage.id.as_str() {
            "bake" => &rig.bake,
            "cutout" => &rig.cutout,
            _ => &shaders,
        };
        let runner_hash = value_hash(&runner.fingerprint(stage, current).unwrap());
        stamps.push((stage.id.clone(), input_hash, runner_hash));
    }

    let mut old = current.clone();
    let mut receipt = old.bundle.receipt.clone().unwrap();
    for (stage, input_hash, runner_hash) in stamps {
        let output = old.bundle.baked.outputs.iter_mut().find(|output| output.stage == stage).unwrap();
        output.input_hash = input_hash.clone();
        output.runner_hash = Some(runner_hash.clone());
        receipt.input_hashes.insert(stage.clone(), input_hash);
        receipt.input_hashes.insert(format!("runner:{stage}"), runner_hash);
    }
    for slot in &bundle.skin.slots {
        receipt.input_hashes.insert(format!("slot:{}", slot.id), value_hash(&legacy_slot_value(bundle, &slot.id)));
    }
    receipt.skin_hash = legacy_skin_hash(bundle);
    old.bundle.skin_hash = legacy_skin_hash(bundle);
    old.bundle.receipt = Some(receipt);
    old
}

#[test]
fn a_gain_a_few_ulps_off_keeps_its_stage_and_a_change_a_person_could_see_reruns_it() {
    let rig = Rig::new();
    let current = compiled(&rig);
    assert_eq!(rig.bake.runs.get(), 1);
    // 0.1 + 0.2 is 0.3 one ULP up: what another machine's arithmetic lands on.
    assert_eq!((0.1f64 + 0.2).to_bits(), 0.3f64.to_bits() + 1);

    for gain in [0.1 + 0.2, one_ulp_up(0.3), one_ulp_down(0.3)] {
        let (next, report) = compile(&current, &param("gain", json!(gain)), &rig.runners()).unwrap();
        assert_eq!(report.kept, ["shaders", "bake", "cutout"], "{gain:?}");
        assert_eq!(rig.bake.runs.get(), 1, "{gain:?}");
        assert_eq!(next.bundle.skin_hash, current.bundle.skin_hash, "{gain:?}");
        assert_eq!(input_hashes(&next), input_hashes(&current), "{gain:?}: the receipt of the same picture");
    }

    // The exact hash tells those apart; the stable one doesn't.
    let bake = current.bundle.skin.stages.iter().find(|stage| stage.id == "bake").unwrap();
    let at = |gain: f64| {
        let mut bundle = current.bundle.clone();
        bundle.config.params.entry(MAIN_NODE.to_string()).or_default().insert("gain".into(), json!(gain));
        bundle
    };
    let none = BTreeMap::new();
    assert_eq!(stage_input_hash(&at(0.3), bake, &none), stage_input_hash(&at(0.1 + 0.2), bake, &none));
    assert_ne!(legacy_stage_input_hash(&at(0.3), bake, &none), legacy_stage_input_hash(&at(0.1 + 0.2), bake, &none));
    assert_ne!(stage_input_hash(&at(0.3), bake, &none), legacy_stage_input_hash(&at(0.3), bake, &none), "two schemes, two hashes");

    // A fourth significant digit, the twelfth, and a plain new value all re-run the bake, only it.
    for (index, gain) in [0.3001, 0.300000000001, 0.31].into_iter().enumerate() {
        let (next, report) = compile(&current, &param("gain", json!(gain)), &rig.runners()).unwrap();
        assert_eq!(report.ran, ["bake"], "{gain}");
        assert_eq!(rig.bake.runs.get(), 2 + index as u32, "{gain}");
        assert_ne!(input_hashes(&next)["bake"], input_hashes(&current)["bake"], "{gain}");
        assert_eq!(input_hashes(&next)["cutout"], input_hashes(&current)["cutout"], "{gain}");
    }
}

#[test]
fn a_runner_reruns_for_a_new_model_or_setting_not_for_a_float_a_few_ulps_off() {
    let rig = Rig::new();
    let current = compiled(&rig);
    let near = Counting::new("bake-1", one_ulp_up(0.7));
    let (next, report) = compile(&current, &Remix::default(), &Runners::new().with("ml/bake", &near).with("ml/cutout", &rig.cutout)).unwrap();
    assert!(report.ran.is_empty(), "{report:?}");
    assert_eq!(near.runs.get(), 0);
    assert_eq!(input_hashes(&next)["runner:bake"], input_hashes(&current)["runner:bake"]);

    for other in [Counting::new("bake-2", 0.7), Counting::new("bake-1", 0.71)] {
        let (_, report) = compile(&current, &Remix::default(), &Runners::new().with("ml/bake", &other).with("ml/cutout", &rig.cutout)).unwrap();
        assert_eq!((report.ran.as_slice(), other.runs.get()), (["bake".to_string()].as_slice(), 1), "{}", other.model);
    }
}

#[test]
fn slot_payloads_stay_exact_so_a_ulp_or_an_integer_past_2_pow_53_reruns() {
    let rig = Rig::new();
    let current = compiled(&rig);
    let points = |data: Value| fill("points", SlotFill::Json(data));

    let (_, report) = compile(&current, &points(json!({ "xs": [0.3, 1.0e-7] })), &rig.runners()).unwrap();
    assert!(report.ran.is_empty(), "the same data is the same input");

    // A payload is data a stage reads whole, not a knob: one ULP is a different mesh.
    let (ulp, report) = compile(&current, &points(json!({ "xs": [0.1 + 0.2, 1.0e-7] })), &rig.runners()).unwrap();
    assert_eq!(report.ran, ["bake"]);
    assert_ne!(input_hashes(&ulp)["slot:points"], input_hashes(&current)["slot:points"]);

    // 2^53 + 1 has no f64; as a float it would be 2^53.
    let big = 9_007_199_254_740_993u64;
    assert_eq!(big as f64, (big - 1) as f64);
    let (first, report) = compile(&current, &points(json!({ "id": big })), &rig.runners()).unwrap();
    assert_eq!(report.ran, ["bake"]);
    let (second, report) = compile(&first, &points(json!({ "id": big - 1 })), &rig.runners()).unwrap();
    assert_eq!(report.ran, ["bake"]);
    assert_ne!(input_hashes(&first)["slot:points"], input_hashes(&second)["slot:points"]);
    assert_ne!(input_hashes(&first)["bake"], input_hashes(&second)["bake"]);
    assert_eq!(rig.bake.runs.get(), 4);

    // And the written bundle keeps it exact.
    let read = PackedBundle::from_bytes(&first.to_bytes(Container::Json).unwrap(), None, ReadLimits::default()).unwrap();
    assert_eq!(read, first);
    assert_eq!(read.bundle.config.slots["points"], SlotInputValue::Json { data: json!({ "id": big }) });
}

#[test]
fn a_bundle_from_before_stable_hashing_reads_writes_and_remixes() {
    let rig = Rig::new();
    let current = compiled(&rig);
    let old = downgraded(&current, &rig);
    assert_ne!(old.bundle.skin_hash, current.bundle.skin_hash, "the two schemes never share a hash");
    assert_ne!(output(&old.bundle, "bake").input_hash, output(&current.bundle, "bake").input_hash);

    // Written and read as it is, in either container, byte for byte again.
    for container in [Container::Json, Container::Zip] {
        let bytes = old.to_bytes(container).unwrap();
        let read = PackedBundle::from_bytes(&bytes, None, ReadLimits::default()).unwrap();
        assert_eq!(read, old, "{container:?}");
        assert_eq!(read.to_bytes(container).unwrap(), bytes, "{container:?}");
    }
    // A skinHash that is neither scheme's hash of the skin is still refused.
    let mut forged = old.clone();
    forged.bundle.skin_hash = content_hash(b"another skin");
    assert!(matches!(forged.to_bytes(Container::Json), Err(ExportError::Container(_))));

    let read = PackedBundle::from_bytes(&old.to_bytes(Container::Json).unwrap(), None, ReadLimits::default()).unwrap();
    // Its exact stamps still say what is current: a knob no stage reads needs no runner at all.
    let (remixed, report) = compile(&read, &param(&format!("{MAIN_NODE}/mode"), json!("hard edge")), &Runners::new()).unwrap();
    assert!(report.ran.is_empty(), "{report:?}");
    assert_eq!(report.kept, ["shaders", "bake", "cutout"]);

    // And it comes out restamped: the stable skinHash and input hashes, its receipt the same as a
    // fresh compile's for the same inputs.
    let bundle = &remixed.bundle;
    assert_eq!(bundle.skin_hash, skin_hash(bundle));
    assert_eq!(bundle.skin_hash, current.bundle.skin_hash);
    let receipt = bundle.receipt.as_ref().unwrap();
    assert_eq!(receipt.skin_hash, bundle.skin_hash);
    let mut upstream = BTreeMap::new();
    for stage in &bundle.skin.stages {
        let hash = stage_input_hash(bundle, stage, &upstream);
        upstream.insert(stage.id.clone(), hash.clone());
        assert_eq!(output(bundle, &stage.id).input_hash, hash, "{}", stage.id);
        assert_eq!(receipt.input_hashes[&stage.id], hash, "{}", stage.id);
        assert_eq!(hash, input_hashes(&current)[&stage.id], "{}", stage.id);
    }
    for slot in ["slot:points", "slot:headline"] {
        assert_eq!(receipt.input_hashes[slot], input_hashes(&current)[slot], "{slot}");
    }
    // The shader stage's runner is built in, so its runner hash is restamped now; an ML stage's once
    // a compile has its runner.
    assert_eq!(output(bundle, "shaders").runner_hash, output(&current.bundle, "shaders").runner_hash);
    assert_eq!(output(bundle, "bake").runner_hash, output(&old.bundle, "bake").runner_hash);
    let (restamped, report) = compile(&remixed, &Remix::default(), &rig.runners()).unwrap();
    assert!(report.ran.is_empty(), "{report:?}");
    assert_eq!((rig.bake.runs.get(), rig.cutout.runs.get()), (1, 1));
    assert_eq!(restamped.bundle.baked.outputs, current.bundle.baked.outputs);
    assert_eq!(input_hashes(&restamped), input_hashes(&current));

    // Restamped, a gain a few ULPs off is the same input, runner or not.
    let (_, report) = compile(&remixed, &param("gain", json!(0.1 + 0.2)), &Runners::new()).unwrap();
    assert_eq!(report.kept, ["shaders", "bake", "cutout"]);
    // Until then its stamps are exact, and exact tells a ULP apart: the bake needs its runner.
    assert_eq!(
        compile(&read, &param("gain", json!(0.1 + 0.2)), &Runners::new()).unwrap_err(),
        ExportError::NoRunner { stage: "bake".into() }
    );

    // A real change to the old bundle reruns what reads it, and only that.
    let headline = fill("headline", SlotFill::Text("Harbor".into()));
    assert_eq!(compile(&read, &headline, &Runners::new()).unwrap_err(), ExportError::NoRunner { stage: "cutout".into() });
    let (_, report) = compile(&read, &headline, &rig.runners()).unwrap();
    assert_eq!(report.ran, ["cutout"]);
    assert_eq!(report.kept, ["shaders", "bake"]);
}

#[test]
fn the_exact_hashes_are_the_ones_older_builds_wrote() {
    let rig = Rig::new();
    let current = compiled(&rig);
    let bundle = &current.bundle;
    let stage = |id: &str| bundle.skin.stages.iter().find(|stage| stage.id == id).unwrap();
    let none = BTreeMap::new();
    // The old formulas, written out: the same keys, each module's manifest by its exact hash.
    let modules: Map<String, Value> = bundle
        .skin
        .modules
        .iter()
        .map(|(id, module)| (id.clone(), Value::from(value_hash(&serde_json::to_value(module).unwrap()))))
        .collect();

    let shaders = value_hash(&json!({
        "stage": serde_json::to_value(stage("shaders")).unwrap(),
        "slots": {},
        "params": {},
        "after": {},
        "modules": modules.clone(),
        "platforms": serde_json::to_value(&bundle.baked.platforms).unwrap(),
    }));
    assert_eq!(legacy_stage_input_hash(bundle, stage("shaders"), &none), shaders);

    let bake = value_hash(&json!({
        "stage": serde_json::to_value(stage("bake")).unwrap(),
        "slots": { "points": serde_json::to_value(&bundle.config.slots["points"]).unwrap() },
        "params": { "main/gain": 0.3 },
        "after": {},
        "modules": modules.clone(),
    }));
    assert_eq!(legacy_stage_input_hash(bundle, stage("bake"), &none), bake);

    let wgsl = bundle.baked.shaders["glow"].targets.wgsl.as_deref().unwrap();
    let skin = json!({
        "skin": serde_json::to_value(&bundle.skin).unwrap(),
        "sources": { "glow": content_hash(wgsl.as_bytes()) },
    });
    assert_eq!(legacy_skin_hash(bundle), value_hash(&skin));
    // The stable skinHash hashes that same document, in its own scheme.
    assert_eq!(skin_hash(bundle), stable_value_hash(&skin));
    assert_eq!(bundle.skin_hash, skin_hash(bundle));
}

/// A stand-in for a model stage that makes one asset: its model's `makes`, then the content hash of
/// each asset the stages it runs after made. New bytes upstream are new bytes here; a new model that
/// makes what the old one made leaves the output as it was.
struct Making {
    model: &'static str,
    makes: &'static [u8],
    runs: Cell<u32>,
}

impl Making {
    fn new(model: &'static str, makes: &'static [u8]) -> Making {
        Making { model, makes, runs: Cell::new(0) }
    }
}

impl StageRunner for Making {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<Value> {
        Ok(json!({ "model": self.model }))
    }

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> dotwork_compiler::export::Result<StageOutput> {
        self.runs.set(self.runs.get() + 1);
        let baked = &packed.bundle.baked;
        let mut bytes = self.makes.to_vec();
        for output in baked.outputs.iter().filter(|output| stage.after.contains(&output.stage)) {
            for key in &output.assets {
                bytes.extend_from_slice(baked.assets[key].hash.as_bytes());
            }
        }
        let asset = NewAsset { mime_type: "application/octet-stream".into(), bytes, preload: None, scene: None };
        Ok(StageOutput { assets: vec![asset], ..StageOutput::default() })
    }
}

/// The glow web bundle plus three model stages in a chain: `mask`, `matte` after it, `plate` after
/// that. None reads a slot or a param, so a remix never changes their declared inputs.
fn chained() -> PackedBundle {
    let options = BuildOptions { platforms: parse_platforms("web").unwrap(), ..BuildOptions::default() };
    let mut base = bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new()).unwrap().0;
    let mut after: Vec<String> = Vec::new();
    for id in ["mask", "matte", "plate"] {
        base.bundle.skin.stages.push(StageSpec {
            id: id.into(),
            tier: CostTier::Rebake,
            node: None,
            after: after.clone(),
            slots: Vec::new(),
            params: Vec::new(),
            run: Some(format!("ml/{id}")),
            unknown: Map::new(),
        });
        after = vec![id.to_string()];
    }
    base.rehash_skin();
    base
}

/// The first models of [`chained`]'s stages.
struct Chain {
    mask: Making,
    matte: Making,
    plate: Making,
}

impl Chain {
    fn new() -> Chain {
        Chain {
            mask: Making::new("mask-1", b"mask-1"),
            matte: Making::new("matte-1", b"matte-1"),
            plate: Making::new("plate-1", b"plate-1"),
        }
    }

    fn runners(&self) -> Runners<'_> {
        self.with_mask(&self.mask)
    }

    /// These runners, with another model for the mask.
    fn with_mask<'r>(&'r self, mask: &'r Making) -> Runners<'r> {
        Runners::new().with("ml/mask", mask).with("ml/matte", &self.matte).with("ml/plate", &self.plate)
    }
}

/// [`chained`] compiled with the chain's first models, written to a ZIP and read back.
fn chain_compiled(chain: &Chain) -> PackedBundle {
    let (packed, report) = compile(&chained(), &Remix::default(), &chain.runners()).unwrap();
    assert_eq!(report.ran, ["mask", "matte", "plate"]);
    assert_eq!(report.kept, ["shaders"]);
    persisted(&packed, Container::Zip)
}

fn persisted(packed: &PackedBundle, container: Container) -> PackedBundle {
    PackedBundle::from_bytes(&packed.to_bytes(container).unwrap(), None, ReadLimits::default()).unwrap()
}

/// The content hash of the one asset a stage of [`chained`] made.
fn made(packed: &PackedBundle, stage: &str) -> String {
    let key = &output(&packed.bundle, stage).assets[0];
    packed.bundle.baked.assets[key].hash.clone()
}

#[test]
fn a_new_upstream_model_that_makes_new_bytes_reruns_every_stage_after_it_in_order() {
    let chain = Chain::new();
    let first = chain_compiled(&chain);

    // Only the mask's model is new. Every stage's declared inputs are what they were, so each input
    // hash matches its output's; what the matte and the plate read is new all the same.
    let mask = Making::new("mask-2", b"mask-2");
    let runners = chain.with_mask(&mask);
    let (next, report) = compile(&first, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, ["mask", "matte", "plate"], "each after the one it reads");
    assert_eq!(report.kept, ["shaders"]);
    assert_eq!((mask.runs.get(), chain.matte.runs.get(), chain.plate.runs.get()), (1, 2, 2));
    for stage in ["mask", "matte", "plate"] {
        assert_eq!(input_hashes(&next)[stage], input_hashes(&first)[stage], "{stage}: the same declared inputs");
        assert_eq!(output(&next.bundle, stage).input_hash, output(&first.bundle, stage).input_hash, "{stage}");
        assert_ne!(made(&next, stage), made(&first, stage), "{stage}: made from the new mask");
    }
    assert_ne!(input_hashes(&next)["runner:mask"], input_hashes(&first)["runner:mask"]);
    for stage in ["runner:matte", "runner:plate"] {
        assert_eq!(input_hashes(&next)[stage], input_hashes(&first)[stage], "{stage}");
    }

    // Written and read back, the result is current: nothing runs, with these runners or with none.
    let runs = (mask.runs.get(), chain.matte.runs.get(), chain.plate.runs.get());
    for container in [Container::Json, Container::Zip] {
        let read = persisted(&next, container);
        for runners in [chain.with_mask(&mask), Runners::new()] {
            let (again, report) = compile(&read, &Remix::default(), &runners).unwrap();
            assert!(report.ran.is_empty(), "{container:?}: {report:?}");
            assert_eq!(report.kept, ["shaders", "mask", "matte", "plate"], "{container:?}");
            assert_eq!(again.bundle.baked.outputs, next.bundle.baked.outputs, "{container:?}");
            assert_eq!(input_hashes(&again), input_hashes(&next), "{container:?}");
        }
    }
    assert_eq!((mask.runs.get(), chain.matte.runs.get(), chain.plate.runs.get()), runs);

    // A stage after new bytes is stale: without its runner the compile says so rather than keep it.
    assert_eq!(
        compile(&first, &Remix::default(), &Runners::new().with("ml/mask", &mask)).unwrap_err(),
        ExportError::NoRunner { stage: "matte".into() }
    );
}

#[test]
fn an_upstream_model_that_makes_the_same_bytes_keeps_the_stages_after_it() {
    let chain = Chain::new();
    let first = chain_compiled(&chain);

    // A new mask model that agrees with the old one: it runs, and makes what was there.
    let mask = Making::new("mask-2", b"mask-1");
    let (next, report) = compile(&first, &Remix::default(), &chain.with_mask(&mask)).unwrap();
    assert_eq!(report.ran, ["mask"]);
    assert_eq!(report.kept, ["shaders", "matte", "plate"]);
    assert_eq!((mask.runs.get(), chain.matte.runs.get(), chain.plate.runs.get()), (1, 1, 1));
    assert_eq!(made(&next, "mask"), made(&first, "mask"));
    assert_ne!(input_hashes(&next)["runner:mask"], input_hashes(&first)["runner:mask"]);
    for stage in ["matte", "plate"] {
        assert_eq!(output(&next.bundle, stage), output(&first.bundle, stage), "{stage}");
    }
    // So the stages after it need no runner.
    let (_, report) = compile(&first, &Remix::default(), &Runners::new().with("ml/mask", &mask)).unwrap();
    assert_eq!(report.ran, ["mask"]);

    // Down the chain the same holds: a new matte model that agrees re-runs the matte alone, one that
    // doesn't re-runs the plate after it too, and the mask, current, never.
    let next = persisted(&next, Container::Json);
    let agrees = Making::new("matte-2", b"matte-1");
    let runners = Runners::new().with("ml/mask", &mask).with("ml/matte", &agrees).with("ml/plate", &chain.plate);
    let (_, report) = compile(&next, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, ["matte"]);
    assert_eq!(report.kept, ["shaders", "mask", "plate"]);
    let differs = Making::new("matte-2", b"matte-2");
    let runners = Runners::new().with("ml/mask", &mask).with("ml/matte", &differs).with("ml/plate", &chain.plate);
    let (_, report) = compile(&next, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, ["matte", "plate"]);
    assert_eq!(report.kept, ["shaders", "mask"]);
    assert_eq!((mask.runs.get(), chain.plate.runs.get()), (2, 2));
}
