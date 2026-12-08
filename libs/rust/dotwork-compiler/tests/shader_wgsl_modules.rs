//! The WGSL compiler against the render modules in `libs/render-host/assets` and the spice drawer in
//! `libs/spices/wgsl`.
//!
//! - The WGSL every starter module ships (`compiled/<id>/shader.wgsl`, the entry the host loads) is
//!   compiled from source with naga, checked against the layout its manifest makes, and written to
//!   every target: MSL 2.4, GLSL ES 3.00 at highp and SPIR-V 1.0. The prebuilt `shader.metal` and
//!   `shader.glsl` next to it are never read.
//! - Every WGSL-capable manifest's host prelude is compiled around a kernel that reads every param,
//!   frame field and texture slot, with the manifest's `lt::` libs linked from the drawer. Modules
//!   that only run as web code (`pop`, `poster`) aren't WGSL input: their params may use any name.
//! - `libs/spices/wgsl/check.html`'s own harness (every spice and a call to each function) compiles.
//! - dotwork-schema's typed manifest gives the same view and layout as the raw file.
//!
//! Apple: the MSL compiles on this Mac's GPU at language version 2.4 and has every entry point.
//! Web and Android's OpenGL ES fallback: the GLSL starts `#version 300 es` then the two highp
//! precisions, with no `#extension` and nothing at mediump or lowp. Vulkan: the SPIR-V is 1.0 with
//! the Logical GLSL450 memory model, only capabilities every Vulkan 1.0 device has, each entry point
//! with its stage, and reads back through naga into a module that validates (and passes `spirv-val`
//! when it is installed).

mod common;

use std::path::PathBuf;

use common::{
    folders_with, has_identifier, metal_available, metal_compile_msl24, msl_arguments, read_json, read_text, repo,
    spices_dir, validate_spirv,
};
use dotwork_compiler::shader::{
    compile_module_dir, compile_wgsl, read_spirv, CompiledShader, FieldType, FrameLayout, HostBinding, HostLayout,
    HostResource, LibStatus, ModuleView, ShaderError, TargetSet, WgslInput, WgslMode, FRAME_FIELDS, GLSL_PRECISION,
    SPIRV_VERSION,
};
use naga::ShaderStage;
use serde_json::Value;

/// The seven modules the repository ships WGSL for (all starters except Canvas2D `poster`).
const WGSL_MODULES: [&str; 7] =
    ["currents-wgsl", "omono-icon-wgsl", "pop", "riso-print", "screen-wgsl", "specks-wgsl", "tide-wgsl"];

fn modules() -> Vec<(String, Value)> {
    folders_with(&repo().join("libs/render-host/assets/modules"), "module.json")
        .into_iter()
        .map(|(id, dir)| (id, read_json(&dir.join("module.json"))))
        .collect()
}

fn compiled_dir(id: &str) -> PathBuf {
    repo().join("libs/render-host/assets/compiled").join(id)
}

/// Whether a module is WGSL input for the hosts: it has a `wgsl` target, or the repository ships its
/// WGSL (`compiled/<id>/shader.wgsl`, as for the v1 `riso-print`, whose targets predate `wgsl`).
fn runs_as_wgsl(id: &str, view: &ModuleView) -> bool {
    view.wgsl_target().is_some() || compiled_dir(id).join("shader.wgsl").is_file()
}

/// The modules [`runs_as_wgsl`] picks, with their views.
fn wgsl_modules() -> Vec<(String, Value, ModuleView)> {
    let picked: Vec<(String, Value, ModuleView)> = modules()
        .into_iter()
        .filter_map(|(id, manifest)| {
            let view = ModuleView::from_json(&manifest).unwrap_or_else(|error| panic!("{id}: {error}"));
            runs_as_wgsl(&id, &view).then_some((id, manifest, view))
        })
        .collect();
    let ids: Vec<&str> = picked.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(ids, WGSL_MODULES, "the WGSL modules in libs/render-host/assets");
    picked
}

/// The MSL names of a compiled module's entry points, for the runtime check.
fn msl_entry_names(compiled: &CompiledShader) -> Vec<&str> {
    compiled.metal_entry_points.iter().map(|(_, msl)| msl.as_str()).collect()
}

