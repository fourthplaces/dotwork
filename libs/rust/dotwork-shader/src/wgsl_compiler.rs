//! The write-once WGSL compiler: assemble, parse and validate with naga, check the host contract,
//! then write the selected targets bound the way the hosts bind them:
//! - `wgsl`: the combined WGSL itself (WebGPU).
//! - `glsl_es300`: the fragment stage for WebGL 2 and Android's OpenGL ES 3.0 fallback, always with
//!   `precision highp float;` and `precision highp int;` right after `#version 300 es`.
//! - `metal_msl`: MSL 2.4 (iOS 15 and macOS 12 onward).
//! - `spirv`: SPIR-V 1.0 for Vulkan (Android API 29 and up), every entry point in one module.
//!
//! [`TargetSet`] picks them; `dotwork compile --targets web,ios,android` maps platforms onto it.
//!
//! A module's WGSL entry is either:
//! - a **kernel**: helpers and `fn shade(uv: vec2<f32>) -> vec4<f32>`, with no resources and no
//!   entry points. It is compiled as the generated host prelude (from the manifest), the linked libs,
//!   the kernel, then the generated `vs_main` / `fs_main`.
//! - a **complete** module, which declares its own resources and entry points (the starter modules
//!   `rm_shader` linked, `libs/render-host/assets/compiled/<id>/shader.wgsl`). It is compiled as the
//!   linked libs, then the source.
//!
//! [`WgslMode::Auto`] picks complete when the source has an `@vertex`, `@fragment` or `@compute`
//! attribute, kernel otherwise.
//!
//! Libs are `lt::<name>` (or a bare `<name>`): `<module_dir>/spices/wgsl/<name>.wgsl`, else
//! `<spices_dir>/wgsl/<name>.wgsl`. A lib whose every function the source already defines is not
//! linked again: naga, writing WGSL, adds a `_` after names ending in a digit, so `hash_11_` counts
//! as `hash_11`. In a complete module a lib this build can't link (`std::`) is recorded, not linked,
//! and naga reports any function the source then lacks.

use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use naga::{Module, ResourceBinding, ShaderStage};
use serde_json::{json, Map, Value};

use crate::error::{error_chain, Diagnostic, ShaderError};
use crate::ident::normalized_member;
use crate::manifest::ModuleView;
use crate::reflect::{check_host_contract, Reflection};
use crate::source_text::{has_binding_attribute, has_entry_point_attribute, line_count, wgsl_function_names};
use crate::spices::{self, SpiceLang};
use crate::spirv::{read_spirv, spirv_bytes, SPIRV_VERSION};
use crate::wgsl_layout::{HostLayout, HostResource, ENTRY_POINTS_WGSL, HOST_GROUP, HOST_SLOTS};

/// The MSL version naga writes: 2.4, the floor of the iOS player (iOS 15) and of macOS 12.
pub const MSL_VERSION: (u8, u8) = (2, 4);

/// The default precision statements every GLSL ES fragment carries right after `#version 300 es`
/// (and any `#extension` lines). Without them some Adreno and Mali drivers run the shader at
/// `mediump`, which breaks hashes and noise. The same lines dotwork-schema checks an Android bundle
/// for.
pub const GLSL_PRECISION: [&str; 2] = dotwork_schema::ANDROID_GLSL_PRECISION;

/// Which targets [`compile_wgsl`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetSet {
    pub wgsl: bool,
    pub metal_msl: bool,
    pub glsl_es300: bool,
    pub spirv: bool,
}

impl Default for TargetSet {
    fn default() -> Self {
        TargetSet::ALL
    }
}

impl TargetSet {
    pub const ALL: TargetSet = TargetSet { wgsl: true, metal_msl: true, glsl_es300: true, spirv: true };
    pub const NONE: TargetSet = TargetSet { wgsl: false, metal_msl: false, glsl_es300: false, spirv: false };
    /// WebGPU and WebGL 2.
    pub const WEB: TargetSet = TargetSet { wgsl: true, glsl_es300: true, ..TargetSet::NONE };
    /// iOS and macOS.
    pub const APPLE: TargetSet = TargetSet { metal_msl: true, ..TargetSet::NONE };
    /// Vulkan, with OpenGL ES 3.0 as the fallback (the same GLSL WebGL 2 runs).
    pub const ANDROID: TargetSet = TargetSet { spirv: true, glsl_es300: true, ..TargetSet::NONE };

    /// The words [`TargetSet::parse`] takes for single targets, in bundle order.
    pub const TARGET_NAMES: [&'static str; 4] = ["wgsl", "metal_msl", "glsl_es300", "spirv"];

    pub fn union(self, other: TargetSet) -> TargetSet {
        TargetSet {
            wgsl: self.wgsl || other.wgsl,
            metal_msl: self.metal_msl || other.metal_msl,
            glsl_es300: self.glsl_es300 || other.glsl_es300,
            spirv: self.spirv || other.spirv,
        }
    }

    pub fn is_empty(self) -> bool {
        self == TargetSet::NONE
    }

    /// The selected targets' names, in bundle order.
    pub fn names(self) -> Vec<&'static str> {
        let flags = [self.wgsl, self.metal_msl, self.glsl_es300, self.spirv];
        TargetSet::TARGET_NAMES.iter().zip(flags).filter(|(_, on)| *on).map(|(name, _)| *name).collect()
    }

