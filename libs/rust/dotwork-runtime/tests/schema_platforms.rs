//! Shader targets per platform (fourthplaces/dotwork#1, the mobile addendum): SPIR-V beside WGSL,
//! GLSL ES 3.00 and MSL, inline words or a content-addressed little-endian asset; the platforms a
//! bundle was compiled for, checked by `problems()`; per-target hashes in the receipt. Bundles and
//! shaders from before any of this read and write back unchanged.

mod common;

use dotwork_runtime::schema::{
    DotworkBundle, ModuleManifest, Platform, RenderReceipt, ShaderTarget, ShaderTargets, SpirvAsset, SpirvTarget,
    ANDROID_GLSL_PRECISION, SPIRV_MAGIC, SPIRV_MIME_TYPE,
};
use serde_json::{json, Value};

/// The smallest SPIR-V header: magic, version 1.0, generator, bound, schema.
const HEADER: [u32; 5] = [SPIRV_MAGIC, 0x0001_0000, 0, 1, 0];

fn bundle(baked: Value) -> DotworkBundle {
    let mut bundle: DotworkBundle = serde_json::from_value(json!({
        "format": "dotwork.bundle", "version": 1, "runtimeClass": "sandboxed-gpu", "skinHash": "sha256:skin",
        "skin": { "document": { "schema": "render-document/v2", "id": "d",
            "nodes": [{ "id": "main", "module": "specks-wgsl", "params": {} }], "output": { "node": "main", "port": "out" } } },
        "baked": baked
    }))
    .unwrap();
    let path = common::modules_dir().join("specks-wgsl").join("module.json");
    bundle.skin.modules.insert("specks-wgsl".into(), ModuleManifest::from_json(&common::read(&path)).unwrap());
    bundle
}

fn glsl(precise: bool) -> String {
    let lines = if precise { ANDROID_GLSL_PRECISION.join("\n") } else { "precision mediump float;".to_string() };
    format!("#version 300 es\n\n{lines}\nvoid main() {{}}\n")
}

#[test]
fn spirv_reads_as_words_or_an_asset_and_writes_back() {
    let words: ShaderTargets = serde_json::from_value(json!({ "wgsl": "fn f() {}", "spirv": HEADER })).unwrap();
    assert_eq!(words.spirv, Some(SpirvTarget::Words(HEADER.to_vec())));
    assert_eq!(serde_json::to_value(&words).unwrap()["spirv"], json!(HEADER));

    let asset: ShaderTargets =
        serde_json::from_value(json!({ "spirv": { "asset": "sha256:abc", "words": 5, "stage": "fragment" } })).unwrap();
    let Some(SpirvTarget::Asset(SpirvAsset { asset: key, words: Some(5), unknown })) = &asset.spirv else {
        panic!("{asset:?}")
    };
    assert_eq!((key.as_str(), &unknown["stage"]), ("sha256:abc", &json!("fragment")));

    // A shape this build doesn't know is kept as written; so is any other target.
    let odd = json!({ "spirv": "base64?", "dxil": [1, 2] });
    let other: ShaderTargets = serde_json::from_value(odd.clone()).unwrap();
    assert_eq!(serde_json::to_value(&other).unwrap(), odd);
    // A shader from before SPIR-V writes back without it.
    let old = json!({ "wgsl": "a", "metal_msl": "b", "glsl_es300": "c" });
    assert_eq!(serde_json::to_value(serde_json::from_value::<ShaderTargets>(old.clone()).unwrap()).unwrap(), old);
}