fn wgsl_libs(view: &ModuleView) -> Vec<String> {
    view.wgsl_target().map(|target| target.libs.clone()).unwrap_or_default()
}

fn msl(id: &str, compiled: &CompiledShader) -> String {
    compiled.metal_msl.clone().unwrap_or_else(|| panic!("{id}: no MSL"))
}

fn glsl(id: &str, compiled: &CompiledShader) -> String {
    compiled.glsl_es300.clone().unwrap_or_else(|| panic!("{id}: no GLSL"))
}

/// Every entry point with the stage naga reflected for it.
fn entry_stages(compiled: &CompiledShader) -> Vec<(&str, ShaderStage)> {
    compiled
        .reflection
        .entry_points
        .iter()
        .map(|entry| {
            let stage = match entry.stage {
                "vertex" => ShaderStage::Vertex,
                "fragment" => ShaderStage::Fragment,
                "compute" => ShaderStage::Compute,
                other => panic!("unexpected stage {other}"),
            };
            (entry.name.as_str(), stage)
        })
        .collect()
}

/// GLSL ES for WebGL 2 and Android's OpenGL ES 3.0: `#version 300 es`, then the two highp default
/// precisions before anything else, no extension and nothing lowered.
fn check_glsl_precision(id: &str, text: &str) {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    assert_eq!(lines.next(), Some("#version 300 es"), "{id}");
    let header: Vec<&str> = lines.take(2).collect();
    assert_eq!(header, GLSL_PRECISION, "{id}: the highp precisions must come right after #version");
    assert_eq!(GLSL_PRECISION, dotwork_runtime::schema::ANDROID_GLSL_PRECISION);
    assert!(!text.contains("#extension"), "{id}: WebGL 2 and OpenGL ES 3.0 run without extensions");
    for lowered in ["mediump", "lowp"] {
        assert!(!text.contains(lowered), "{id}: GLSL uses {lowered}");
    }
}

/// SPIR-V for Vulkan: version 1.0, the Logical GLSL450 model, baseline capabilities only, each entry
/// point with its stage (fragments `OriginUpperLeft`), the bundle's word list, and a module that
/// reads back and validates.
fn check_spirv(id: &str, compiled: &CompiledShader) {
    let words = compiled.spirv.as_deref().unwrap_or_else(|| panic!("{id}: no SPIR-V"));
    let info = read_spirv(words).unwrap_or_else(|error| panic!("{id}: {error}"));
    assert_eq!(info.version, SPIRV_VERSION, "{id}");
    assert!(info.is_vulkan_memory_model(), "{id}: memory model {:?}", info.memory_model);
    assert!(info.capabilities.contains(&1), "{id}: no Shader capability");
    assert_eq!(
        info.capabilities_beyond_vulkan_baseline(),
        Vec::<u32>::new(),
        "{id}: capabilities a Vulkan 1.0 device may lack"
    );
    let expected = entry_stages(compiled);
    assert_eq!(info.entry_points.len(), expected.len(), "{id}");
    for (name, stage) in &expected {
        let entry = info.entry_point(name).unwrap_or_else(|| panic!("{id}: no OpEntryPoint {name}"));
        assert_eq!(entry.stage, Some(*stage), "{id}: {name}");
        if *stage == ShaderStage::Fragment {
            assert!(entry.origin_upper_left(), "{id}: {name} lacks OriginUpperLeft");
        }
    }
    let listed: Vec<u32> = serde_json::from_value(compiled.to_bundle_json()["targets"]["spirv"].clone())
        .unwrap_or_else(|error| panic!("{id}: targets.spirv isn't a list of words: {error}"));
    assert_eq!(listed, words, "{id}: targets.spirv");
    // dotwork-schema reads the bundle as its CompiledShaderBundle, with the words inline.
    let typed: dotwork_runtime::schema::CompiledShaderBundle = serde_json::from_value(compiled.to_bundle_json())
        .unwrap_or_else(|error| panic!("{id}: the schema can't read the bundle: {error}"));
    assert_eq!(typed.targets.spirv, Some(dotwork_runtime::schema::SpirvTarget::Words(words.to_vec())), "{id}");
    dotwork_runtime::schema::SpirvTarget::check_words(words).unwrap_or_else(|problem| panic!("{id}: {problem}"));
    let bytes = compiled.spirv_bytes().unwrap();
    assert_eq!(dotwork_runtime::schema::SpirvTarget::bytes_to_words(&bytes).as_deref(), Ok(words), "{id}");
    validate_spirv(id, words, &expected).unwrap_or_else(|error| panic!("{error}"));
}

