//! What a naga module declares (resources, struct layouts, entry points), and whether that matches
//! what the host binds.

use naga::{AddressSpace, Binding, Handle, ImageClass, ImageDimension, Module, ScalarKind, ShaderStage, Type, TypeInner};
use serde_json::{json, Value};

use crate::shader::error::ShaderError;
use crate::shader::ident::normalized_member;
use crate::shader::wgsl_layout::{FrameLayout, HostLayout, HostResource, FRAME_BINDING, HOST_GROUP};

/// One member of a struct, as naga laid it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflectedMember {
    pub name: String,
    /// WGSL spelling: `f32`, `vec4<f32>`, ...
    pub ty: String,
    pub offset: u32,
}

/// A global with `@group` and `@binding`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflectedResource {
    pub group: u32,
    pub binding: u32,
    pub name: Option<String>,
    /// `uniform`, `handle` (textures and samplers), `storage` or `other`.
    pub space: &'static str,
    /// WGSL spelling of the type; a struct's own name.
    pub ty: String,
    /// A struct's members, in order.
    pub members: Vec<ReflectedMember>,
    /// A struct's size in bytes.
    pub size: Option<u32>,
}

impl ReflectedResource {
    pub fn to_json(&self) -> Value {
        let members: Vec<Value> = self
            .members
            .iter()
            .map(|member| json!({ "name": member.name, "type": member.ty, "offset": member.offset }))
            .collect();
        json!({
            "group": self.group,
            "binding": self.binding,
            "name": self.name,
            "space": self.space,
            "type": self.ty,
            "members": members,
            "size": self.size,
        })
    }
}

/// A user-defined input or output of an entry point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflectedLocation {
    pub location: u32,
    pub ty: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflectedEntryPoint {
    pub name: String,
    /// `vertex`, `fragment` or `compute`.
    pub stage: &'static str,
    /// `@location` inputs, whether direct arguments or members of a struct argument.
    pub inputs: Vec<ReflectedLocation>,
    /// `@location` outputs.
    pub outputs: Vec<ReflectedLocation>,
}

impl ReflectedEntryPoint {
    pub fn to_json(&self) -> Value {
        let locations = |list: &[ReflectedLocation]| -> Vec<Value> {
            list.iter().map(|item| json!({ "location": item.location, "type": item.ty })).collect()
        };
        json!({
            "name": self.name,
            "stage": self.stage,
            "inputs": locations(&self.inputs),
            "outputs": locations(&self.outputs),
        })
    }
}

/// Everything [`reflect_wgsl`] reads from a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reflection {
    pub resources: Vec<ReflectedResource>,
    pub entry_points: Vec<ReflectedEntryPoint>,
}

impl Reflection {
    pub fn from_module(module: &Module) -> Reflection {
        let mut resources = Vec::new();
        for (_, global) in module.global_variables.iter() {
            let Some(binding) = &global.binding else { continue };
            let (members, size) = struct_layout(module, global.ty);
            resources.push(ReflectedResource {
                group: binding.group,
                binding: binding.binding,
                name: global.name.clone(),
                space: space_word(global.space),
                ty: type_text(module, global.ty),
                members,
                size,
            });
        }

        let mut entry_points = Vec::new();
        for entry in &module.entry_points {
            let mut inputs = Vec::new();
            for argument in &entry.function.arguments {
                collect_locations(module, argument.binding.as_ref(), argument.ty, &mut inputs);
            }
            let mut outputs = Vec::new();
            if let Some(result) = &entry.function.result {
                collect_locations(module, result.binding.as_ref(), result.ty, &mut outputs);
            }
            entry_points.push(ReflectedEntryPoint {
                name: entry.name.clone(),
                stage: stage_word(entry.stage),
                inputs,
                outputs,
            });
        }
        Reflection { resources, entry_points }
    }

    pub fn resource(&self, group: u32, binding: u32) -> Option<&ReflectedResource> {
        self.resources.iter().find(|resource| resource.group == group && resource.binding == binding)
    }

    pub fn entry_point(&self, name: &str) -> Option<&ReflectedEntryPoint> {
        self.entry_points.iter().find(|entry| entry.name == name)
    }

    /// Which [`FrameLayout`] the module's `FrameUniforms` has, matched member by member (names, types
    /// and offsets) and by size. `None` when the module declares no frame, or one that is neither.
    pub fn frame_layout(&self) -> Option<FrameLayout> {
        frame_layout_of(self.resource(HOST_GROUP, FRAME_BINDING)?)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "resources": self.resources.iter().map(ReflectedResource::to_json).collect::<Vec<_>>(),
            "entry_points": self.entry_points.iter().map(ReflectedEntryPoint::to_json).collect::<Vec<_>>(),
        })
    }
}

