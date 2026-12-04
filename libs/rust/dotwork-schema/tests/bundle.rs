//! The closed `.dotwork` bundle: skin (DAG, modules, slots, stages), config and baked outputs read and
//! write back, keep what they don't know, and `problems()` names every way a bundle isn't closed.

mod common;

use dotwork_schema::{
    BundleAsset, CostTier, DocumentEdge, DotworkBundle, ModuleManifest, ParamValue, PortRef, Preload, RuntimeClass,
    SlotInputValue, SlotKind, DOTWORK_FORMAT,
};
use serde_json::json;

/// A bundle that is closed: two wgsl modules (specks under tide), an image slot cut out in the
/// `prepare` stage and a `rebake` stage after it, a config tuned on it and the baked outputs.
const BUNDLE: &str = r##"{
  "format": "dotwork.bundle",
  "version": 1,
  "runtimeClass": "sandboxed-gpu",
  "skinHash": "sha256:skin",
  "skin": {
    "document": {
      "schema": "render-document/v2",
      "id": "tide-poster",
      "nodes": [
        { "id": "base", "module": "specks-wgsl", "params": {} },
        { "id": "main", "module": "tide-wgsl", "params": { "bands": 12 }, "preset": "amber-indigo" }
      ],
      "edges": [{ "from": { "node": "base", "port": "out" }, "to": { "node": "main", "port": "scroll" } }],
      "output": { "node": "main", "port": "out" },
      "interface": {
        "params": [{ "id": "bands", "label": "Bands", "target": { "node": "main", "param": "bands" } }],
        "roles": [{ "role": "accent", "targets": [{ "node": "main", "param": "top" }] }],
        "slots": [{ "id": "photo", "kind": "image", "target": { "node": "base", "port": "photo" } }]
      },
      "scenes": [{ "id": "calm", "body": { "kind": "overrides", "params": { "main": { "wobble": 0.2 } } } }]
    },
    "slots": [
      { "id": "photo", "kind": "image", "label": "Photo", "target": { "node": "base", "port": "photo" },
        "accepts": ["person"], "requiresCutout": true, "fallback": "poster", "costEstimate": { "tier": "prepare", "ms": 900 } },
      { "id": "headline", "kind": "text", "minChars": 3, "maxChars": 40, "fallback": "TIDE" }
    ],
    "stages": [
      { "id": "cutout", "tier": "prepare", "slots": ["photo"] },
      { "id": "bake", "tier": "rebake", "node": "main", "after": ["cutout"], "params": [{ "node": "main", "param": "bands" }] }
    ]
  },
  "config": {
    "params": { "main": { "bands": 12, "wobble": 0.4 } },
    "roles": { "accent": "#ffd1dc" },
    "scene": "calm",
    "states": { "main": { "motion": "raised" } },
    "transition": { "curve": "spring(0.3)", "duration": 0.6 },
    "locks": [{ "node": "main", "param": "top" }],
    "seed": "a1",
    "slots": { "photo": { "kind": "asset", "hash": "sha256:photo" }, "headline": { "kind": "text", "text": "Low tide" } }
  },
  "baked": {
    "outputs": [
      { "id": "cutout-1", "stage": "cutout", "inputHash": "sha256:in1", "assets": ["mask"] },
      { "id": "bake-1", "stage": "bake", "inputHash": "sha256:in2", "shaders": ["tide-wgsl"] }
    ],
    "shaders": { "tide-wgsl": { "targets": { "wgsl": "@fragment fn fs_main() {}" }, "entry_points": ["fs_main"] } },
    "assets": {
      "mask": { "mimeType": "image/png", "hash": "sha256:mask", "chunk": "tide.dotwork.assets/mask.png", "bytes": 1024, "preload": "initial" },
      "poster": { "mimeType": "image/webp", "hash": "sha256:poster", "dataBase64": "UklGRg==", "preload": "lazy", "scene": "calm" }
    },
    "poster": "poster"
  },
  "receipt": {
    "seed": "a1",
    "skinHash": "sha256:skin",
    "diceLedger": { "main": { "bands": { "param": "bands", "value": { "kind": "float", "value": 12 }, "explored_outside_sweet": false } } },
    "inputHashes": { "photo": "sha256:photo" },
    "gpuMs": 3.5
  }
}"##;

fn module(folder: &str) -> ModuleManifest {
    ModuleManifest::from_json(&common::read(&common::modules_dir().join(folder).join("module.json"))).unwrap()
}