#[test]
fn spirv_bytes_are_little_endian_words() {
    let bytes = SpirvTarget::words_to_bytes(&HEADER);
    assert_eq!(&bytes[..4], &[0x03, 0x02, 0x23, 0x07]);
    assert_eq!(SpirvTarget::bytes_to_words(&bytes).unwrap(), HEADER);
    assert!(SpirvTarget::bytes_to_words(&bytes[..19]).unwrap_err().contains("whole number of 4-byte words"));
    assert!(SpirvTarget::bytes_to_words(&bytes[..16]).unwrap_err().contains("five-word header"));
    let big_endian: Vec<u8> = HEADER.iter().flat_map(|word| word.to_be_bytes()).collect();
    assert!(SpirvTarget::bytes_to_words(&big_endian).unwrap_err().contains("0x03022307"));
}

#[test]
fn each_platform_needs_its_shader_targets() {
    assert_eq!(Platform::Web.shader_targets().unwrap(), [ShaderTarget::Wgsl, ShaderTarget::GlslEs300]);
    assert_eq!(Platform::Ios.shader_targets().unwrap(), [ShaderTarget::MetalMsl]);
    assert_eq!(Platform::Android.shader_targets().unwrap(), [ShaderTarget::Spirv, ShaderTarget::GlslEs300]);

    let spirv_hash = "sha256:spv";
    let complete = bundle(json!({
        "platforms": ["web", "ios", "android"],
        "shaders": { "specks-wgsl": { "targets": {
            "wgsl": "fn f() {}", "glsl_es300": glsl(true), "metal_msl": "kernel", "spirv": { "asset": spirv_hash, "words": 5 }
        }, "entry_points": ["fs_main"] } },
        "assets": { spirv_hash: { "mimeType": SPIRV_MIME_TYPE, "hash": spirv_hash, "dataBase64": "AwIjBw==" } }
    }));
    assert_eq!(complete.problems(), Vec::<String>::new());

    let missing = bundle(json!({
        "platforms": ["android", "tvos"],
        "shaders": { "specks-wgsl": { "targets": { "wgsl": "fn f() {}", "glsl_es300": glsl(false) } } }
    }));
    assert_eq!(
        missing.problems(),
        [
            "Module \"specks-wgsl\" has no spirv shader, which the android platform needs.",
            "Module \"specks-wgsl\"'s glsl_es300 doesn't declare `precision highp float;`, which the android platform needs.",
            "Module \"specks-wgsl\"'s glsl_es300 doesn't declare `precision highp int;`, which the android platform needs.",
            "Platform \"tvos\" isn't one this build compiles for; use web, ios, android.",
        ]
    );

    let dangling = bundle(json!({
        "shaders": {
            "specks-wgsl": { "targets": { "spirv": { "asset": "gone" } } },
            "other": { "targets": { "spirv": { "asset": "png" } } },
            "short": { "targets": { "spirv": [SPIRV_MAGIC] } }
        },
        "assets": { "png": { "mimeType": "image/png", "hash": "sha256:p", "dataBase64": "AA==" } }
    }));
    assert_eq!(
        dangling.problems(),
        [
            "Module \"other\"'s spirv asset \"png\" is image/png; a SPIR-V asset is application/spirv.",
            "Module \"short\"'s spirv: A SPIR-V module has a five-word header; this one has 1 words.",
            "Module \"specks-wgsl\"'s spirv is asset \"gone\", which isn't in baked.assets.",
        ]
    );
}

#[test]
fn receipts_carry_per_target_shader_hashes() {
    let receipt: RenderReceipt = serde_json::from_value(json!({
        "skinHash": "sha256:skin",
        "platforms": ["web", "android"],
        "shaderHashes": { "specks-wgsl": { "wgsl": "sha256:a", "spirv": "sha256:b" } }
    }))
    .unwrap();
    assert_eq!(receipt.platforms, [Platform::Web, Platform::Android]);
    assert_eq!(receipt.shader_hashes["specks-wgsl"]["spirv"], "sha256:b");
    // A receipt from before platforms writes back without the new keys.
    let old = json!({ "skinHash": "sha256:skin", "diceLedger": {}, "inputHashes": {} });
    assert_eq!(serde_json::to_value(serde_json::from_value::<RenderReceipt>(old.clone()).unwrap()).unwrap(), old);
}