/// What every compiled module must give the hosts, whatever its source.
fn check_targets(id: &str, compiled: &CompiledShader) {
    assert_eq!(compiled.targets, TargetSet::ALL, "{id}");
    let msl = msl(id, compiled);
    assert!(!msl.contains("[[user(fake"), "{id}: MSL invented a binding");
    assert!(msl.contains("fragment "), "{id}: MSL has no fragment function");
    assert!(
        compiled.metal_entry_points.iter().any(|(wgsl, _)| *wgsl == compiled.fragment_entry),
        "{id}: no MSL name for {}",
        compiled.fragment_entry
    );
    let glsl = glsl(id, compiled);
    check_glsl_precision(id, &glsl);
    assert!(glsl.contains("layout(location = 0) out vec4"), "{id}: GLSL writes no color");
    let bundle = compiled.to_bundle_json();
    for target in ["wgsl", "metal_msl", "glsl_es300"] {
        assert!(bundle["targets"][target].as_str().is_some_and(|text| !text.is_empty()), "{id}: empty {target}");
    }
    check_spirv(id, compiled);
    if metal_available() {
        metal_compile_msl24(&msl, &msl_entry_names(compiled))
            .unwrap_or_else(|error| panic!("{id}: naga's MSL doesn't compile as MSL 2.4:\n{error}"));
    }
}

/// The GLSL names `wgsl-engine.ts` looks up, for each resource the module declares: the binding
/// map's, which for the frame, the params and the first image and mask are the names the host has
/// always looked up.
fn check_host_glsl(id: &str, compiled: &CompiledShader) {
    let glsl = glsl(id, compiled);
    // What the WebGL host has always looked up for bindings 0 to 5 (a sampler by its texture's name).
    let legacy = |binding: u32| match binding {
        0 => Some("FrameUniforms_block_0Fragment"),
        1 => Some("Params_block_1Fragment"),
        2 | 3 => Some("_group_0_binding_2_fs"),
        4 | 5 => Some("_group_0_binding_4_fs"),
        _ => None,
    };
    for binding in compiled.bindings.iter().filter(|binding| compiled.declares(binding.binding)) {
        let name = binding.glsl_name();
        if binding.resource != HostResource::Sampler {
            assert!(has_identifier(&glsl, &name), "{id}: GLSL has no {name} for `{}`", binding.var_name);
        }
        if let Some(legacy) = legacy(binding.binding) {
            assert_eq!(name, legacy, "{id}: `{}` moved", binding.var_name);
        }
    }
    assert!(glsl.contains("_vs2fs_location0"), "{id}: GLSL doesn't read the host's uv");
}

/// Every resource naga put in the MSL fragment function's signature is in the binding map, at the
/// map's `[[buffer(i)]]`, `[[texture(k)]]` or `[[sampler(k)]]`; every binding the module declares
/// and the fragment stage reads is there.
fn check_msl_bindings(id: &str, compiled: &CompiledShader) {
    let msl = msl(id, compiled);
    let fragment = compiled
        .metal_entry_points
        .iter()
        .find(|(wgsl, _)| *wgsl == compiled.fragment_entry)
        .map(|(_, metal)| metal.as_str())
        .unwrap_or_else(|| panic!("{id}: no MSL fragment function"));
    let arguments = msl_arguments(&msl, fragment);
    let mut bound = Vec::new();
    for (name, attribute) in &arguments {
        if !["buffer(", "texture(", "sampler("].iter().any(|space| attribute.starts_with(space)) {
            continue;
        }
        let binding = compiled
            .bindings
            .iter()
            .find(|binding| binding.var_name == *name)
            .unwrap_or_else(|| panic!("{id}: MSL binds `{name}` [[{attribute}]], which isn't in the binding map"));
        assert_eq!(*attribute, binding.msl_attribute(), "{id}: `{name}`");
        assert!(compiled.declares(binding.binding), "{id}: `{name}`");
        bound.push(binding.binding);
    }
    assert!(!bound.is_empty(), "{id}: the fragment stage binds nothing: {arguments:?}");
}