    /// One platform (`web`, `ios`, `macos`, `apple`, `android`) or target name.
    pub fn named(word: &str) -> Option<TargetSet> {
        let set = match word {
            "web" => TargetSet::WEB,
            "ios" | "macos" | "apple" => TargetSet::APPLE,
            "android" => TargetSet::ANDROID,
            "all" => TargetSet::ALL,
            "wgsl" => TargetSet { wgsl: true, ..TargetSet::NONE },
            "metal_msl" | "msl" => TargetSet::APPLE,
            "glsl_es300" | "glsl" => TargetSet { glsl_es300: true, ..TargetSet::NONE },
            "spirv" | "spv" => TargetSet { spirv: true, ..TargetSet::NONE },
            _ => return None,
        };
        Some(set)
    }

    /// `--targets web,ios,android`: platforms and target names, separated by commas, joined.
    pub fn parse(list: &str) -> Result<TargetSet, ShaderError> {
        let mut set = TargetSet::NONE;
        for word in list.split(',').map(str::trim).filter(|word| !word.is_empty()) {
            let named = TargetSet::named(&word.to_ascii_lowercase()).ok_or_else(|| {
                ShaderError::Input(format!(
                    "No target \"{word}\". Targets: web, ios, macos, android, all, or {}.",
                    TargetSet::TARGET_NAMES.join(", ")
                ))
            })?;
            set = set.union(named);
        }
        if set.is_empty() {
            return Err(ShaderError::Input("No targets given.".to_string()));
        }
        Ok(set)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WgslMode {
    Auto,
    Kernel,
    Complete,
}

impl WgslMode {
    pub fn word(self) -> &'static str {
        match self {
            WgslMode::Auto => "auto",
            WgslMode::Kernel => "kernel",
            WgslMode::Complete => "complete",
        }
    }
}

/// One file (or generated block) inside the combined source, for mapping a line back to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSegment {
    /// A lib's or spice's label, the module entry's label, or `<host prelude>` / `<host entry points>`.
    pub label: String,
    /// 1-based line of the segment's first line in the combined source.
    pub first_line: u32,
    pub line_count: u32,
    /// Made by this crate rather than read from a file.
    pub generated: bool,
}

impl SourceSegment {
    pub(crate) fn whole(label: &str, text: &str) -> SourceSegment {
        SourceSegment { label: label.to_string(), first_line: 1, line_count: line_count(text), generated: false }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "label": self.label,
            "first_line": self.first_line,
            "line_count": self.line_count,
            "generated": self.generated,
        })
    }
}

/// The combined WGSL and where each part of it came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssembledWgsl {
    pub source: String,
    pub segments: Vec<SourceSegment>,
}

impl AssembledWgsl {
    fn push(&mut self, label: &str, text: &str, generated: bool) {
        if text.is_empty() {
            return;
        }
        let first_line = line_count(&self.source) + 1;
        self.source.push_str(text);
        if !text.ends_with('\n') {
            self.source.push('\n');
        }
        self.segments.push(SourceSegment {
            label: label.to_string(),
            first_line,
            line_count: line_count(text),
            generated,
        });
    }

    /// The segment holding a line of the combined source, and the line's number inside it.
    pub fn locate(&self, line: u32) -> Option<(&SourceSegment, u32)> {
        locate(&self.segments, line)
    }
}

fn locate(segments: &[SourceSegment], line: u32) -> Option<(&SourceSegment, u32)> {
    segments
        .iter()
        .find(|segment| line >= segment.first_line && line < segment.first_line + segment.line_count)
        .map(|segment| (segment, line - segment.first_line + 1))
}

/// What happened to one listed lib.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibStatus {
    /// Read from the drawer (or the module's own `spices/wgsl/`) and pasted in.
    Linked,
    /// The source already defines every function the lib does.
    AlreadyInSource,
    /// A complete module lists a lib this build can't link; `reason` says why.
    NotLinked,
}

impl LibStatus {
    pub fn word(self) -> &'static str {
        match self {
            LibStatus::Linked => "linked",
            LibStatus::AlreadyInSource => "already_in_source",
            LibStatus::NotLinked => "not_linked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibLink {
    pub listed: String,
    pub status: LibStatus,
    pub path: Option<PathBuf>,
    pub reason: Option<String>,
}

impl LibLink {
    pub fn to_json(&self) -> Value {
        json!({
            "lib": self.listed,
            "status": self.status.word(),
            "path": self.path.as_ref().map(|path| path.display().to_string()),
            "reason": self.reason,
        })
    }
}

/// What to compile.
#[derive(Debug, Clone, Copy)]
pub struct WgslInput<'a> {
    pub source: &'a str,
    /// What diagnostics call the source: the manifest's entry, such as `shader.wgsl`.
    pub label: &'a str,
    /// Libs as the manifest lists them (`lt::hash`).
    pub libs: &'a [String],
    /// The module's host layout. A kernel needs it; a complete module is checked against it.
    pub host: Option<&'a HostLayout>,
    /// The module's folder, searched for `spices/wgsl/<name>.wgsl` before the drawer.
    pub module_dir: Option<&'a Path>,
    /// The spice drawer (`libs/spices`).
    pub spices_dir: Option<&'a Path>,
    pub mode: WgslMode,
    /// What to write. The source is parsed and validated whatever this says.
    pub targets: TargetSet,
}