/// Parses and validates WGSL with naga and reads its resources and entry points. Libs aren't
/// linked; for that, compile with [`crate::shader::compile_wgsl`], whose result carries the same reflection.
pub fn reflect_wgsl(source: &str) -> Result<Reflection, ShaderError> {
    let segments = vec![crate::shader::wgsl_compiler::SourceSegment::whole("<wgsl>", source)];
    let (module, _info) = crate::shader::wgsl_compiler::parse_and_validate(source, &segments)?;
    Ok(Reflection::from_module(&module))
}

fn collect_locations(module: &Module, binding: Option<&Binding>, ty: Handle<Type>, out: &mut Vec<ReflectedLocation>) {
    match binding {
        Some(Binding::Location { location, .. }) => {
            out.push(ReflectedLocation { location: *location, ty: type_text(module, ty) });
        }
        Some(_) => {}
        None => {
            if let TypeInner::Struct { members, .. } = &module.types[ty].inner {
                for member in members {
                    if let Some(Binding::Location { location, .. }) = &member.binding {
                        out.push(ReflectedLocation { location: *location, ty: type_text(module, member.ty) });
                    }
                }
            }
        }
    }
}

fn struct_layout(module: &Module, ty: Handle<Type>) -> (Vec<ReflectedMember>, Option<u32>) {
    match &module.types[ty].inner {
        TypeInner::Struct { members, span } => {
            let members = members
                .iter()
                .map(|member| ReflectedMember {
                    name: member.name.clone().unwrap_or_default(),
                    ty: type_text(module, member.ty),
                    offset: member.offset,
                })
                .collect();
            (members, Some(*span))
        }
        _ => (Vec::new(), None),
    }
}

fn space_word(space: AddressSpace) -> &'static str {
    match space {
        AddressSpace::Uniform => "uniform",
        AddressSpace::Handle => "handle",
        AddressSpace::Storage { .. } => "storage",
        _ => "other",
    }
}

fn stage_word(stage: ShaderStage) -> &'static str {
    match stage {
        ShaderStage::Vertex => "vertex",
        ShaderStage::Fragment => "fragment",
        _ => "compute",
    }
}

fn scalar_word(kind: ScalarKind, width: u8) -> String {
    match (kind, width) {
        (ScalarKind::Float, 4) => "f32".into(),
        (ScalarKind::Float, 2) => "f16".into(),
        (ScalarKind::Float, 8) => "f64".into(),
        (ScalarKind::Sint, 4) => "i32".into(),
        (ScalarKind::Uint, 4) => "u32".into(),
        (ScalarKind::Bool, _) => "bool".into(),
        (kind, width) => format!("{kind:?}{}", u32::from(width) * 8),
    }
}

/// A type in WGSL spelling, enough to compare with the host contract.
pub(crate) fn type_text(module: &Module, ty: Handle<Type>) -> String {
    let ty_ref = &module.types[ty];
    match &ty_ref.inner {
        TypeInner::Scalar(scalar) => scalar_word(scalar.kind, scalar.width),
        TypeInner::Vector { size, scalar } => format!("vec{}<{}>", *size as u8, scalar_word(scalar.kind, scalar.width)),
        TypeInner::Matrix { columns, rows, scalar } => {
            format!("mat{}x{}<{}>", *columns as u8, *rows as u8, scalar_word(scalar.kind, scalar.width))
        }
        TypeInner::Struct { .. } => ty_ref.name.clone().unwrap_or_else(|| "struct".into()),
        TypeInner::Image { dim, arrayed, class } => {
            let dim = match dim {
                ImageDimension::D2 => "2d",
                ImageDimension::D3 => "3d",
                ImageDimension::Cube => "cube",
                _ => "1d",
            };
            let array = if *arrayed { "_array" } else { "" };
            match class {
                ImageClass::Sampled { kind, multi } => {
                    let multi = if *multi { "multisampled_" } else { "" };
                    format!("texture_{multi}{dim}{array}<{}>", scalar_word(*kind, 4))
                }
                ImageClass::Depth { .. } => format!("texture_depth_{dim}{array}"),
                _ => format!("texture_storage_{dim}{array}"),
            }
        }
        TypeInner::Sampler { comparison } => {
            if *comparison {
                "sampler_comparison".into()
            } else {
                "sampler".into()
            }
        }
        TypeInner::Array { base, .. } => format!("array<{}>", type_text(module, *base)),
        _ => "other".into(),
    }
}