/// The emitted `PackedLayout` is the `Params` naga laid out: each param at its member's offset, and
/// the same size.
fn check_packed_layout(id: &str, compiled: &CompiledShader) {
    let packed = compiled.packed_layout().unwrap_or_else(|| panic!("{id}: no packed layout"));
    let layout = compiled.layout.as_ref().unwrap();
    let params = compiled.reflection.resource(0, 1).unwrap_or_else(|| panic!("{id}: no Params"));
    assert_eq!(params.size, Some(packed.size), "{id}: Params size");
    assert_eq!(params.members.len(), layout.params.fields.len(), "{id}");
    for (member, field) in params.members.iter().zip(&layout.params.fields) {
        let Some(param) = &field.param else { continue };
        let entry = packed.param(param).unwrap_or_else(|| panic!("{id}: {param} isn't in the packed layout"));
        assert_eq!(entry.offset, member.offset, "{id}: {param}");
        assert_eq!(entry.ty.wgsl(), member.ty, "{id}: {param}");
    }
    let listed = packed.params.len();
    assert_eq!(listed, layout.params.fields.iter().filter(|field| field.param.is_some()).count(), "{id}");
    let json = compiled.to_shader_bundle_json();
    assert_eq!(json["packed_layout"], packed.to_json(), "{id}");
    assert_eq!(json["packed_layout"]["packing"], "std140", "{id}");
}

#[test]
fn every_starter_module_compiles_from_the_wgsl_it_ships() {
    let spices = spices_dir();
    let mut compiled_ids = Vec::new();
    for (id, manifest) in modules() {
        let dir = compiled_dir(&id);
        let entry = dir.join("shader.wgsl");
        let view = ModuleView::from_json(&manifest).unwrap_or_else(|error| panic!("{id}: {error}"));
        if view.wgsl_target().is_some() {
            assert!(entry.is_file(), "{id} has a wgsl target but no {}", entry.display());
        }
        if !entry.is_file() {
            continue;
        }
        let source = read_text(&entry);
        let host = view.host_layout().unwrap_or_else(|error| panic!("{id}: {error}"));
        let libs = wgsl_libs(&view);
        let input = WgslInput {
            libs: &libs,
            host: Some(&host),
            module_dir: Some(&dir),
            spices_dir: Some(&spices),
            ..WgslInput::new(&source, "shader.wgsl")
        };
        let compiled = compile_wgsl(&input).unwrap_or_else(|error| panic!("{id}: {error}"));

        assert_eq!(compiled.mode, WgslMode::Complete, "{id}");
        assert_eq!(compiled.fragment_entry, "fs_main", "{id}");
        assert_eq!(compiled.vertex_entry.as_deref(), Some("vs_main"), "{id}");
        // rm_shader linked the libs into the file already: lt:: libs are found there, std:: ones are
        // recorded, and nothing is pasted twice.
        for link in &compiled.libs {
            let expected = if link.listed.starts_with("std::") { LibStatus::NotLinked } else { LibStatus::AlreadyInSource };
            assert_eq!(link.status, expected, "{id}: {}", link.listed);
        }
        assert_eq!(compiled.wgsl.trim_end(), source.trim_end(), "{id}: nothing was added to a complete module");
        // The manifest's Params layout is the one the shipped WGSL declares (checked inside compile_wgsl).
        let params = compiled.reflection.resource(0, 1).unwrap_or_else(|| panic!("{id}: no Params binding"));
        assert_eq!(params.size, Some(host.params.size), "{id}");
        // Shipped modules compiled in Wave 4+ (`pop`) use the canonical 48-byte frame; older ones keep legacy 32-byte.
        let expected_frame = if id == "pop" { FrameLayout::Canonical } else { FrameLayout::Legacy };
        assert_eq!(compiled.frame, Some(expected_frame), "{id}");
        let bundle = compiled.to_shader_bundle_json();
        assert_eq!(bundle["frame_layout"]["size"], if id == "pop" { 48 } else { 32 }, "{id}");
        if id != "pop" {
            assert_eq!(bundle["frame_layout"]["y_sign"], Value::Null, "{id}");
        }
        // The binding map is the manifest's: frame, params, then source and mask where they always were.
        assert_eq!(compiled.bindings, host.bindings(), "{id}");
        assert_eq!(bundle["binding_map"].as_array().map(Vec::len), Some(compiled.bindings.len()), "{id}");
        check_packed_layout(&id, &compiled);
        check_targets(&id, &compiled);
        check_msl_bindings(&id, &compiled);
        check_host_glsl(&id, &compiled);
        compiled_ids.push(id);
    }
    let shipped = folders_with(&repo().join("libs/render-host/assets/compiled"), "shader.wgsl");
    assert_eq!(compiled_ids.len(), shipped.len(), "every compiled/<id>/shader.wgsl has a manifest");
    assert_eq!(compiled_ids, WGSL_MODULES);
}

