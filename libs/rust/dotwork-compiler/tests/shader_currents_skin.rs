//! The canonical Currents skin (`libs/render-host/assets/modules/currents-wgsl/skin.json`) and its
//! authored kernel (`shaders/currents.wgsl`, docs/skin-dsl-and-springs.md §2 and §3), against the
//! module the repository ships (`module.json` and the naga-written
//! `compiled/currents-wgsl/shader.wgsl`):
//! - The skin carries the module's params (each `press` as its sweet spot), presets as scenes,
//!   states, layer, transitions (as springs of the same durations) and libs.
//! - Its params lower to the module manifest's representation with the shipped `Params` layout.
//! - The kernel is only the look: no frame, params, bindings, entry points or libs, and every screen
//!   derivative goes through `lt_grad`.
//! - Through [`compile_pass`] it becomes WGSL, MSL 2.4, GLSL ES 3.00 and SPIR-V 1.0 with the
//!   canonical 48-byte frame, the packed layout and the explicit binding map, which naga wrote every
//!   target to (read back from each); the MSL compiles on this Mac's GPU.
//! - The lines are lit from the same side on every target.

mod common;

use std::mem::offset_of;
use std::path::PathBuf;

use common::{
    has_identifier, metal_available, metal_compile_msl24, msl_arguments, read_json, read_text, repo, spices_dir,
    validate_spirv,
};
use dotwork_runtime::core::{FrameUniforms, FRAME_UNIFORMS_BYTES};
use dotwork_compiler::shader::{
    compile_pass, read_spirv, reflect_wgsl, spirv_bytes, CompiledShader, FrameLayout, HostBinding, HostLayout,
    LibStatus, ModuleView, ShaderPass, ShaderTarget, TargetSet, WgslMode, ENTRY_POINTS_WGSL, FRAME_FIELDS,
    FRAME_SIZE, GLSL_PRECISION, SPIRV_VERSION,
};
use naga::{BinaryOperator, DerivativeAxis, Expression, Handle, ShaderStage, TypeInner};
use serde_json::{json, Value};

fn skin_dir() -> PathBuf {
    repo().join("libs/render-host/assets/modules/currents-wgsl")
}

fn skin() -> Value {
    read_json(&skin_dir().join("skin.json"))
}

fn module() -> Value {
    read_json(&skin_dir().join("module.json"))
}

/// The WGSL the repository ships for Currents, which naga wrote from the original source.
fn shipped_wgsl() -> String {
    read_text(&repo().join("libs/render-host/assets/compiled/currents-wgsl/shader.wgsl"))
}

/// The skin's one pass.
fn main_pass(skin: &Value) -> &Value {
    let passes = skin["passes"].as_array().expect("passes");
    assert_eq!(passes.len(), 1);
    &passes[0]
}

fn entry(skin: &Value) -> String {
    main_pass(skin)["entry"].as_str().expect("the pass's entry").to_string()
}

fn uses(skin: &Value) -> Vec<String> {
    main_pass(skin)["uses"].as_array().expect("uses").iter().map(|lib| lib.as_str().unwrap().to_string()).collect()
}

fn kernel() -> String {
    read_text(&skin_dir().join(entry(&skin())))
}

/// The skin lowered to the module manifest's representation, which dotwork-shader compiles a pass
/// against: its params as written (id, type, hidden, in order) and its slots as inputs.
fn lowered(skin: &Value) -> ModuleView {
    ModuleView::from_json(&json!({ "params": skin["params"], "inputs": skin["slots"] })).expect("the lowered skin")
}

fn compile_currents(targets: TargetSet) -> CompiledShader {
    let skin = skin();
    let view = lowered(&skin);
    let libs = uses(&skin);
    let label = entry(&skin);
    let source = read_text(&skin_dir().join(&label));
    let dir = skin_dir();
    let spices = spices_dir();
    let pass = ShaderPass {
        libs: &libs,
        module_dir: Some(&dir),
        spices_dir: Some(&spices),
        targets,
        ..ShaderPass::new(&view, &source, &label)
    };
    compile_pass(&pass).unwrap_or_else(|error| panic!("{error}"))
}

/// One binding as each target names it: binding, WGSL variable, MSL attribute, GLSL name, SPIR-V
/// (set, binding).
#[derive(Debug, PartialEq)]
struct BindingRow {
    binding: u32,
    var_name: String,
    msl: String,
    glsl: String,
    spirv: (u32, u32),
}