fn valid() -> DotworkBundle {
    let mut bundle = DotworkBundle::from_json(BUNDLE).unwrap();
    bundle.skin.modules.insert("specks-wgsl".to_string(), module("specks-wgsl"));
    bundle.skin.modules.insert("tide-wgsl".to_string(), module("tide-wgsl"));
    bundle
}

fn asset(value: serde_json::Value) -> BundleAsset {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_closed_bundle_has_no_problems_and_round_trips() {
    let bundle = valid();
    assert_eq!(bundle.problems(), Vec::<String>::new());
    assert_eq!(bundle.format, DOTWORK_FORMAT);
    assert_eq!(bundle.runtime_class, RuntimeClass::SandboxedGpu);
    assert_eq!(bundle.skin.slots[0].kind, SlotKind::Image);
    assert_eq!(bundle.skin.slots[0].cost_estimate.as_ref().unwrap().tier, CostTier::Prepare);
    assert_eq!(bundle.skin.stages[1].after, ["cutout"]);
    assert_eq!(bundle.config.slots["headline"], SlotInputValue::Text { text: "Low tide".into() });
    assert_eq!(bundle.config.slots["photo"], SlotInputValue::Asset { hash: "sha256:photo".into() });
    assert_eq!(bundle.baked.assets["mask"].preload, Some(Preload::Initial));
    let roll = &bundle.receipt.as_ref().unwrap().dice_ledger["main"]["bands"];
    assert_eq!(roll.value, ParamValue::Float(12.0));

    let text = bundle.to_json();
    // Top-level keys are camelCase; the embedded document and shaders keep their own keys.
    for key in ["\"runtimeClass\"", "\"skinHash\"", "\"inputHash\"", "\"mimeType\"", "\"entry_points\"", "\"explored_outside_sweet\""] {
        assert!(text.contains(key), "{key} in {text}");
    }
    let again = DotworkBundle::from_json(&text).unwrap();
    assert_eq!(again, bundle);
    // The modules inside keep their presets in order.
    let presets: Vec<&str> = again.skin.modules["tide-wgsl"].presets.keys().collect();
    assert_eq!(presets, ["amber-indigo", "emerald-mist", "blush-plum"]);
}

#[test]
fn a_bundle_written_by_hand_writes_back_what_it_read() {
    let bundle = DotworkBundle::from_json(BUNDLE).unwrap();
    let raw: serde_json::Value = serde_json::from_str(BUNDLE).unwrap();
    let mut written = serde_json::to_value(&bundle).unwrap();
    // Collections the file left out are written empty.
    written["skin"].as_object_mut().unwrap().remove("modules");
    for (path, key) in [("document", "cues"), ("document", "drivers")] {
        written["skin"][path].as_object_mut().unwrap().remove(key);
    }
    for (index, keys) in [(0usize, &["after", "params"][..]), (1, &["slots"][..])] {
        for key in keys {
            written["skin"]["stages"][index].as_object_mut().unwrap().remove(*key);
        }
    }
    written["skin"]["document"]["interface"].as_object_mut().unwrap().remove("cues");
    written["skin"]["document"]["interface"].as_object_mut().unwrap().remove("drivers");
    written["baked"]["outputs"][0].as_object_mut().unwrap().remove("shaders");
    written["baked"]["outputs"][1].as_object_mut().unwrap().remove("assets");
    written["skin"]["document"]["nodes"][0].as_object_mut().unwrap();
    common::assert_same_json(&written, &raw);
}

#[test]
fn unknown_keys_ride_along_at_every_level() {
    let mut raw: serde_json::Value = serde_json::from_str(BUNDLE).unwrap();
    raw["signature"] = json!({ "alg": "ed25519", "by": "press" });
    raw["skin"]["notes"] = json!("from the studio");
    raw["skin"]["slots"][0]["aspect"] = json!([4, 5]);
    raw["skin"]["stages"][0]["gpu"] = json!("any");
    raw["config"]["mood"] = json!("quiet");
    raw["baked"]["cdn"] = json!("https://example.invalid/");
    raw["baked"]["assets"]["mask"]["etag"] = json!("w/1");
    raw["receipt"]["host"] = json!("player/2");
    raw["receipt"]["diceLedger"]["main"]["bands"]["rolls"] = json!(3);
    let bundle = DotworkBundle::from_json(&raw.to_string()).unwrap();
    assert_eq!(bundle.unknown["signature"], json!({ "alg": "ed25519", "by": "press" }));
    assert_eq!(bundle.skin.unknown["notes"], json!("from the studio"));
    assert_eq!(bundle.skin.slots[0].unknown["aspect"], json!([4, 5]));
    assert_eq!(bundle.skin.stages[0].unknown["gpu"], json!("any"));
    assert_eq!(bundle.config.unknown["mood"], json!("quiet"));
    assert_eq!(bundle.baked.unknown["cdn"], json!("https://example.invalid/"));
    assert_eq!(bundle.baked.assets["mask"].unknown["etag"], json!("w/1"));
    let receipt = bundle.receipt.as_ref().unwrap();
    assert_eq!(receipt.unknown["host"], json!("player/2"));
    assert_eq!(receipt.dice_ledger["main"]["bands"].unknown["rolls"], json!(3));
    assert_eq!(DotworkBundle::from_json(&bundle.to_json()).unwrap(), bundle);
    // A newer runtime class reads, and is named.
    raw["runtimeClass"] = json!("native-gpu");
    let newer = DotworkBundle::from_json(&raw.to_string()).unwrap();
    assert_eq!(newer.runtime_class, RuntimeClass::Other("native-gpu".into()));
}

#[test]
fn the_header_and_runtime_class_are_checked() {
    let mut bundle = valid();
    bundle.format = "zip".into();
    bundle.version = 2;
    bundle.runtime_class = RuntimeClass::Other("native-gpu".into());
    bundle.skin_hash = " ".into();
    assert_eq!(
        bundle.problems(),
        [
            "The bundle's format is \"zip\"; a .dotwork bundle says \"dotwork.bundle\".",
            "This bundle was written by a newer Dotwork (bundle version 2). This build reads version 1.",
            "Runtime class \"native-gpu\" isn't one this build can run; use sandboxed-gpu, brushwork, web-frame.",
            "The bundle has no skinHash.",
        ]
    );
    // format and version may be left out.
    let bare: serde_json::Value = serde_json::from_str(BUNDLE).unwrap();
    let mut fields = bare.as_object().unwrap().clone();
    fields.remove("format");
    fields.remove("version");
    let bundle = DotworkBundle::from_json(&serde_json::Value::Object(fields).to_string()).unwrap();
    assert_eq!((bundle.format.as_str(), bundle.version), (DOTWORK_FORMAT, 1));
}

#[test]
fn the_skin_is_a_dag_of_modules_it_carries() {
    let mut looped = valid();
    looped.skin.document.edges.push(DocumentEdge {
        from: PortRef::new("main", "out"),
        to: PortRef::new("base", "photo"),
        ..DocumentEdge::default()
    });
    assert_eq!(looped.problems(), ["The skin's nodes form a loop through \"base\", \"main\"; a skin is a DAG."]);

    let mut missing = valid();
    missing.skin.modules.remove("specks-wgsl");
    assert_eq!(missing.problems(), ["Node \"base\" uses module \"specks-wgsl\", which the skin doesn't include."]);

    let mut dangling = valid();
    dangling.skin.document.edges.push(DocumentEdge {
        from: PortRef::new("ghost", "out"),
        to: PortRef::new("main", "scroll"),
        ..DocumentEdge::default()
    });
    dangling.skin.document.output = PortRef::new("nowhere", "out");
    dangling.skin.document.interface.params[0].target.param = "sparkle".into();
    assert_eq!(
        dangling.problems(),
        [
            "Edge from \"ghost\" to \"main\": there's no node \"ghost\".",
            "The skin's output is node \"nowhere\", which isn't in the skin.",
            "Public param \"bands\" points at \"sparkle\" on node \"main\", which module \"tide-wgsl\" doesn't have.",
        ]
    );
}

#[test]
fn only_a_web_frame_bundle_runs_code() {
    let mut plugin = valid();
    plugin.skin.modules.insert("layerthing-poster".into(), module("poster"));
    plugin.skin.document.nodes.push(serde_json::from_value(json!({ "id": "type", "module": "layerthing-poster" })).unwrap());
    plugin.baked.assets.insert(
        "player".into(),
        asset(json!({ "mimeType": "text/javascript; charset=utf-8", "hash": "sha256:js", "chunk": "player.js" })),
    );
    plugin.baked.assets.insert("art".into(), asset(json!({ "mimeType": "image/svg+xml", "hash": "sha256:svg", "chunk": "art.svg" })));
    assert_eq!(
        plugin.problems(),
        [
            "Module \"layerthing-poster\" has no wgsl target, so a sandboxed-gpu bundle can't run it; use runtimeClass web-frame.",
            "Asset \"art\" is image/svg+xml; only a web-frame bundle may carry scripts or pages.",
            "Asset \"player\" is text/javascript; charset=utf-8; only a web-frame bundle may carry scripts or pages.",
        ]
    );
    // brushwork runs no scripts either, but needn't be wgsl.
    plugin.runtime_class = RuntimeClass::Brushwork;
    assert_eq!(plugin.problems().len(), 2);
    plugin.runtime_class = RuntimeClass::WebFrame;
    assert_eq!(plugin.problems(), Vec::<String>::new());
}

#[test]
fn assets_are_inline_or_chunks_inside_the_bundle() {
    let mut bundle = valid();
    bundle.baked.assets.insert("escape".into(), asset(json!({ "mimeType": "image/png", "hash": "sha256:e", "chunk": "../secrets.png" })));
    bundle.baked.assets.insert("rooted".into(), asset(json!({ "mimeType": "image/png", "hash": "sha256:r", "chunk": "/etc/x.png" })));
    bundle.baked.assets.insert(
        "both".into(),
        asset(json!({ "mimeType": "image/png", "hash": "sha256:b", "chunk": "b.png", "dataBase64": "AA==" })),
    );
    bundle.baked.assets.insert("neither".into(), asset(json!({ "mimeType": "image/png", "hash": "" })));
    bundle.baked.poster = Some("missing".into());
    bundle.baked.outputs[0].assets.push("gone".into());
    bundle.baked.outputs[1].stage = "polish".into();
    assert_eq!(
        bundle.problems(),
        [
            "Baked output \"cutout-1\" lists asset \"gone\", which isn't in baked.assets.",
            "Baked output \"bake-1\" comes from stage \"polish\", which isn't a stage.",
            "The poster \"missing\" isn't in baked.assets.",
            "Asset \"both\" needs exactly one of dataBase64 or chunk.",
            "Asset \"escape\" has chunk \"../secrets.png\"; a chunk is a relative path inside the bundle.",
            "Asset \"neither\" needs exactly one of dataBase64 or chunk.",
            "Asset \"neither\" has no hash.",
            "Asset \"rooted\" has chunk \"/etc/x.png\"; a chunk is a relative path inside the bundle.",
        ]
    );
}

#[test]
fn stages_run_in_tier_order_on_what_exists() {
    let mut bundle = valid();
    bundle.skin.stages[1].after.push("nope".into());
    bundle.skin.stages[1].slots.push("video".into());
    assert_eq!(
        bundle.problems(),
        [
            "Stage \"bake\" runs after \"nope\", which isn't a stage.",
            "Stage \"bake\" reads slot \"video\", which isn't a slot.",
        ]
    );

    let mut backwards = valid();
    backwards.skin.stages[0].after.push("bake".into());
    assert_eq!(
        backwards.problems(),
        [
            "Stage \"cutout\" (prepare) runs after \"bake\" (rebake), a later stage of the pipeline.",
            "The skin's stages form a loop through \"bake\", \"cutout\".",
        ]
    );

    let mut slots = valid();
    slots.skin.slots[1].min_chars = Some(50);
    slots.skin.slots[0].target = Some(PortRef::new("ghost", "photo"));
    slots.skin.slots[0].fallback = Some("nothing".into());
    assert_eq!(
        slots.problems(),
        [
            "Slot \"photo\" feeds node \"ghost\", which isn't in the skin.",
            "Slot \"headline\": minChars 50 is above maxChars 40.",
            "Slot \"photo\" falls back to asset \"nothing\", which isn't in baked.assets.",
        ]
    );
}

#[test]
fn the_config_only_names_what_the_skin_has() {
    let mut bundle = valid();
    bundle.config.scene = Some("stormy".into());
    bundle.config.roles.insert("glow".into(), "#ffffff".into());
    bundle.config.slots.insert("video".into(), SlotInputValue::Clear);
    bundle.config.params.get_mut("main").unwrap().insert("sparkle".into(), json!(1));
    bundle.config.states.insert("ghost".into(), Default::default());
    assert_eq!(
        bundle.problems(),
        [
            "The config points at \"sparkle\" on node \"main\", which module \"tide-wgsl\" doesn't have.",
            "The config's scene \"stormy\" isn't a scene of the skin.",
            "The config sets states on node \"ghost\", which isn't in the skin.",
            "The config sets role \"glow\", which the skin's interface doesn't declare.",
            "The config fills slot \"video\", which isn't a slot.",
        ]
    );
}