#[test]
fn the_image_and_mask_modules_keep_their_bindings() {
    // The general binding map leaves the first image at 2/3 and the first mask at 4/5, under the
    // names, Metal indices and GLSL names the hosts have always used.
    let expected = [
        (0, "frame", "buffer(0)", "FrameUniforms_block_0Fragment"),
        (1, "params", "buffer(1)", "Params_block_1Fragment"),
        (2, "source_tex", "texture(0)", "_group_0_binding_2_fs"),
        (3, "source_samp", "sampler(0)", "_group_0_binding_2_fs"),
        (4, "mask_tex", "texture(1)", "_group_0_binding_4_fs"),
        (5, "mask_samp", "sampler(1)", "_group_0_binding_4_fs"),
    ]
    .map(|(binding, name, msl, glsl)| (binding, name.to_string(), msl.to_string(), glsl.to_string()));
    for id in ["omono-icon-wgsl", "riso-print"] {
        let manifest = read_json(&repo().join("libs/render-host/assets/modules").join(id).join("module.json"));
        let view = ModuleView::from_json(&manifest).unwrap();
        let host = view.host_layout().unwrap();
        let dir = compiled_dir(id);
        let spices = spices_dir();
        let source = read_text(&dir.join("shader.wgsl"));
        let input = WgslInput {
            host: Some(&host),
            module_dir: Some(&dir),
            spices_dir: Some(&spices),
            ..WgslInput::new(&source, "shader.wgsl")
        };
        let compiled = compile_wgsl(&input).unwrap_or_else(|error| panic!("{id}: {error}"));
        let rows: Vec<(u32, String, String, String)> = compiled
            .bindings
            .iter()
            .map(|binding| (binding.binding, binding.var_name.clone(), binding.msl_attribute(), binding.glsl_name()))
            .collect();
        assert_eq!(rows, expected, "{id}");
        let map = compiled.to_shader_bundle_json()["binding_map"].clone();
        assert_eq!(map[2]["input"], "source", "{id}");
        assert_eq!(map[4]["role"], "mask", "{id}");
        assert_eq!(map[0]["declared"], true, "{id}");
    }
}

/// A kernel that reads every frame field, every param and every texture slot of a layout.
fn probe_kernel(host: &HostLayout) -> String {
    fn widen(expr: &str, ty: FieldType) -> String {
        match ty {
            FieldType::F32 => format!("vec4<f32>({expr})"),
            FieldType::U32 => format!("vec4<f32>(f32({expr}))"),
            FieldType::Vec2 => format!("vec4<f32>({expr}, 0.0, 0.0)"),
            FieldType::Vec3 => format!("vec4<f32>({expr}, 0.0)"),
            FieldType::Vec4 => expr.to_string(),
        }
    }
    let mut text = String::from("fn shade(uv: vec2<f32>) -> vec4<f32> {\n    var acc = vec4<f32>(uv, 0.0, 1.0);\n");
    for field in FRAME_FIELDS {
        text.push_str(&format!("    acc += {};\n", widen(&format!("frame.{}", field.name), field.ty)));
    }
    for field in host.params.fields.iter().filter(|field| field.param.is_some()) {
        text.push_str(&format!("    acc += {};\n", widen(&format!("params.{}", field.name), field.ty)));
    }
    for slot in &host.slots {
        text.push_str(&format!("    acc += textureSample({}, {}, uv);\n", slot.texture, slot.sampler));
    }
    text.push_str("    return acc;\n}\n");
    text
}