impl BindingRow {
    fn new(binding: u32, var_name: &str, msl: &str, glsl: &str, spirv: (u32, u32)) -> BindingRow {
        BindingRow { binding, var_name: var_name.into(), msl: msl.into(), glsl: glsl.into(), spirv }
    }

    fn of(binding: &HostBinding) -> BindingRow {
        BindingRow {
            binding: binding.binding,
            var_name: binding.var_name.clone(),
            msl: binding.msl_attribute(),
            glsl: binding.glsl_name(),
            spirv: binding.spirv_binding(),
        }
    }
}

/// `fn <name>(` at the start of a line, in order.
fn function_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix("fn "))
        .filter_map(|rest| rest.split('(').next())
        .map(|name| name.trim().to_string())
        .collect()
}

#[test]
fn the_skin_carries_the_modules_params_scenes_and_states() {
    let skin = skin();
    let module = module();
    assert_eq!(skin["format"], "dotwork.skin");
    assert_eq!(skin["version"], 1);
    assert_eq!(skin["runtimeClass"], "sandboxed-gpu");
    assert_eq!(skin["temporal"], module["temporal"]);
    assert_eq!(skin["about"], module["description"]);
    assert_eq!(skin["slots"], json!([]), "Currents takes no media");

    // The module's params in its order, each press policy written as the skin's sweet spot.
    let params = skin["params"].as_array().unwrap();
    let from = module["params"].as_array().unwrap();
    assert_eq!(params.len(), from.len());
    assert_eq!(params.len(), 31);
    for (param, original) in params.iter().zip(from) {
        let id = original["id"].as_str().unwrap();
        for key in ["id", "label", "group", "type", "min", "max", "step", "default", "role", "hidden"] {
            assert_eq!(param[key], original[key], "{id}.{key}");
        }
        let press = &original["press"];
        let sweet = match press["policy"].as_str() {
            Some("sweet_range") => json!([press["min"], press["max"]]),
            Some("sweet_palette") => press["colors"].clone(),
            _ => Value::Null,
        };
        assert_eq!(param["sweet"], sweet, "{id}.sweet");
    }

    // Lowered, they are the module's params and make its Params layout.
    let view = lowered(&skin);
    let original = ModuleView::from_json(&module).unwrap();
    assert_eq!(view.params, original.params);
    assert_eq!(HostLayout::from_module(&view).unwrap(), HostLayout::from_module(&original).unwrap());

    // Each preset is a scene with the same label and values.
    let presets = module["presets"].as_object().unwrap();
    let scenes = skin["scenes"].as_array().unwrap();
    assert_eq!(scenes.len(), presets.len());
    for (id, preset) in presets {
        let scene = scenes.iter().find(|scene| scene["id"] == id.as_str()).unwrap_or_else(|| panic!("no scene {id}"));
        assert_eq!(scene["label"], preset["label"], "{id}");
        assert_eq!(scene["params"], preset["values"], "{id}");
    }

    // The water layer, its states, and the tap transitions as springs of the same durations,
    // plus the scroll_sweep continuous blend layer.
    let water_states: Vec<&Value> = skin["states"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["layer"] == "water")
        .collect();
    assert_eq!(json!(water_states), module["states"]);
    let layer = &skin["layers"][0];
    let original_layer = &module["layers"][0];
    assert_eq!((&layer["id"], &layer["initial"]), (&original_layer["id"], &original_layer["initial"]));
    assert_eq!(layer["owns"], original_layer["dials"]);
    let scroll_layer = skin["layers"].as_array().unwrap().iter().find(|l| l["id"] == "scroll_sweep").expect("scroll_sweep layer");
    assert_eq!(scroll_layer["blend"]["input"], "scroll");
    let transitions = skin["transitions"].as_array().unwrap();
    let original_transitions = module["transitions"].as_array().unwrap();
    assert_eq!(transitions.len(), original_transitions.len());
    for (transition, original) in transitions.iter().zip(original_transitions) {
        for key in ["from", "to", "layer", "when"] {
            assert_eq!(transition[key], original[key], "{key}");
        }
        assert_eq!(transition["motion"]["kind"], "spring");
        assert_eq!(transition["motion"]["duration"], original["duration"]);
        assert_eq!(transition["motion"]["bounce"], 0.0);
    }

    // The tap input is the skin's cue signal, alongside the scroll driver.
    let tap = &module["inputs"][0];
    assert_eq!(tap["kind"], "trigger");
    let signals = skin["signals"].as_array().unwrap();
    assert!(signals.iter().any(|s| *s == json!({ "id": tap["id"], "label": tap["label"], "kind": "cue" })));
    assert!(signals.iter().any(|s| s["id"] == "scroll" && s["kind"] == "driver"));

    // One live wgsl pass with the module's libs and output.
    let pass = main_pass(&skin);
    assert_eq!((pass["stage"].as_str(), pass["kind"].as_str()), (Some("live"), Some("wgsl")));
    assert_eq!(json!(uses(&skin)), module["targets"][0]["libs"]);
    assert_eq!(pass["output"]["format"], module["outputs"][0]["format"]);
    assert_eq!(skin["output"], format!("{}.{}", pass["id"].as_str().unwrap(), pass["output"]["id"].as_str().unwrap()));
}