/// The frame layout a `FrameUniforms` resource has exactly, if any.
fn frame_layout_of(resource: &ReflectedResource) -> Option<FrameLayout> {
    if resource.space != "uniform" || resource.ty != "FrameUniforms" {
        return None;
    }
    FrameLayout::ALL.into_iter().find(|layout| {
        resource.size == Some(layout.size())
            && resource.members.len() == layout.fields().len()
            && resource.members.iter().zip(layout.fields()).all(|(member, field)| {
                normalized_member(&member.name) == normalized_member(field.name)
                    && member.ty == field.ty.wgsl()
                    && member.offset == field.offset
            })
    })
}

/// What [`check_host_contract`] found. Problems make the shader unusable by the host; notes are
/// things it tolerates (an input the shader never reads).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ContractReport {
    pub problems: Vec<String>,
    pub notes: Vec<String>,
    /// The frame layout the shader declares, when it declares one the host fills.
    pub frame: Option<FrameLayout>,
}

/// Checks a module's resources and its fragment entry against the host contract and the module's
/// own layout. `FrameUniforms` may be the canonical 48-byte frame or, for a module saved before it,
/// the legacy 32-byte one; the report says which.
pub(crate) fn check_host_contract(reflection: &Reflection, host: &HostLayout, fragment_entry: &str) -> ContractReport {
    let mut report = ContractReport::default();
    let mut frame = None;
    let problems = &mut report.problems;

    let mut seen: Vec<(u32, u32)> = Vec::new();
    for resource in &reflection.resources {
        let name = resource.name.clone().unwrap_or_else(|| "(unnamed)".into());
        let place = format!("`{name}` at @group({}) @binding({})", resource.group, resource.binding);
        if seen.contains(&(resource.group, resource.binding)) {
            problems.push(format!("{place} shares its binding with another resource."));
            continue;
        }
        seen.push((resource.group, resource.binding));
        if resource.group != HOST_GROUP {
            problems.push(format!("{place}: the host binds only @group({HOST_GROUP})."));
            continue;
        }
        match HostResource::at_binding(resource.binding) {
            HostResource::FrameUniforms => {
                if resource.space != "uniform" || resource.ty != "FrameUniforms" {
                    problems.push(format!(
                        "{place} is `{}` in {} space; the host binds `var<uniform> frame: FrameUniforms` there.",
                        resource.ty, resource.space
                    ));
                } else if let Some(layout) = frame_layout_of(resource) {
                    frame = Some(layout);
                } else {
                    // Neither layout: the differences are reported against the canonical frame.
                    let canonical = FrameLayout::Canonical;
                    let expected: Vec<(String, String, u32)> = canonical
                        .fields()
                        .iter()
                        .map(|field| (field.name.to_string(), field.ty.wgsl().to_string(), field.offset))
                        .collect();
                    compare_struct(
                        problems,
                        "FrameUniforms",
                        resource,
                        &expected,
                        canonical.size(),
                        "the canonical FrameUniforms (a saved module may instead declare its first 32 bytes, the legacy frame)",
                    );
                }
            }
            HostResource::Params => {
                if resource.space != "uniform" || resource.ty != "Params" {
                    problems.push(format!(
                        "{place} is `{}` in {} space; the host binds `var<uniform> params: Params` there.",
                        resource.ty, resource.space
                    ));
                } else {
                    let expected: Vec<(String, String, u32)> = host
                        .params
                        .fields
                        .iter()
                        .map(|field| (field.name.clone(), field.ty.wgsl().to_string(), field.offset))
                        .collect();
                    compare_struct(problems, "Params", resource, &expected, host.params.size, "the manifest's layout");
                }
            }
            kind @ (HostResource::Texture | HostResource::Sampler) => {
                // Slot k's texture is at 2 + 2k and its sampler at 3 + 2k.
                let index = (resource.binding - 2) / 2;
                let Some(bound) = host.binding(resource.binding) else {
                    problems.push(format!(
                        "{place} is texture slot {index}'s {}, but no input fills slot {index}: {}.",
                        kind.word(),
                        filled_slots(host)
                    ));
                    continue;
                };
                if resource.ty != bound.wgsl_type() {
                    problems.push(format!(
                        "{place} is `{}`; the host binds `{}` there ({}).",
                        resource.ty,
                        bound.wgsl_type(),
                        bound.var_name
                    ));
                } else if normalized_member(&name) != normalized_member(&bound.var_name) {
                    // The host binds by slot; a different name means the shader reads another input than
                    // the one the host puts there.
                    problems.push(format!(
                        "{place}: the host binds `{}` there, filled from input \"{}\".",
                        bound.var_name,
                        bound.input.as_deref().unwrap_or_default()
                    ));
                }
            }
        }
    }

    report.frame = frame;
    if frame == Some(FrameLayout::Legacy) {
        report.notes.push(format!(
            "FrameUniforms is the legacy {}-byte frame (no aspect, y_sign or frame_index); the host fills those {} bytes.",
            FrameLayout::Legacy.size(),
            FrameLayout::Legacy.size()
        ));
    }
    for binding in host.bindings() {
        if reflection.resource(HOST_GROUP, binding.binding).is_none() {
            report.notes.push(format!(
                "The shader doesn't declare `{}` (@binding({})); the host binds it anyway.",
                binding.var_name, binding.binding
            ));
        }
    }

    match reflection.entry_point(fragment_entry) {
        None => report.problems.push(format!("There is no fragment entry point `{fragment_entry}`.")),
        Some(entry) => {
            for input in &entry.inputs {
                if input.location != 0 || input.ty != "vec2<f32>" {
                    report.problems.push(format!(
                        "`{}` reads @location({}) {}; the host's vertex stage writes only @location(0) uv: vec2<f32>.",
                        entry.name, input.location, input.ty
                    ));
                }
            }
            let color = entry.outputs.iter().any(|output| output.location == 0 && output.ty == "vec4<f32>");
            if !color || entry.outputs.len() != 1 {
                let written: Vec<String> =
                    entry.outputs.iter().map(|output| format!("@location({}) {}", output.location, output.ty)).collect();
                report.problems.push(format!(
                    "`{}` writes [{}]; the host takes exactly @location(0) vec4<f32>.",
                    entry.name,
                    written.join(", ")
                ));
            }
        }
    }
    report
}