#[test]
fn every_wgsl_manifest_compiles_as_a_kernel_with_its_libs() {
    let spices = spices_dir();
    for (id, _manifest, view) in wgsl_modules() {
        let host = view.host_layout().unwrap_or_else(|error| panic!("{id}: {error}"));
        let kernel = probe_kernel(&host);
        let libs = wgsl_libs(&view);
        let input = WgslInput {
            libs: &libs,
            host: Some(&host),
            spices_dir: Some(&spices),
            mode: WgslMode::Kernel,
            ..WgslInput::new(&kernel, "kernel.wgsl")
        };
        let libs_here: Vec<String> = if libs.iter().any(|lib| lib.starts_with("std::")) {
            // The std:: libs were rm_shader built-ins; a kernel can't link them here.
            let error = compile_wgsl(&input).unwrap_err();
            assert_eq!(error.kind(), "lib_namespace", "{id}: {error}");
            assert!(error.to_string().contains("std::"), "{id}: {error}");
            libs.iter().filter(|lib| !lib.starts_with("std::")).cloned().collect()
        } else {
            libs.clone()
        };
        let input = WgslInput { libs: &libs_here, ..input };
        let compiled = compile_wgsl(&input).unwrap_or_else(|error| panic!("{id}: {error}\n{kernel}"));

        assert_eq!(compiled.mode, WgslMode::Kernel, "{id}");
        assert_eq!(compiled.entry_points, ["vs_main", "fs_main"], "{id}");
        assert!(compiled.libs.iter().all(|link| link.status == LibStatus::Linked), "{id}");
        for listed in &libs_here {
            let name = listed.trim_start_matches("lt::");
            let label = spices.join(format!("wgsl/{name}.wgsl")).display().to_string();
            assert!(compiled.segments.iter().any(|segment| segment.label == label), "{id}: {listed} not linked");
        }
        // The probe reads every frame field, param and slot, so the fragment function takes every
        // binding, each at the binding map's Metal index.
        assert_eq!(compiled.frame, Some(FrameLayout::Canonical), "{id}");
        let msl = msl(&id, &compiled);
        let fragment = &compiled.metal_entry_points.iter().find(|(wgsl, _)| wgsl == "fs_main").unwrap().1;
        let arguments = msl_arguments(&msl, fragment);
        let bound: Vec<(String, String)> = arguments
            .into_iter()
            .filter(|(_, attribute)| ["buffer(", "texture(", "sampler("].iter().any(|space| attribute.starts_with(space)))
            .collect();
        let expected: Vec<(String, String)> =
            host.bindings().iter().map(|binding| (binding.var_name.clone(), binding.msl_attribute())).collect();
        assert_eq!(bound, expected, "{id}");
        for slot in &host.slots {
            let k = slot.index;
            assert_eq!((slot.texture_binding(), slot.sampler_binding()), (2 + 2 * k, 3 + 2 * k), "{id}");
            assert!(msl.contains(&format!("{} [[texture({k})]]", slot.texture)), "{id}: {}", slot.texture);
            assert!(msl.contains(&format!("{} [[sampler({k})]]", slot.sampler)), "{id}: {}", slot.sampler);
        }
        let pairs = read_spirv(compiled.spirv.as_deref().unwrap()).unwrap().binding_pairs();
        assert_eq!(pairs, host.bindings().iter().map(HostBinding::spirv_binding).collect::<Vec<_>>(), "{id}");
        let params = compiled.reflection.resource(0, 1).unwrap();
        assert_eq!(params.size, Some(host.params.size), "{id}");
        assert_eq!(params.members.len(), host.params.fields.len(), "{id}");
        check_packed_layout(&id, &compiled);
        check_targets(&id, &compiled);
        check_msl_bindings(&id, &compiled);
        check_host_glsl(&id, &compiled);
    }
}