#[test]
fn the_kernel_is_only_the_look() {
    let source = kernel();
    for generated in
        ["struct ", "@group", "@binding", "@vertex", "@fragment", "var<uniform>", "FrameUniforms", "VsOut", "_pad"]
    {
        assert!(!source.contains(generated), "the kernel holds `{generated}`, which the compiler generates");
    }
    // The shipped file's look functions, and nothing from the libs or the host.
    let shipped = function_names(&shipped_wgsl());
    let look: Vec<String> =
        shipped.into_iter().filter(|name| name.starts_with("curr_") || name == "shade").collect();
    assert_eq!(function_names(&source), look);
    assert!(source.contains("fn shade(uv: vec2<f32>) -> vec4<f32> {"));
    // Screen derivatives go through lt_grad (y up on every target); fwidth has no sign.
    for raw in ["dpdx", "dpdy", "dpdxFine", "dpdyFine", "dpdxCoarse", "dpdyCoarse"] {
        assert!(!has_identifier(&source, raw), "the kernel calls {raw}");
    }
    assert!(has_identifier(&source, "lt_grad"));
    // The libs the pass uses are linked, not pasted.
    for lib in ["fn hash_12", "fn noise_fbm2", "fn noise_gradient2", "fn noise_value2"] {
        assert!(!source.contains(lib), "{lib}");
    }
}