impl<'a> WgslInput<'a> {
    pub fn new(source: &'a str, label: &'a str) -> WgslInput<'a> {
        WgslInput {
            source,
            label,
            libs: &[],
            host: None,
            module_dir: None,
            spices_dir: None,
            mode: WgslMode::Auto,
            targets: TargetSet::ALL,
        }
    }
}

/// A compiled module: the selected targets and what the host needs to bind them.
#[derive(Debug, Clone)]
pub struct CompiledShader {
    /// `Kernel` or `Complete`, never `Auto`.
    pub mode: WgslMode,
    /// The targets that were written.
    pub targets: TargetSet,
    /// The WGSL that was compiled: the browser's WebGPU host compiles this text. Always kept (it is
    /// what every other target was written from); the bundle carries it only when `targets.wgsl`.
    pub wgsl: String,
    /// MSL 2.4 ([`MSL_VERSION`]).
    pub metal_msl: Option<String>,
    /// The fragment stage. The WebGL host pairs it with its own full-screen vertex shader.
    pub glsl_es300: Option<String>,
    /// SPIR-V 1.0 words (little-endian in a `.spv` file, see [`CompiledShader::spirv_bytes`]), every
    /// entry point in one module. Vulkan sees the WGSL resources at descriptor set 0 with the same
    /// binding numbers. Clip-space y is flipped to Vulkan's convention, so a positive-height
    /// viewport shows the picture the way WebGPU and Metal do.
    pub spirv: Option<Vec<u32>>,
    pub fragment_entry: String,
    pub vertex_entry: Option<String>,
    /// Every entry point's WGSL name, in declaration order. SPIR-V keeps these names.
    pub entry_points: Vec<String>,
    /// `(WGSL name, MSL function name)` for every entry point, when MSL was written.
    pub metal_entry_points: Vec<(String, String)>,
    pub reflection: Reflection,
    pub layout: Option<HostLayout>,
    pub libs: Vec<LibLink>,
    pub segments: Vec<SourceSegment>,
    pub notes: Vec<String>,
}

impl CompiledShader {
    /// The render host's `CompiledShaderBundle` (`libs/render-host/src/runtime/types.ts`): the selected
    /// targets (text, and SPIR-V as a list of words) and the entry points.
    pub fn to_bundle_json(&self) -> Value {
        let mut targets = Map::new();
        if self.targets.wgsl {
            targets.insert("wgsl".into(), Value::from(self.wgsl.clone()));
        }
        if let Some(text) = &self.metal_msl {
            targets.insert("metal_msl".into(), Value::from(text.clone()));
        }
        if let Some(text) = &self.glsl_es300 {
            targets.insert("glsl_es300".into(), Value::from(text.clone()));
        }
        if let Some(words) = &self.spirv {
            targets.insert("spirv".into(), Value::from(words.clone()));
        }
        json!({
            "targets": targets,
            "entry_points": self.entry_points,
        })
    }

    /// The SPIR-V as the bytes of a `.spv` file (each word little-endian).
    pub fn spirv_bytes(&self) -> Option<Vec<u8>> {
        self.spirv.as_deref().map(spirv_bytes)
    }

    /// The bundle plus everything the compiler worked out: mode, entries, layout, reflection, libs,
    /// segments and notes.
    pub fn to_json(&self) -> Value {
        let metal_entry_points: Vec<Value> = self
            .metal_entry_points
            .iter()
            .map(|(wgsl, metal)| json!({ "wgsl": wgsl, "metal": metal }))
            .collect();
        let mut value = self.to_bundle_json();
        value["written"] = Value::from(self.targets.names());
        if self.metal_msl.is_some() {
            value["msl_version"] = Value::from(format!("{}.{}", MSL_VERSION.0, MSL_VERSION.1));
        }
        if self.spirv.is_some() {
            value["spirv_version"] = Value::from(format!("{}.{}", SPIRV_VERSION.0, SPIRV_VERSION.1));
        }
        value["mode"] = Value::from(self.mode.word());
        value["fragment_entry"] = Value::from(self.fragment_entry.clone());
        value["vertex_entry"] = json!(self.vertex_entry);
        value["metal_entry_points"] = Value::from(metal_entry_points);
        value["layout"] = self.layout.as_ref().map_or(Value::Null, HostLayout::to_json);
        value["reflection"] = self.reflection.to_json();
        value["libs"] = Value::from(self.libs.iter().map(LibLink::to_json).collect::<Vec<_>>());
        value["segments"] = Value::from(self.segments.iter().map(SourceSegment::to_json).collect::<Vec<_>>());
        value["notes"] = Value::from(self.notes.clone());
        value
    }
}