#[test]
fn the_spice_check_harness_compiles() {
    // check.html is the drawer's own WebGPU check: every spice, then a call to each function.
    let html = read_text(&spices_dir().join("wgsl/check.html"));
    let files_line = html.lines().find(|line| line.trim_start().starts_with("const files = [")).expect("files list");
    let files: Vec<String> = files_line.split('"').skip(1).step_by(2).map(str::to_string).collect();
    let open = "const calls = `";
    let start = html.find(open).expect("calls") + open.len();
    let end = start + html[start..].find("`;").expect("end of calls");
    let calls = &html[start..end];
    assert_eq!(files.len(), 7, "{files:?}");

    let spices = spices_dir();
    let input = WgslInput {
        libs: &files,
        spices_dir: Some(&spices),
        mode: WgslMode::Complete,
        ..WgslInput::new(calls, "check.html")
    };
    let compiled = compile_wgsl(&input).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(compiled.fragment_entry, "check_fragment");
    assert_eq!(compiled.vertex_entry.as_deref(), Some("check_vertex"));
    assert_eq!(compiled.libs.len(), 7);
    assert!(compiled.libs.iter().all(|link| link.status == LibStatus::Linked));
    check_glsl_precision("check.html", &glsl("check.html", &compiled));
    check_spirv("check.html", &compiled);
    if metal_available() {
        metal_compile_msl24(&msl("check.html", &compiled), &msl_entry_names(&compiled))
            .unwrap_or_else(|error| panic!("the spices' MSL doesn't compile as MSL 2.4:\n{error}"));
    }
}