#[test]
fn currents_compiles_canonically_to_every_target() {
    let compiled = compile_currents(TargetSet::ALL);
    assert_eq!(compiled.mode, WgslMode::Kernel);
    assert_eq!(compiled.targets, TargetSet::ALL);
    assert_eq!(compiled.entry_points, ["vs_main", "fs_main"]);
    let linked: Vec<(&str, LibStatus)> = compiled.libs.iter().map(|link| (link.listed.as_str(), link.status)).collect();
    assert_eq!(linked, [("lt::hash", LibStatus::Linked), ("lt::noise", LibStatus::Linked)]);

    // The canonical 48-byte frame, as naga laid it out.
    assert_eq!(compiled.frame, Some(FrameLayout::Canonical));
    let frame = compiled.reflection.resource(0, 0).expect("frame");
    let members: Vec<(&str, &str, u32)> =
        frame.members.iter().map(|member| (member.name.as_str(), member.ty.as_str(), member.offset)).collect();
    let fields: Vec<(&str, &str, u32)> = FRAME_FIELDS.iter().map(|field| (field.name, field.ty.wgsl(), field.offset)).collect();
    assert_eq!(members, fields);
    assert_eq!(frame.size, Some(FRAME_SIZE));

    // The packed layout is the shipped shader's Params, byte for byte.
    let packed = compiled.packed_layout().expect("packed layout");
    let module = module();
    let host = HostLayout::from_manifest_json(&module).unwrap();
    let shipped_params = reflect_wgsl(&shipped_wgsl()).unwrap().resource(0, 1).cloned().expect("the shipped Params");
    let params = compiled.reflection.resource(0, 1).expect("Params");
    assert_eq!(params.size, shipped_params.size);
    assert_eq!(params.size, Some(packed.size));
    assert_eq!(params.members.len(), shipped_params.members.len());
    for ((member, original), field) in params.members.iter().zip(&shipped_params.members).zip(&host.params.fields) {
        assert_eq!((member.offset, &member.ty), (original.offset, &original.ty), "{}", member.name);
        if let Some(id) = &field.param {
            assert_eq!(packed.param(id).map(|param| param.offset), Some(member.offset), "{id}");
        }
    }
    assert_eq!(packed.params.len(), 31);

    // dotwork-core packs the bytes naga laid out: its `FrameUniforms` has the frame's offsets and size,
    // and its `ParamsLayout` of the skin's params has the Params offsets and size.
    let core_frame = [
        offset_of!(FrameUniforms, resolution),
        offset_of!(FrameUniforms, backing_scale),
        offset_of!(FrameUniforms, mm_per_px),
        offset_of!(FrameUniforms, ambient_secs),
        offset_of!(FrameUniforms, cue_secs),
        offset_of!(FrameUniforms, transition_secs),
        offset_of!(FrameUniforms, calm),
        offset_of!(FrameUniforms, aspect),
        offset_of!(FrameUniforms, y_sign),
        offset_of!(FrameUniforms, frame_index),
        offset_of!(FrameUniforms, _pad0),
    ];
    let naga_frame: Vec<usize> = frame.members.iter().map(|member| member.offset as usize).collect();
    assert_eq!(naga_frame, core_frame);
    assert_eq!(frame.size.map(|size| size as usize), Some(FRAME_UNIFORMS_BYTES));
    let skin_params: Vec<dotwork_runtime::core::Param> = serde_json::from_value(skin()["params"].clone()).unwrap();
    let core_params = dotwork_runtime::core::ParamsLayout::from_params(&skin_params);
    let naga_params: Vec<(&str, usize)> = params
        .members
        .iter()
        .zip(&host.params.fields)
        .filter_map(|(member, field)| Some((field.param.as_deref()?, member.offset as usize)))
        .collect();
    let core_fields: Vec<(&str, usize)> =
        core_params.fields.iter().map(|field| (field.param_id.as_str(), field.byte_offset)).collect();
    assert_eq!(naga_params, core_fields);
    assert_eq!(params.size.map(|size| size as usize), Some(core_params.byte_size));

    // The binding map: the frame and the params (Currents takes no textures), on every target.
    let rows: Vec<BindingRow> = compiled.bindings.iter().map(BindingRow::of).collect();
    assert_eq!(
        rows,
        [
            BindingRow::new(0, "frame", "buffer(0)", "FrameUniforms_block_0Fragment", (0, 0)),
            BindingRow::new(1, "params", "buffer(1)", "Params_block_1Fragment", (0, 1)),
        ]
    );

    // WGSL (WebGPU): the assembled source, canonical frame and helpers first.
    let bundle = compiled.to_shader_bundle_json();
    let wgsl = bundle["targets"]["wgsl"].as_str().unwrap();
    assert!(wgsl.starts_with("// Generated by dotwork-shader"));
    assert!(wgsl.contains(&FrameLayout::Canonical.wgsl_struct()));
    assert!(wgsl.contains(&kernel()));
    assert!(wgsl.ends_with(ENTRY_POINTS_WGSL));

    // MSL 2.4: naga put frame and params at the map's buffers in the fragment function's signature.
    let msl = compiled.metal_msl.as_deref().unwrap();
    assert!(!msl.contains("[[user(fake"), "MSL invented a binding");
    let fragment = &compiled.metal_entry_points.iter().find(|(wgsl, _)| wgsl == "fs_main").unwrap().1;
    let resources: Vec<(String, String)> = msl_arguments(msl, fragment)
        .into_iter()
        .filter(|(_, attribute)| ["buffer(", "texture(", "sampler("].iter().any(|space| attribute.starts_with(space)))
        .collect();
    assert_eq!(
        resources,
        [("frame".to_string(), "buffer(0)".to_string()), ("params".to_string(), "buffer(1)".to_string())]
    );
    if metal_available() {
        let names: Vec<&str> = compiled.metal_entry_points.iter().map(|(_, name)| name.as_str()).collect();
        metal_compile_msl24(msl, &names).unwrap_or_else(|error| panic!("Currents' MSL doesn't compile as MSL 2.4:\n{error}"));
    }

    // GLSL ES 3.00 (WebGL 2, Android GLES 3): highp, both blocks under the names the host looks up.
    let glsl = compiled.glsl_es300.as_deref().unwrap();
    let mut lines = glsl.lines().map(str::trim).filter(|line| !line.is_empty());
    assert_eq!(lines.next(), Some("#version 300 es"));
    assert_eq!(lines.take(2).collect::<Vec<_>>(), GLSL_PRECISION);
    for name in ["FrameUniforms_block_0Fragment", "Params_block_1Fragment", "_vs2fs_location0"] {
        assert!(has_identifier(glsl, name), "GLSL has no {name}");
    }

    // SPIR-V 1.0 (Vulkan): one variable at each (set, binding) of the map, and read back through
    // naga, the frame and params with the same member offsets.
    let words = compiled.spirv.as_deref().unwrap();
    let info = read_spirv(words).unwrap();
    assert_eq!(info.version, SPIRV_VERSION);
    assert_eq!(info.binding_pairs(), [(0, 0), (0, 1)]);
    assert!(info.entry_point("fs_main").unwrap().origin_upper_left());
    validate_spirv("currents", words, &[("vs_main", ShaderStage::Vertex), ("fs_main", ShaderStage::Fragment)])
        .unwrap_or_else(|error| panic!("{error}"));
    let read_back = naga::front::spv::parse_u8_slice(&spirv_bytes(words), &naga::front::spv::Options::default()).unwrap();
    let offsets = |binding: u32| -> (Vec<u32>, u32) {
        let global = read_back
            .global_variables
            .iter()
            .map(|(_, global)| global)
            .find(|global| global.binding.as_ref().is_some_and(|at| at.group == 0 && at.binding == binding))
            .unwrap_or_else(|| panic!("no variable at binding {binding}"));
        let mut ty = global.ty;
        loop {
            match &read_back.types[ty].inner {
                // naga wraps a uniform struct in a one-member block; look through it.
                TypeInner::Struct { members, .. }
                    if members.len() == 1 && matches!(read_back.types[members[0].ty].inner, TypeInner::Struct { .. }) =>
                {
                    ty = members[0].ty
                }
                TypeInner::Struct { members, span } => {
                    return (members.iter().map(|member| member.offset).collect(), *span)
                }
                other => panic!("binding {binding} is {other:?}"),
            }
        }
    };
    let frame_offsets: Vec<u32> = FRAME_FIELDS.iter().map(|field| field.offset).collect();
    assert_eq!(offsets(0), (frame_offsets, FRAME_SIZE));
    let params_offsets: Vec<u32> = host.params.fields.iter().map(|field| field.offset).collect();
    assert_eq!(offsets(1), (params_offsets, packed.size));

    // The artifact: targets, frame layout with each target's y_sign, packed layout and binding map.
    assert_eq!(bundle["frame_layout"]["layout"], "canonical");
    assert_eq!(bundle["frame_layout"]["size"], 48);
    assert_eq!(bundle["packed_layout"], packed.to_json());
    assert_eq!(bundle["binding_map"].as_array().map(Vec::len), Some(2));
    let typed: dotwork_runtime::schema::CompiledShaderBundle = serde_json::from_value(bundle.clone()).unwrap();
    assert_eq!(typed.unknown.get("binding_map"), Some(&bundle["binding_map"]));
}