/// Assembles a module's WGSL without compiling it: the combined source and its segment map, and what
/// happened to each lib.
pub fn assemble_wgsl(input: &WgslInput<'_>) -> Result<(WgslMode, AssembledWgsl, Vec<LibLink>), ShaderError> {
    let mode = match input.mode {
        WgslMode::Auto if has_entry_point_attribute(input.source) => WgslMode::Complete,
        WgslMode::Auto => WgslMode::Kernel,
        mode => mode,
    };

    let source_functions = wgsl_function_names(input.source);
    let defined: HashSet<&str> = source_functions.iter().map(|name| normalized_member(name)).collect();
    let mut links = Vec::new();
    let mut linked_texts = Vec::new();
    let mut seen = HashSet::new();
    for listed in input.libs {
        if !seen.insert(listed.as_str()) {
            continue;
        }
        let name = match spices::wgsl_lib_spice_name(listed) {
            Ok(name) => name,
            Err(error) if mode == WgslMode::Complete => {
                links.push(LibLink {
                    listed: listed.clone(),
                    status: LibStatus::NotLinked,
                    path: None,
                    reason: Some(error.to_string()),
                });
                continue;
            }
            Err(error) => return Err(error),
        };
        let spice = spices::resolve(SpiceLang::Wgsl, listed, name, input.module_dir, input.spices_dir)?;
        let lib_functions = wgsl_function_names(&spice.text);
        let present = !lib_functions.is_empty()
            && lib_functions.iter().all(|function| defined.contains(normalized_member(function)));
        let status = if present { LibStatus::AlreadyInSource } else { LibStatus::Linked };
        links.push(LibLink { listed: listed.clone(), status, path: Some(spice.path.clone()), reason: None });
        if !present {
            linked_texts.push(spice);
        }
    }

    let mut assembled = AssembledWgsl::default();
    match mode {
        WgslMode::Kernel => {
            let host = input.host.ok_or_else(|| {
                ShaderError::Kernel(format!(
                    "{} is a kernel (no entry points), and a kernel needs its module's manifest: the host prelude \
                     (FrameUniforms, Params, texture slots) is generated from it.",
                    input.label
                ))
            })?;
            if has_binding_attribute(input.source) {
                return Err(ShaderError::Kernel(format!(
                    "{} declares @group/@binding resources but no entry points. A kernel leaves resources to the \
                     generated host prelude; a complete module declares its own @vertex and @fragment entry points.",
                    input.label
                )));
            }
            if !source_functions.iter().any(|name| name == "shade") {
                return Err(ShaderError::Kernel(format!(
                    "{} has no `fn shade`. A kernel defines `fn shade(uv: vec2<f32>) -> vec4<f32>`, which the \
                     generated fs_main calls.",
                    input.label
                )));
            }
            assembled.push("<host prelude>", &host.prelude_wgsl(), true);
            for spice in &linked_texts {
                assembled.push(&spice.label, &spice.text, false);
            }
            assembled.push(input.label, input.source, false);
            assembled.push("<host entry points>", ENTRY_POINTS_WGSL, true);
        }
        _ => {
            for spice in &linked_texts {
                assembled.push(&spice.label, &spice.text, false);
            }
            assembled.push(input.label, input.source, false);
        }
    }
    Ok((mode, assembled, links))
}

/// Parses and validates with naga. Errors name the file and line the author wrote.
pub(crate) fn parse_and_validate(
    source: &str,
    segments: &[SourceSegment],
) -> Result<(Module, ModuleInfo), ShaderError> {
    let module = naga::front::wgsl::parse_str(source).map_err(|error| {
        let mut diagnostic = Diagnostic::new(error.message().to_string());
        if let Some(location) = error.location(source) {
            place(&mut diagnostic, segments, location.line_number, location.line_position);
        }
        diagnostic.detail = Some(error.emit_to_string(source));
        ShaderError::Parse(diagnostic)
    })?;
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module).map_err(|error| {
        let mut diagnostic = Diagnostic::new(error_chain(error.as_inner()));
        if let Some(location) = error.location(source) {
            place(&mut diagnostic, segments, location.line_number, location.line_position);
        }
        diagnostic.detail = Some(error.emit_to_string(source));
        ShaderError::Validation(diagnostic)
    })?;
    Ok((module, info))
}

fn place(diagnostic: &mut Diagnostic, segments: &[SourceSegment], line: u32, column: u32) {
    match locate(segments, line) {
        Some((segment, local)) => {
            diagnostic.file = Some(segment.label.clone());
            diagnostic.line = Some(local);
        }
        None => diagnostic.line = Some(line),
    }
    diagnostic.column = Some(column);
}

/// Compiles WGSL to the three host targets. See the module docs for kernels, complete modules and libs.
pub fn compile_wgsl(input: &WgslInput<'_>) -> Result<CompiledShader, ShaderError> {
    let (mode, assembled, libs) = assemble_wgsl(input)?;
    let (module, info) = parse_and_validate(&assembled.source, &assembled.segments)?;
    let reflection = Reflection::from_module(&module);

    let fragment_entry = pick_entry(&module, ShaderStage::Fragment, "fs_main")?
        .ok_or_else(|| ShaderError::HostContract(vec!["The shader has no @fragment entry point.".to_string()]))?;
    let vertex_entry = pick_entry(&module, ShaderStage::Vertex, "vs_main")?;

    let mut notes = Vec::new();
    if let Some(host) = input.host {
        let report = check_host_contract(&reflection, host, &fragment_entry);
        if !report.problems.is_empty() {
            return Err(ShaderError::HostContract(report.problems));
        }
        notes.extend(report.notes);
    }
    for link in &libs {
        match link.status {
            LibStatus::AlreadyInSource => {
                notes.push(format!("{} is already in the source, so it wasn't linked again.", link.listed))
            }
            LibStatus::NotLinked => notes.push(format!(
                "{} wasn't linked: {}",
                link.listed,
                link.reason.as_deref().unwrap_or("this build can't link it.")
            )),
            LibStatus::Linked => {}
        }
    }

    let targets = input.targets;
    if targets.is_empty() {
        return Err(ShaderError::Input("No targets to write.".to_string()));
    }
    let (metal_msl, metal_entry_points) = if targets.metal_msl {
        let (text, names) = write_msl(&module, &info)?;
        (Some(text), names)
    } else {
        (None, Vec::new())
    };
    let glsl_es300 = if targets.glsl_es300 {
        let text = enforce_highp(write_glsl_fragment(&module, &info, &fragment_entry)?)?;
        if input.host.is_some() {
            let problems = check_glsl_names(&text, &reflection, &fragment_entry);
            if !problems.is_empty() {
                return Err(ShaderError::HostContract(problems));
            }
        }
        Some(text)
    } else {
        None
    };
    let spirv = if targets.spirv {
        let words = write_spirv(&module, &info)?;
        check_spirv(&words, &module)?;
        notes.push(
            "SPIR-V flips clip-space y to Vulkan's convention: draw it with a positive-height viewport.".to_string(),
        );
        Some(words)
    } else {
        None
    };

    Ok(CompiledShader {
        mode,
        targets,
        wgsl: assembled.source,
        metal_msl,
        glsl_es300,
        spirv,
        fragment_entry,
        vertex_entry,
        entry_points: module.entry_points.iter().map(|entry| entry.name.clone()).collect(),
        metal_entry_points,
        reflection,
        layout: input.host.cloned(),
        libs,
        segments: assembled.segments,
        notes,
    })
}