#[test]
fn each_platform_gets_only_its_targets() {
    let manifest = read_json(&repo().join("libs/render-host/assets/modules/tide-wgsl/module.json"));
    let dir = compiled_dir("tide-wgsl");
    let spices = spices_dir();
    let android = compile_module_dir(&manifest, &dir, Some(&spices), TargetSet::parse("android").unwrap()).unwrap();
    assert!(android.metal_msl.is_none());
    check_glsl_precision("tide-wgsl (android)", &glsl("tide-wgsl", &android));
    check_spirv("tide-wgsl (android)", &android);
    let target_keys = |compiled: &CompiledShader| {
        let mut keys: Vec<String> = compiled.to_bundle_json()["targets"].as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(target_keys(&android), ["glsl_es300", "spirv"]);

    let web = compile_module_dir(&manifest, &dir, Some(&spices), TargetSet::WEB).unwrap();
    assert!(web.spirv.is_none() && web.metal_msl.is_none());
    assert_eq!(target_keys(&web), ["glsl_es300", "wgsl"]);
    // The GLSL the web and Android get is the same text.
    assert_eq!(web.glsl_es300, android.glsl_es300);

    let apple = compile_module_dir(&manifest, &dir, Some(&spices), TargetSet::APPLE).unwrap();
    assert!(apple.glsl_es300.is_none() && apple.spirv.is_none());
    let all = compile_module_dir(&manifest, &dir, Some(&spices), TargetSet::parse("web,ios,android").unwrap()).unwrap();
    assert_eq!(apple.metal_msl, all.metal_msl);
    assert_eq!(android.spirv, all.spirv, "SPIR-V is the same words whichever other targets are written");
}

#[test]
fn web_only_modules_are_not_wgsl_input() {
    // pop (webgl2 + metal) and poster (a plugin) ship no WGSL. Poster's `set` param is fine for its
    // own runtime, but WGSL reserves the word, so a WGSL layout for it is refused by name.
    for (id, manifest) in modules() {
        let view = ModuleView::from_json(&manifest).unwrap();
        assert_eq!(runs_as_wgsl(&id, &view), WGSL_MODULES.contains(&id.as_str()), "{id}");
    }
    let poster = read_json(&repo().join("libs/render-host/assets/modules/poster/module.json"));
    let error = HostLayout::from_manifest_json(&poster).unwrap_err();
    assert_eq!(error.kind(), "layout");
    assert_eq!(
        error.to_string(),
        "Param \"set\" can't be a WGSL Params field: \"set\" is a word WGSL reserves."
    );
}

#[test]
fn the_schemas_typed_manifest_reads_the_same_as_the_raw_file() {
    for (id, manifest, raw_view) in wgsl_modules() {
        let text = read_text(&repo().join("libs/render-host/assets/modules").join(&id).join("module.json"));
        // v2 files read as they are; v1 (riso-print) goes through the upgrade every host uses.
        let typed = dotwork_runtime::schema::upgrade_legacy_module(&text).unwrap_or_else(|error| panic!("{id}: {error}"));
        let view = ModuleView::from_manifest(&typed);
        assert_eq!(view.params, raw_view.params, "{id}: params");
        let from_raw = HostLayout::from_manifest_json(&manifest).unwrap();
        let from_typed = HostLayout::from_manifest(&typed).unwrap_or_else(|error| panic!("{id}: {error}"));
        assert_eq!(from_typed, from_raw, "{id}: host layout");
        if raw_view.schema.as_deref() == Some(dotwork_runtime::schema::MODULE_SCHEMA) {
            let direct = dotwork_runtime::schema::ModuleManifest::from_json(&text).unwrap();
            assert_eq!(ModuleView::from_manifest(&direct), raw_view, "{id}: view");
        }
    }
}

#[test]
fn compile_module_dir_reads_the_targets_entry() {
    let manifest = read_json(&repo().join("libs/render-host/assets/modules/currents-wgsl/module.json"));
    let compiled =
        compile_module_dir(&manifest, &compiled_dir("currents-wgsl"), Some(&spices_dir()), TargetSet::ALL).unwrap();
    let json = compiled.to_json();
    assert_eq!(json["entry_points"], serde_json::json!(["vs_main", "fs_main"]));
    assert_eq!(json["mode"], "complete");
    assert_eq!(json["layout"]["params"]["size"], 256);
    assert_eq!(json["layout"]["params"]["fields"][12]["name"], "seed");
    assert_eq!(json["layout"]["params"]["fields"][12]["offset"], 48);
}

#[test]
fn a_params_order_that_differs_from_the_shipped_wgsl_is_refused() {
    let mut manifest = read_json(&repo().join("libs/render-host/assets/modules/currents-wgsl/module.json"));
    manifest["params"].as_array_mut().unwrap().swap(0, 1);
    let source = read_text(&compiled_dir("currents-wgsl").join("shader.wgsl"));
    let host = HostLayout::from_manifest_json(&manifest).unwrap();
    let error = compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(&source, "shader.wgsl") }).unwrap_err();
    match error {
        ShaderError::HostContract(problems) => {
            assert!(problems.iter().any(|problem| problem.starts_with("Params: field 0")), "{problems:?}")
        }
        other => panic!("expected a host contract error, got {other}"),
    }
}

#[test]
fn kernel_errors_name_the_kernel_file_and_line() {
    let manifest = read_json(&repo().join("libs/render-host/assets/modules/currents-wgsl/module.json"));
    let host = HostLayout::from_manifest_json(&manifest).unwrap();
    let libs = vec!["lt::hash".to_string(), "lt::noise".to_string()];
    let spices = spices_dir();
    let kernel = "fn shade(uv: vec2<f32>) -> vec4<f32> {\n    let n = noise_value2(uv * params.lines);\n    return vec4<f32>(n, n, n, missing_thing);\n}\n";
    let input = WgslInput { libs: &libs, host: Some(&host), spices_dir: Some(&spices), ..WgslInput::new(kernel, "kernel.wgsl") };
    let error = compile_wgsl(&input).unwrap_err();
    let diagnostic = error.diagnostic().unwrap_or_else(|| panic!("no diagnostic: {error}"));
    assert_eq!(diagnostic.file.as_deref(), Some("kernel.wgsl"), "{error}");
    assert_eq!(diagnostic.line, Some(3), "{error}");
    assert!(error.to_string().starts_with("kernel.wgsl:3:"), "{error}");
}