/// The slots a layout's inputs fill, for a problem: `the inputs fill slot 0 (source), slot 2 (clip)`.
fn filled_slots(host: &HostLayout) -> String {
    if host.slots.is_empty() {
        return "the module has no texture inputs".to_string();
    }
    let slots: Vec<String> = host.slots.iter().map(|slot| format!("slot {} ({})", slot.index, slot.input)).collect();
    format!("the inputs fill {}", slots.join(", "))
}

/// Compares a struct naga laid out with the layout the host expects. Names compare with naga's
/// trailing `_` trimmed, so a naga-written module (`hot1_`) matches its manifest (`hot1`).
fn compare_struct(
    problems: &mut Vec<String>,
    what: &str,
    actual: &ReflectedResource,
    expected: &[(String, String, u32)],
    expected_size: u32,
    source: &str,
) {
    let describe = |name: &str, ty: &str, offset: u32| format!("`{name}: {ty}` at offset {offset}");
    let mut mismatches = Vec::new();
    for index in 0..actual.members.len().max(expected.len()) {
        match (actual.members.get(index), expected.get(index)) {
            (Some(member), Some((name, ty, offset))) => {
                if normalized_member(&member.name) != normalized_member(name) || &member.ty != ty || member.offset != *offset
                {
                    mismatches.push(format!(
                        "field {index} is {}; {source} has {}",
                        describe(&member.name, &member.ty, member.offset),
                        describe(name, ty, *offset)
                    ));
                }
            }
            (Some(member), None) => mismatches.push(format!(
                "field {index} {} isn't in {source}",
                describe(&member.name, &member.ty, member.offset)
            )),
            (None, Some((name, ty, offset))) => {
                mismatches.push(format!("{source} has field {index} {}, which is missing", describe(name, ty, *offset)))
            }
            (None, None) => {}
        }
    }
    if let Some(first) = mismatches.first() {
        let more = if mismatches.len() > 1 { format!(" ({} more differences)", mismatches.len() - 1) } else { String::new() };
        problems.push(format!("{what}: {first}{more}."));
    }
    if actual.size != Some(expected_size) {
        problems.push(format!(
            "{what} is {} bytes; {source} is {expected_size}.",
            actual.size.map_or_else(|| "?".to_string(), |size| size.to_string())
        ));
    }
}