/// `dot(-g, normalize(light))`, how `curr_plane_color` turns the gradient into facing.
fn facing(g: [f32; 2], light: [f32; 2]) -> f32 {
    let length = (light[0] * light[0] + light[1] * light[1]).sqrt();
    -g[0] * (light[0] / length) + -g[1] * (light[1] / length)
}

#[test]
fn the_lines_are_lit_from_the_same_side_on_every_target() {
    let compiled = compile_currents(TargetSet::ALL);
    let module = naga::front::wgsl::parse_str(&compiled.wgsl).unwrap();
    let function = |name: &str| {
        module
            .functions
            .iter()
            .find(|(_, function)| function.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no fn {name}"))
    };

    // Only the prelude's helpers take a y derivative; the look takes fwidth (which has no sign) and
    // differentiates psi through lt_grad.
    for (_, function) in module.functions.iter() {
        let axes: Vec<DerivativeAxis> = function
            .expressions
            .iter()
            .filter_map(|(_, expression)| match expression {
                Expression::Derivative { axis, .. } => Some(*axis),
                _ => None,
            })
            .collect();
        let expected: &[DerivativeAxis] = match function.name.as_deref() {
            Some("lt_grad") => &[DerivativeAxis::X, DerivativeAxis::Y],
            Some("lt_dpdy") => &[DerivativeAxis::Y],
            Some("shade") => &[DerivativeAxis::Width],
            _ => &[],
        };
        assert_eq!(axes, expected, "{:?}", function.name);
    }
    let (lt_grad, lt_grad_function) = function("lt_grad");
    let (_, shade) = function("shade");
    assert!(shade.expressions.iter().any(|(_, expression)| matches!(expression, Expression::CallResult(called) if *called == lt_grad)));

    // In lt_grad the y derivative is multiplied by frame.y_sign.
    let frame = module
        .global_variables
        .iter()
        .find(|(_, global)| global.name.as_deref() == Some("frame"))
        .map(|(handle, _)| handle)
        .unwrap();
    let y_sign = FRAME_FIELDS.iter().position(|field| field.name == "y_sign").unwrap() as u32;
    let expressions = &lt_grad_function.expressions;
    let is_dpdy = |at: Handle<Expression>| matches!(expressions[at], Expression::Derivative { axis: DerivativeAxis::Y, .. });
    let is_y_sign = |at: Handle<Expression>| match expressions[at] {
        Expression::Load { pointer } => match expressions[pointer] {
            Expression::AccessIndex { base, index } => {
                index == y_sign && matches!(expressions[base], Expression::GlobalVariable(global) if global == frame)
            }
            _ => false,
        },
        _ => false,
    };
    assert!(expressions.iter().any(|(_, expression)| matches!(
        expression,
        Expression::Binary { op: BinaryOperator::Multiply, left, right } if is_dpdy(*left) && is_y_sign(*right)
    )));

    // Each target's y_sign turns its dpdy into d/dy up the picture: WebGPU, Metal and Vulkan
    // (OriginUpperLeft) differentiate down the framebuffer, GLSL ES up it.
    let bundle = compiled.to_shader_bundle_json();
    for target in ShaderTarget::ALL {
        assert_eq!(bundle["frame_layout"]["y_sign"][target.name()], f64::from(target.y_sign()), "{}", target.name());
    }
    // uv is (0, 0) at the top left on every target.
    assert!(ENTRY_POINTS_WGSL.contains("o.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);"));

    // The shipped shader read raw dpdy against a light at (-0.55, -0.83); the kernel reads lt_grad
    // (y up) against (-0.55, 0.83), and its fixed gradient for the mirrored plane is flipped too.
    let shipped = shipped_wgsl();
    assert!(shipped.contains("let grad = vec2<f32>(_e46, _e48);") && shipped.contains("dpdy(_e44.x)"));
    assert!(shipped.contains("normalize(vec2<f32>(-0.55f, -0.83f))"));
    assert!(shipped.contains("vec2<f32>(0.7f, 0.7f)"));
    let source = kernel();
    assert!(source.contains("let grad = lt_grad(pa.x);"));
    assert!(source.contains("normalize(vec2<f32>(-0.55, 0.83))"));
    assert!(source.contains("vec2<f32>(0.7, -0.7)"));
    let (shipped_light, light) = ([-0.55, -0.83], [-0.55, 0.83]);
    assert_eq!(facing([0.7, -0.7], light), facing([0.7, 0.7], shipped_light));
    for (dx, dy_down) in [(0.3f32, 0.8f32), (-0.6, 0.2), (0.0, -1.0), (0.9, -0.1)] {
        // What the shipped shader showed on WebGPU, Metal and Vulkan, where dpdy is down.
        let shown = facing([dx, dy_down], shipped_light);
        for target in ShaderTarget::ALL {
            let dpdy = if target == ShaderTarget::GlslEs300 { -dy_down } else { dy_down };
            let grad = [dx, dpdy * target.y_sign()];
            assert_eq!(facing(grad, light), shown, "{}: ({dx}, {dy_down})", target.name());
        }
        // The shipped shader on WebGL, where dpdy is up, lit the lines from below.
        assert_ne!(facing([dx, -dy_down], shipped_light), shown, "({dx}, {dy_down})");
    }
}