/// The entry point of a stage named `preferred`, else the only one of that stage.
fn pick_entry(module: &Module, stage: ShaderStage, preferred: &str) -> Result<Option<String>, ShaderError> {
    let names: Vec<&str> =
        module.entry_points.iter().filter(|entry| entry.stage == stage).map(|entry| entry.name.as_str()).collect();
    if names.contains(&preferred) {
        return Ok(Some(preferred.to_string()));
    }
    match names.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some(only.to_string())),
        several => Err(ShaderError::HostContract(vec![format!(
            "The shader has several {stage:?} entry points ({}) and none is named {preferred}.",
            several.join(", ")
        )])),
    }
}

/// MSL with every host binding at the slot the host's Metal pipeline uses: buffers 0 and 1, textures
/// and samplers 0 (image) and 1 (mask). A resource outside the host's table makes naga fail rather
/// than invent a binding.
fn write_msl(module: &Module, info: &ModuleInfo) -> Result<(String, Vec<(String, String)>), ShaderError> {
    let mut resources: BTreeMap<ResourceBinding, msl::BindTarget> = BTreeMap::new();
    for slot in HOST_SLOTS {
        let target = match slot.resource {
            HostResource::FrameUniforms | HostResource::Params => {
                msl::BindTarget { buffer: Some(slot.msl_index), ..Default::default() }
            }
            HostResource::Texture(_) => msl::BindTarget { texture: Some(slot.msl_index), ..Default::default() },
            HostResource::Sampler(_) => msl::BindTarget {
                sampler: Some(msl::BindSamplerTarget::Resource(slot.msl_index)),
                ..Default::default()
            },
        };
        resources.insert(ResourceBinding { group: HOST_GROUP, binding: slot.binding }, target);
    }
    let per_entry_point_map: BTreeMap<String, msl::EntryPointResources> = module
        .entry_points
        .iter()
        .map(|entry| {
            (entry.name.clone(), msl::EntryPointResources { resources: resources.clone(), ..Default::default() })
        })
        .collect();
    let options = msl::Options {
        lang_version: MSL_VERSION,
        per_entry_point_map,
        fake_missing_bindings: false,
        ..Default::default()
    };
    let pipeline = msl::PipelineOptions::default();
    let (text, translation) = msl::write_string(module, info, &options, &pipeline).map_err(|error| {
        ShaderError::Backend { target: "metal_msl".into(), entry_point: "*".into(), message: error_chain(&error) }
    })?;
    let mut names = Vec::new();
    for (entry, name) in module.entry_points.iter().zip(translation.entry_point_names) {
        match name {
            Ok(name) => names.push((entry.name.clone(), name)),
            Err(error) => {
                return Err(ShaderError::Backend {
                    target: "metal_msl".into(),
                    entry_point: entry.name.clone(),
                    message: error_chain(&error),
                })
            }
        }
    }
    Ok((text, names))
}

