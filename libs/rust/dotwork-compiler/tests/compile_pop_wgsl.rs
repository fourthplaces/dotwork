use std::fs;
use std::path::PathBuf;

use dotwork_compiler::shader::{compile_wgsl, HostLayout, TargetSet, WgslInput, WgslMode};
use dotwork_runtime::schema::{upgrade_legacy_module_json, ModuleManifest};
use serde_json::json;

#[test]
fn pop_wgsl_compiles_and_matches_compiled_assets() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repo root");
    let module_dir = repo_root.join("libs/render-host/assets/modules/pop");
    let compiled_dir = repo_root.join("libs/render-host/assets/compiled/pop");
    let spices_dir = repo_root.join("libs/spices");

    let raw_manifest = fs::read_to_string(module_dir.join("module.json")).expect("read pop module.json");
    let upgraded = upgrade_legacy_module_json(&raw_manifest).expect("upgrade pop module.json");
    let manifest: ModuleManifest = serde_json::from_str(&upgraded).expect("parse pop ModuleManifest");
    let host = HostLayout::from_manifest(&manifest).expect("pop HostLayout");

    let wgsl_src = fs::read_to_string(module_dir.join("shaders/pop.wgsl")).expect("read pop.wgsl");
    let libs = vec!["dw::hash".to_string(), "dw::noise".to_string()];

    let compiled = compile_wgsl(&WgslInput {
        source: &wgsl_src,
        label: "shaders/pop.wgsl",
        libs: &libs,
        host: Some(&host),
        module_dir: Some(&module_dir),
        spices_dir: Some(&spices_dir),
        files: None,
        mode: WgslMode::Kernel,
        targets: TargetSet::ALL,
    })
    .expect("compile pop.wgsl");

    let glsl = compiled.glsl_es300.as_deref().expect("glsl_es300");
    let msl = compiled.metal_msl.as_deref().expect("metal_msl");
    let wgsl = compiled.wgsl.as_str();

    assert!(glsl.contains("FrameUniforms_block_0Fragment"), "GLSL missing FrameUniforms UBO");
    assert!(glsl.contains("Params_block_1Fragment"), "GLSL missing Params UBO");
    assert!(wgsl.contains("vs_main") && wgsl.contains("fs_main"), "WGSL missing entry points");
    assert!(msl.contains("fs_main"), "MSL missing fs_main");

    let bundle_json = serde_json::to_string_pretty(&json!({
        "targets": {
            "glsl_es300": glsl,
            "metal_msl": msl,
            "wgsl": wgsl,
        },
        "entry_points": ["vs_main", "fs_main"],
    }))
    .expect("serialize bundle");

    if std::env::var("UPDATE_POP_COMPILED").as_deref() == Ok("1") {
        fs::create_dir_all(&compiled_dir).expect("mkdir compiled/pop");
        fs::write(compiled_dir.join("shader.glsl"), glsl).expect("write shader.glsl");
        fs::write(compiled_dir.join("shader.metal"), msl).expect("write shader.metal");
        fs::write(compiled_dir.join("shader.wgsl"), wgsl).expect("write shader.wgsl");
        fs::write(compiled_dir.join("shader-bundle.json"), &bundle_json).expect("write shader-bundle.json");
    }

    assert_eq!(
        fs::read_to_string(compiled_dir.join("shader.glsl")).expect("read compiled shader.glsl"),
        glsl,
        "pop compiled shader.glsl drifted; run with UPDATE_POP_COMPILED=1"
    );
    assert_eq!(
        fs::read_to_string(compiled_dir.join("shader.wgsl")).expect("read compiled shader.wgsl"),
        wgsl,
        "pop compiled shader.wgsl drifted; run with UPDATE_POP_COMPILED=1"
    );
    assert_eq!(
        fs::read_to_string(compiled_dir.join("shader.metal")).expect("read compiled shader.metal"),
        msl,
        "pop compiled shader.metal drifted; run with UPDATE_POP_COMPILED=1"
    );
}