/// GLSL ES 3.00 (WebGL 2) for the fragment entry. Unused uniforms stay in, so the block and sampler
/// names the WebGL host looks up always exist.
fn write_glsl_fragment(module: &Module, info: &ModuleInfo, entry: &str) -> Result<String, ShaderError> {
    let mut binding_map: BTreeMap<ResourceBinding, u8> = BTreeMap::new();
    for slot in HOST_SLOTS {
        if slot.glsl_name.is_some() {
            binding_map.insert(ResourceBinding { group: HOST_GROUP, binding: slot.binding }, slot.glsl_unit);
        }
    }
    let options = glsl::Options {
        version: glsl::Version::Embedded { version: 300, is_webgl: true },
        writer_flags: glsl::WriterFlags::INCLUDE_UNUSED_ITEMS,
        binding_map,
        ..Default::default()
    };
    let pipeline =
        glsl::PipelineOptions { shader_stage: ShaderStage::Fragment, entry_point: entry.to_string(), multiview: None };
    let backend_error = |error: glsl::Error| ShaderError::Backend {
        target: "glsl_es300".into(),
        entry_point: entry.to_string(),
        message: error_chain(&error),
    };
    let mut text = String::new();
    {
        let mut writer = glsl::Writer::new(
            &mut text,
            module,
            info,
            &options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .map_err(backend_error)?;
        writer.write().map_err(backend_error)?;
    }
    Ok(text)
}

/// Makes sure a GLSL ES fragment declares [`GLSL_PRECISION`] in its header: after `#version` and any
/// `#extension` lines, before the first declaration. naga writes both already; a missing one is put
/// there. A `mediump` or `lowp` anywhere is refused, since the point is that nothing runs below
/// `highp`.
pub fn enforce_highp(text: String) -> Result<String, ShaderError> {
    let refuse = |message: String| ShaderError::Backend {
        target: "glsl_es300".into(),
        entry_point: "*".into(),
        message,
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.first().map(|line| line.trim()) != Some("#version 300 es") {
        return Err(refuse("the GLSL doesn't start with `#version 300 es`.".to_string()));
    }
    if text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == "mediump" || word == "lowp") {
        return Err(refuse("the GLSL lowers precision below highp (`mediump` or `lowp`).".to_string()));
    }
    let mut found = [false; 2];
    let mut last_directive = 0;
    for (index, line) in lines.iter().enumerate().skip(1) {
        let line = line.trim();
        if line.starts_with("#extension") {
            last_directive = index;
        } else if let Some(at) = GLSL_PRECISION.iter().position(|statement| *statement == line) {
            found[at] = true;
        } else if !line.is_empty() {
            break;
        }
    }
    if found == [true, true] {
        return Ok(text);
    }
    let mut out = String::with_capacity(text.len() + 48);
    for (index, line) in lines.iter().enumerate() {
        out.push_str(line);
        out.push('\n');
        if index == last_directive {
            for (statement, present) in GLSL_PRECISION.iter().zip(found) {
                if !present {
                    out.push_str(statement);
                    out.push('\n');
                }
            }
        }
    }
    Ok(out)
}

/// SPIR-V [`SPIRV_VERSION`] with every entry point. Resources keep their WGSL group and binding as
/// descriptor set and binding. The flags are spelled out so debug and release builds write the same
/// words: `ADJUST_COORDINATE_SPACE` (Vulkan's clip space) and `CLAMP_FRAG_DEPTH`, without
/// `LABEL_VARYINGS` (names on varyings crash some Adreno drivers) and without `DEBUG`.
fn write_spirv(module: &Module, info: &ModuleInfo) -> Result<Vec<u32>, ShaderError> {
    let options = spv::Options {
        lang_version: SPIRV_VERSION,
        flags: spv::WriterFlags::ADJUST_COORDINATE_SPACE | spv::WriterFlags::CLAMP_FRAG_DEPTH,
        ..Default::default()
    };
    spv::write_vec(module, info, &options, None).map_err(|error| ShaderError::Backend {
        target: "spirv".into(),
        entry_point: "*".into(),
        message: error_chain(&error),
    })
}

/// The SPIR-V reads back as a Vulkan module: SPIR-V [`SPIRV_VERSION`], the `Logical GLSL450` memory
/// model, an `OpEntryPoint` for every WGSL entry point with its stage, and `OriginUpperLeft` on each
/// fragment entry point.
fn check_spirv(words: &[u32], module: &Module) -> Result<(), ShaderError> {
    let refuse = |entry_point: &str, message: String| ShaderError::Backend {
        target: "spirv".into(),
        entry_point: entry_point.to_string(),
        message,
    };
    let info = read_spirv(words).map_err(|message| refuse("*", message))?;
    if info.version != SPIRV_VERSION {
        return Err(refuse("*", format!("naga wrote SPIR-V {}.{}, not 1.0.", info.version.0, info.version.1)));
    }
    if !info.is_vulkan_memory_model() {
        return Err(refuse("*", format!("the memory model is {:?}, not Logical GLSL450.", info.memory_model)));
    }
    for entry in &module.entry_points {
        let Some(found) = info.entry_point(&entry.name) else {
            return Err(refuse(&entry.name, "the SPIR-V has no OpEntryPoint for it.".to_string()));
        };
        if found.stage != Some(entry.stage) {
            return Err(refuse(&entry.name, format!("the SPIR-V execution model is {}.", found.execution_model)));
        }
        if entry.stage == ShaderStage::Fragment && !found.origin_upper_left() {
            return Err(refuse(&entry.name, "the fragment entry point lacks OriginUpperLeft.".to_string()));
        }
    }
    Ok(())
}

/// The names `wgsl-engine.ts` looks up must be in the GLSL. naga numbers uniform blocks in
/// declaration order, so `Params_block_1Fragment` also needs `FrameUniforms` declared first.
fn check_glsl_names(glsl: &str, reflection: &Reflection, fragment_entry: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for slot in HOST_SLOTS {
        let Some(name) = slot.glsl_name else { continue };
        if reflection.resource(HOST_GROUP, slot.binding).is_some() && !glsl.contains(name) {
            problems.push(format!(
                "The GLSL ES 3.00 output has no `{name}`, which the WebGL host looks up for @binding({}). Declare \
                 `frame` (binding 0) before `params` (binding 1).",
                slot.binding
            ));
        }
    }
    let reads_uv =
        reflection.entry_point(fragment_entry).is_some_and(|entry| entry.inputs.iter().any(|input| input.location == 0));
    if reads_uv && !glsl.contains("_vs2fs_location0") {
        problems.push(
            "The GLSL ES 3.00 output doesn't read `_vs2fs_location0`, the uv the WebGL host's vertex shader writes."
                .to_string(),
        );
    }
    problems
}

/// Compiles a module's WGSL source against its manifest (a `serde_json::Value` of `module.json`):
/// the host layout comes from the params and inputs, the libs from the `wgsl` target.
pub fn compile_module_source(
    manifest: &Value,
    source: &str,
    label: &str,
    module_dir: Option<&Path>,
    spices_dir: Option<&Path>,
    targets: TargetSet,
) -> Result<CompiledShader, ShaderError> {
    let module = ModuleView::from_json(manifest)?;
    let host = module.host_layout()?;
    let libs = module.wgsl_target().map(|target| target.libs.clone()).unwrap_or_default();
    compile_wgsl(&WgslInput {
        source,
        label,
        libs: &libs,
        host: Some(&host),
        module_dir,
        spices_dir,
        mode: WgslMode::Auto,
        targets,
    })
}

/// Reads the `wgsl` target's entry (default `shader.wgsl`) from `module_dir` and compiles it with
/// [`compile_module_source`].
pub fn compile_module_dir(
    manifest: &Value,
    module_dir: &Path,
    spices_dir: Option<&Path>,
    targets: TargetSet,
) -> Result<CompiledShader, ShaderError> {
    let module = ModuleView::from_json(manifest)?;
    let target = module
        .wgsl_target()
        .ok_or_else(|| ShaderError::Input("The module manifest has no wgsl target.".to_string()))?;
    let entry = target.entry.as_deref().unwrap_or("shader.wgsl");
    let path = entry_path(module_dir, entry)?;
    let source = std::fs::read_to_string(&path)
        .map_err(|_| ShaderError::ReadEntry { path: path.clone(), what: "WGSL entry file".to_string() })?;
    compile_module_source(manifest, &source, entry, Some(module_dir), spices_dir, targets)
}

/// `dir/entry`, refusing an entry that is absolute or steps out with `..`.
pub(crate) fn entry_path(dir: &Path, entry: &str) -> Result<PathBuf, ShaderError> {
    let path = Path::new(entry);
    if entry.is_empty() {
        return Err(ShaderError::EntryPath { entry: entry.to_string(), reason: "is empty.".to_string() });
    }
    if path.components().any(|step| matches!(step, Component::RootDir | Component::Prefix(_))) {
        return Err(ShaderError::EntryPath {
            entry: entry.to_string(),
            reason: "is an absolute path; an entry is relative to its look or module folder.".to_string(),
        });
    }
    if path.components().any(|step| matches!(step, Component::ParentDir)) {
        return Err(ShaderError::EntryPath {
            entry: entry.to_string(),
            reason: "has a \"..\" step; an entry stays inside its look or module folder.".to_string(),
        });
    }
    Ok(dir.join(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KERNEL: &str = "fn shade(uv: vec2<f32>) -> vec4<f32> {\n    return vec4<f32>(uv * params.gain, frame.calm, 1.0);\n}\n";

    fn host() -> HostLayout {
        HostLayout::from_manifest_json(&json!({ "params": [{ "id": "gain", "type": "number" }] })).unwrap()
    }

    #[test]
    fn auto_mode_tells_kernels_from_complete_modules() {
        let host = host();
        let input = WgslInput { host: Some(&host), ..WgslInput::new(KERNEL, "k.wgsl") };
        let (mode, assembled, _) = assemble_wgsl(&input).unwrap();
        assert_eq!(mode, WgslMode::Kernel);
        let labels: Vec<&str> = assembled.segments.iter().map(|segment| segment.label.as_str()).collect();
        assert_eq!(labels, ["<host prelude>", "k.wgsl", "<host entry points>"]);
        let kernel = &assembled.segments[1];
        let (segment, line) = assembled.locate(kernel.first_line + 1).unwrap();
        assert_eq!((segment.label.as_str(), line), ("k.wgsl", 2));
    }

    #[test]
    fn a_kernel_needs_a_host_and_shade() {
        assert!(matches!(assemble_wgsl(&WgslInput::new(KERNEL, "k.wgsl")), Err(ShaderError::Kernel(_))));
        let host = host();
        let input = WgslInput { host: Some(&host), ..WgslInput::new("fn other() {}", "k.wgsl") };
        assert!(matches!(assemble_wgsl(&input), Err(ShaderError::Kernel(_))));
    }

    #[test]
    fn a_kernel_compiles_to_every_target() {
        let host = host();
        let compiled = compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(KERNEL, "k.wgsl") }).unwrap();
        assert_eq!(compiled.mode, WgslMode::Kernel);
        assert_eq!(compiled.targets, TargetSet::ALL);
        assert_eq!(compiled.fragment_entry, "fs_main");
        assert_eq!(compiled.vertex_entry.as_deref(), Some("vs_main"));
        let msl = compiled.metal_msl.as_deref().unwrap();
        assert!(msl.contains("[[buffer(0)]]"));
        assert!(msl.contains("[[buffer(1)]]"));
        let glsl = compiled.glsl_es300.as_deref().unwrap();
        assert!(glsl.starts_with("#version 300 es"));
        assert!(glsl.contains("FrameUniforms_block_0Fragment"));
        assert!(glsl.contains("Params_block_1Fragment"));
        let words = compiled.spirv.as_deref().unwrap();
        let info = read_spirv(words).unwrap();
        let entries: Vec<(&str, Option<ShaderStage>)> =
            info.entry_points.iter().map(|entry| (entry.name.as_str(), entry.stage)).collect();
        assert_eq!(entries, [("vs_main", Some(ShaderStage::Vertex)), ("fs_main", Some(ShaderStage::Fragment))]);
        let bundle = compiled.to_bundle_json();
        assert_eq!(bundle["entry_points"], json!(["vs_main", "fs_main"]));
        let listed: Vec<u32> = serde_json::from_value(bundle["targets"]["spirv"].clone()).unwrap();
        assert_eq!(listed, words);
        let bytes = compiled.spirv_bytes().unwrap();
        assert_eq!(bytes.len(), words.len() * 4);
        assert_eq!(&bytes[..4], &[0x03, 0x02, 0x23, 0x07]);
        let json = compiled.to_json();
        assert_eq!(json["written"], json!(["wgsl", "metal_msl", "glsl_es300", "spirv"]));
        assert_eq!(json["msl_version"], "2.4");
        assert_eq!(json["spirv_version"], "1.0");
    }

    #[test]
    fn only_the_selected_targets_are_written() {
        let host = host();
        let input = WgslInput {
            host: Some(&host),
            targets: TargetSet::parse("android").unwrap(),
            ..WgslInput::new(KERNEL, "k.wgsl")
        };
        let compiled = compile_wgsl(&input).unwrap();
        assert!(compiled.metal_msl.is_none() && compiled.metal_entry_points.is_empty());
        assert!(compiled.glsl_es300.is_some() && compiled.spirv.is_some());
        let bundle = compiled.to_bundle_json();
        let mut keys: Vec<&String> = bundle["targets"].as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["glsl_es300", "spirv"]);

        let apple = compile_wgsl(&WgslInput { targets: TargetSet::APPLE, ..input }).unwrap();
        assert!(apple.spirv.is_none() && apple.glsl_es300.is_none());
        assert!(apple.metal_msl.is_some());

        let none = compile_wgsl(&WgslInput { targets: TargetSet::NONE, ..input }).unwrap_err();
        assert_eq!(none.kind(), "input");
    }

    #[test]
    fn target_lists_name_platforms_and_targets() {
        assert_eq!(TargetSet::parse("web,ios,android").unwrap(), TargetSet::ALL);
        assert_eq!(TargetSet::parse(" Web , spirv ").unwrap().names(), ["wgsl", "glsl_es300", "spirv"]);
        assert_eq!(TargetSet::parse("macos").unwrap(), TargetSet::APPLE);
        assert_eq!(TargetSet::parse("glsl_es300").unwrap().names(), ["glsl_es300"]);
        let error = TargetSet::parse("web,windows").unwrap_err();
        assert!(error.to_string().starts_with("No target \"windows\"."), "{error}");
        assert_eq!(TargetSet::parse(" , ").unwrap_err().to_string(), "No targets given.");
    }

    #[test]
    fn highp_lands_right_after_version_and_extensions() {
        let naga_style = "#version 300 es\n\nprecision highp float;\nprecision highp int;\n\nstruct S { float x; };\n";
        assert_eq!(enforce_highp(naga_style.to_string()).unwrap(), naga_style);

        let missing = "#version 300 es\n#extension GL_EXT_x : require\nprecision highp float;\nuniform float u;\n";
        let fixed = enforce_highp(missing.to_string()).unwrap();
        let lines: Vec<&str> = fixed.lines().collect();
        assert_eq!(
            lines,
            [
                "#version 300 es",
                "#extension GL_EXT_x : require",
                "precision highp int;",
                "precision highp float;",
                "uniform float u;"
            ]
        );

        let bare = enforce_highp("#version 300 es\nout vec4 c;\n".to_string()).unwrap();
        assert!(bare.starts_with("#version 300 es\nprecision highp float;\nprecision highp int;\nout vec4 c;"), "{bare}");

        let lowered = "#version 300 es\nprecision mediump float;\nprecision highp int;\n";
        assert_eq!(enforce_highp(lowered.to_string()).unwrap_err().kind(), "backend");
        assert!(enforce_highp("#version 100\n".to_string()).is_err());
    }

    #[test]
    fn errors_point_at_the_authors_file() {
        let host = host();
        let broken = "fn shade(uv: vec2<f32>) -> vec4<f32> {\n    return vec4<f32>(uv, 0.0, 1.0)\n}\n";
        let error = compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(broken, "k.wgsl") }).unwrap_err();
        let diagnostic = error.diagnostic().expect("a parse error has a diagnostic");
        assert_eq!(diagnostic.file.as_deref(), Some("k.wgsl"));
        assert!(matches!(diagnostic.line, Some(2) | Some(3)), "{diagnostic:?}");

        let invalid = "fn shade(uv: vec2<f32>) -> vec4<f32> {\n    return params.missing;\n}\n";
        let error = compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(invalid, "k.wgsl") }).unwrap_err();
        assert_eq!(error.diagnostic().and_then(|d| d.file.as_deref()), Some("k.wgsl"), "{error}");
    }

    #[test]
    fn entries_stay_inside_their_folder() {
        let dir = Path::new("/m");
        assert_eq!(entry_path(dir, "shader.wgsl").unwrap(), PathBuf::from("/m/shader.wgsl"));
        assert!(entry_path(dir, "../x.wgsl").is_err());
        assert!(entry_path(dir, "/etc/x.wgsl").is_err());
        assert!(entry_path(dir, "").is_err());
    }
}
