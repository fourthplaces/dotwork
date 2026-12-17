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
//! Every target is bound by one explicit map per pass (`docs/skin-dsl-and-springs.md` §3.3): the
//! [`HostBinding`]s of the pass's [`HostLayout`], made from its input list (frame, params, then a
//! texture at 2 + 2k and a sampler at 3 + 2k for each texture input and for a feedback pass's `prev`).
//! naga gets it as the MSL `per_entry_point_map` ([`msl_binding_map`], with no invented
//! `[[user(fake0)]]` bindings: a resource outside it fails) and as the GLSL `binding_map`
//! ([`glsl_binding_map`]), and SPIR-V keeps the WGSL group and binding. What naga wrote is checked
//! against it: the GLSL names from naga's own reflection, and the SPIR-V decorations read back.
//! [`CompiledShader`] carries, from the same compile, the [`FrameLayout`] the module declares, its
//! [`PackedLayout`] and the binding map ([`CompiledShader::to_shader_bundle_json`]).
//!
//! [`compile_pass`] is the route for one pass of a skin or module ([`ShaderPass`]);
//! [`compile_module_source`] and [`compile_module_dir`] compile a module manifest's `wgsl` target.
//!
//! Libs are `lt::<name>` (or a bare `<name>`): `<module_dir>/spices/wgsl/<name>.wgsl`, else
//! `<spices_dir>/wgsl/<name>.wgsl`. A lib whose every function the source already defines is not
//! linked again: naga, writing WGSL, adds a `_` after names ending in a digit, so `hash_11_` counts
//! as `hash_11`. In a complete module a lib this build can't link (`std::`) is recorded, not linked,
//! and naga reports any function the source then lacks.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use naga::{Module, ResourceBinding, ShaderStage};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::shader::error::{error_chain, Diagnostic, ShaderError};
use crate::shader::ident::normalized_member;
use crate::shader::manifest::ModuleView;
use crate::shader::reflect::{check_host_contract, Reflection};
use crate::shader::source_text::{has_binding_attribute, has_entry_point_attribute, line_count, wgsl_function_names};
use crate::shader::spices::{self, SourceFiles, SpiceLang};
use crate::shader::spirv::{read_spirv, spirv_bytes, SPIRV_VERSION};
use crate::shader::wgsl_layout::{FrameLayout, HostBinding, HostLayout, HostResource, PackedLayout, ENTRY_POINTS_WGSL, HOST_GROUP};

/// The MSL version naga writes: 2.4, the floor of the iOS player (iOS 15) and of macOS 12.
pub const MSL_VERSION: (u8, u8) = (2, 4);

/// The default precision statements every GLSL ES fragment carries right after `#version 300 es`
/// (and any `#extension` lines). Without them some Adreno and Mali drivers run the shader at
/// `mediump`, which breaks hashes and noise. The same lines dotwork-schema checks an Android bundle
/// for.
pub const GLSL_PRECISION: [&str; 2] = dotwork_runtime::schema::ANDROID_GLSL_PRECISION;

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
    /// Reads the libs' files (at the same paths under `module_dir` and `spices_dir`) instead of the
    /// filesystem. `None`: the filesystem.
    pub files: Option<SourceFiles<'a>>,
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
            files: None,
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
    /// The `FrameUniforms` the module declares (a kernel's is always canonical), so the host fills
    /// that many bytes; `None` when it declares no frame.
    pub frame: Option<FrameLayout>,
    /// The binding map, in binding order: with a layout, every binding its pass's host fills (from the
    /// pass's input list, whether or not the shader declares it); without one, §3.3's binding for
    /// each group-0 resource the module declares. Each gives its WGSL group, binding and name, MSL
    /// index, GLSL name and unit, and SPIR-V descriptor set and binding. naga wrote every target to it
    /// (checked; see the module docs).
    pub bindings: Vec<HostBinding>,
    pub libs: Vec<LibLink>,
    pub segments: Vec<SourceSegment>,
    pub notes: Vec<String>,
}

impl CompiledShader {
    /// The `PackedLayout` of the module's `Params` (from its manifest's layout, which the shader's
    /// `Params` matches), when it was compiled against one.
    pub fn packed_layout(&self) -> Option<PackedLayout> {
        self.layout.as_ref().map(|layout| layout.params.packed())
    }

    /// The `ShaderBundle` of `docs/skin-dsl-and-springs.md` §3: [`CompiledShader::to_bundle_json`] (the
    /// targets and entry points) with what a runtime needs to fill and bind them, from this same
    /// compile:
    /// - `frame_layout`: [`FrameLayout::to_json`], with `y_sign` for each target, or `null`.
    /// - `packed_layout`: [`PackedLayout::to_json`] (std140 byte offsets and kinds), or `null`.
    /// - `binding_map`: [`CompiledShader::binding_map_json`].
    ///
    /// dotwork-schema's `CompiledShaderBundle` reads it, keeping the three as its unknown keys.
    pub fn to_shader_bundle_json(&self) -> Value {
        let mut value = self.to_bundle_json();
        value["frame_layout"] = self.frame.map_or(Value::Null, FrameLayout::to_json);
        value["packed_layout"] = self.packed_layout().map_or(Value::Null, |packed| packed.to_json());
        value["binding_map"] = self.binding_map_json();
        value
    }

    /// Whether the shader declares the resource at `@group(0) @binding(binding)`.
    pub fn declares(&self, binding: u32) -> bool {
        self.reflection.resource(HOST_GROUP, binding).is_some()
    }

    /// [`HostBinding::to_json`] for each of [`CompiledShader::bindings`], with `declared`: whether the
    /// shader declares it (a binding it doesn't is still filled by the host, and is in no target).
    pub fn binding_map_json(&self) -> Value {
        let bindings: Vec<Value> = self
            .bindings
            .iter()
            .map(|binding| {
                let mut value = binding.to_json();
                value["declared"] = Value::from(self.declares(binding.binding));
                value
            })
            .collect();
        Value::from(bindings)
    }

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

    /// The shader bundle ([`CompiledShader::to_shader_bundle_json`]) plus everything the compiler
    /// worked out: mode, entries, layout, reflection, libs, segments and notes.
    pub fn to_json(&self) -> Value {
        let metal_entry_points: Vec<Value> = self
            .metal_entry_points
            .iter()
            .map(|(wgsl, metal)| json!({ "wgsl": wgsl, "metal": metal }))
            .collect();
        let mut value = self.to_shader_bundle_json();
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
        let spice = spices::resolve_with(SpiceLang::Wgsl, listed, name, input.module_dir, input.spices_dir, input.files)?;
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

const MAX_WGSL_CACHE_ENTRIES: usize = 64;

#[derive(Default)]
struct WgslLruCache {
    order: VecDeque<[u8; 32]>,
    entries: HashMap<[u8; 32], CompiledShader>,
}

impl WgslLruCache {
    fn get(&mut self, key: &[u8; 32]) -> Option<CompiledShader> {
        let val = self.entries.get(key)?.clone();
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
            self.order.push_back(*key);
        }
        Some(val)
    }

    fn insert(&mut self, key: [u8; 32], value: CompiledShader) {
        if let Some(pos) = self.order.iter().position(|k| k == &key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
        self.entries.insert(key, value);
        while self.order.len() > MAX_WGSL_CACHE_ENTRIES {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
    }
}

fn wgsl_cache() -> &'static Mutex<WgslLruCache> {
    static CACHE: OnceLock<Mutex<WgslLruCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(WgslLruCache::default()))
}

fn compute_wgsl_cache_key(
    mode: WgslMode,
    assembled: &AssembledWgsl,
    libs: &[LibLink],
    host: Option<&HostLayout>,
    targets: TargetSet,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(mode.word().as_bytes());
    hasher.update([
        targets.wgsl as u8,
        targets.metal_msl as u8,
        targets.glsl_es300 as u8,
        targets.spirv as u8,
    ]);
    hasher.update((assembled.source.len() as u64).to_le_bytes());
    hasher.update(assembled.source.as_bytes());
    for seg in &assembled.segments {
        hasher.update((seg.label.len() as u64).to_le_bytes());
        hasher.update(seg.label.as_bytes());
        hasher.update(seg.first_line.to_le_bytes());
        hasher.update(seg.line_count.to_le_bytes());
        hasher.update([seg.generated as u8]);
    }
    for lib in libs {
        hasher.update((lib.listed.len() as u64).to_le_bytes());
        hasher.update(lib.listed.as_bytes());
        hasher.update(lib.status.word().as_bytes());
        if let Some(ref p) = lib.path {
            let s = p.to_string_lossy();
            hasher.update((s.len() as u64).to_le_bytes());
            hasher.update(s.as_bytes());
        }
        if let Some(ref r) = lib.reason {
            hasher.update((r.len() as u64).to_le_bytes());
            hasher.update(r.as_bytes());
        }
    }
    if let Some(h) = host {
        let host_dbg = format!("{h:?}");
        hasher.update([1u8]);
        hasher.update((host_dbg.len() as u64).to_le_bytes());
        hasher.update(host_dbg.as_bytes());
    } else {
        hasher.update([0u8]);
    }
    hasher.finalize().into()
}

/// Compiles WGSL to the three host targets. See the module docs for kernels, complete modules and libs.
/// Successful compilations are memoized in a bounded content-addressed SHA-256 LRU cache.
pub fn compile_wgsl(input: &WgslInput<'_>) -> Result<CompiledShader, ShaderError> {
    let (mode, assembled, libs) = assemble_wgsl(input)?;
    let targets = input.targets;
    if targets.is_empty() {
        return Err(ShaderError::Input("No targets to write.".to_string()));
    }
    let cache_key = compute_wgsl_cache_key(mode, &assembled, &libs, input.host, targets);
    if let Ok(mut guard) = wgsl_cache().lock() {
        if let Some(hit) = guard.get(&cache_key) {
            return Ok(hit);
        }
    }
    let compiled = compile_wgsl_assembled(mode, assembled, libs, input.host, targets)?;
    if let Ok(mut guard) = wgsl_cache().lock() {
        guard.insert(cache_key, compiled.clone());
    }
    Ok(compiled)
}

fn compile_wgsl_assembled(
    mode: WgslMode,
    assembled: AssembledWgsl,
    libs: Vec<LibLink>,
    host: Option<&HostLayout>,
    targets: TargetSet,
) -> Result<CompiledShader, ShaderError> {
    let (module, info) = parse_and_validate(&assembled.source, &assembled.segments)?;
    let reflection = Reflection::from_module(&module);

    let fragment_entry = pick_entry(&module, ShaderStage::Fragment, "fs_main")?
        .ok_or_else(|| ShaderError::HostContract(vec!["The shader has no @fragment entry point.".to_string()]))?;
    let vertex_entry = pick_entry(&module, ShaderStage::Vertex, "vs_main")?;

    let mut notes = Vec::new();
    let frame = match host {
        Some(host) => {
            let report = check_host_contract(&reflection, host, &fragment_entry);
            if !report.problems.is_empty() {
                return Err(ShaderError::HostContract(report.problems));
            }
            notes.extend(report.notes);
            report.frame
        }
        None => reflection.frame_layout(),
    };
    let bindings = pass_bindings(host, &reflection);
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

    let (metal_msl, metal_entry_points) = if targets.metal_msl {
        let (text, names) = write_msl(&module, &info, &bindings)?;
        (Some(text), names)
    } else {
        (None, Vec::new())
    };
    let glsl_es300 = if targets.glsl_es300 {
        let (text, glsl_names) = write_glsl_fragment(&module, &info, &fragment_entry, &bindings)?;
        let text = enforce_highp(text)?;
        if host.is_some() {
            let problems = check_glsl_names(&text, &glsl_names, &bindings, &reflection, &fragment_entry);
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
        layout: host.cloned(),
        frame,
        bindings,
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

/// The bindings the host fills: the pass's ([`HostLayout::bindings`], from its input list) when the
/// module is compiled against a layout, else §3.3's binding for each group-0 resource it declares
/// ([`HostBinding::by_rule`]).
fn pass_bindings(host: Option<&HostLayout>, reflection: &Reflection) -> Vec<HostBinding> {
    if let Some(host) = host {
        return host.bindings();
    }
    let mut bindings: Vec<HostBinding> = reflection
        .resources
        .iter()
        .filter(|resource| resource.group == HOST_GROUP)
        .filter_map(|resource| HostBinding::by_rule(resource.binding, resource.name.as_deref().unwrap_or_default()))
        .collect();
    bindings.sort_by_key(|binding| binding.binding);
    bindings.dedup_by_key(|binding| binding.binding);
    bindings
}

/// The MSL binding map naga is given for every entry point: `FrameUniforms` at `[[buffer(0)]]`,
/// `Params` at `[[buffer(1)]]`, slot k's texture (binding 2 + 2k) at `[[texture(k)]]` and its sampler
/// (binding 3 + 2k) at `[[sampler(k)]]`, for each binding of the pass.
pub fn msl_binding_map(bindings: &[HostBinding]) -> BTreeMap<ResourceBinding, msl::BindTarget> {
    let mut resources: BTreeMap<ResourceBinding, msl::BindTarget> = BTreeMap::new();
    for binding in bindings {
        let index = binding.msl_index();
        let target = match binding.resource {
            HostResource::FrameUniforms | HostResource::Params => {
                msl::BindTarget { buffer: Some(index), ..Default::default() }
            }
            HostResource::Texture => msl::BindTarget { texture: Some(index), ..Default::default() },
            HostResource::Sampler => msl::BindTarget {
                sampler: Some(msl::BindSamplerTarget::Resource(index)),
                ..Default::default()
            },
        };
        resources.insert(ResourceBinding { group: HOST_GROUP, binding: binding.binding }, target);
    }
    resources
}

/// The GLSL binding map naga is given: each uniform block's binding point (frame 0, params 1) and
/// slot k's texture unit k, for each binding of the pass. A sampler has no entry: GLSL folds it into
/// its texture.
pub fn glsl_binding_map(bindings: &[HostBinding]) -> BTreeMap<ResourceBinding, u8> {
    bindings
        .iter()
        .filter(|binding| binding.resource != HostResource::Sampler)
        .map(|binding| (ResourceBinding { group: HOST_GROUP, binding: binding.binding }, binding.glsl_unit()))
        .collect()
}

/// MSL with every host binding at the slot the host's Metal pipeline uses ([`msl_binding_map`]). A
/// resource outside the pass's bindings makes naga fail rather than invent a binding.
fn write_msl(
    module: &Module,
    info: &ModuleInfo,
    bindings: &[HostBinding],
) -> Result<(String, Vec<(String, String)>), ShaderError> {
    let resources = msl_binding_map(bindings);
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

/// The name naga's GLSL gives a resource: `(group, binding, name)`.
type GlslName = (u32, u32, String);

/// GLSL ES 3.00 (WebGL 2) for the fragment entry, bound by [`glsl_binding_map`], with the names
/// naga's reflection gives the resources the entry uses: each uniform block's name, and each
/// texture's sampler uniform (for its texture and its sampler). Unused uniforms stay in, so the block
/// and sampler names the WebGL host looks up always exist.
fn write_glsl_fragment(
    module: &Module,
    info: &ModuleInfo,
    entry: &str,
    bindings: &[HostBinding],
) -> Result<(String, Vec<GlslName>), ShaderError> {
    let options = glsl::Options {
        version: glsl::Version::Embedded { version: 300, is_webgl: true },
        writer_flags: glsl::WriterFlags::INCLUDE_UNUSED_ITEMS,
        binding_map: glsl_binding_map(bindings),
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
    let reflection = {
        let mut writer = glsl::Writer::new(
            &mut text,
            module,
            info,
            &options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .map_err(backend_error)?;
        writer.write().map_err(backend_error)?
    };
    let binding_of = |handle: naga::Handle<naga::GlobalVariable>| {
        module.global_variables[handle].binding.as_ref().map(|binding| (binding.group, binding.binding))
    };
    let mut names: Vec<GlslName> = Vec::new();
    for (handle, name) in &reflection.uniforms {
        if let Some((group, binding)) = binding_of(*handle) {
            names.push((group, binding, name.clone()));
        }
    }
    for (name, mapping) in &reflection.texture_mapping {
        for handle in std::iter::once(mapping.texture).chain(mapping.sampler) {
            if let Some((group, binding)) = binding_of(handle) {
                names.push((group, binding, name.clone()));
            }
        }
    }
    names.sort();
    names.dedup();
    Ok((text, names))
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
/// model, an `OpEntryPoint` for every WGSL entry point with its stage, `OriginUpperLeft` on each
/// fragment entry point, and every descriptor set and binding one the WGSL declares (group and
/// binding), each on one variable.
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
    let declared: Vec<(u32, u32)> = module
        .global_variables
        .iter()
        .filter_map(|(_, global)| global.binding.as_ref().map(|binding| (binding.group, binding.binding)))
        .collect();
    let written = info.binding_pairs();
    if let Some(pair) = written.windows(2).find(|pair| pair[0] == pair[1]).map(|pair| pair[0]) {
        return Err(refuse("*", format!("descriptor set {} binding {} is on more than one variable.", pair.0, pair.1)));
    }
    if let Some((set, binding)) = written.iter().find(|&pair| !declared.contains(pair)) {
        return Err(refuse(
            "*",
            format!("the SPIR-V binds descriptor set {set} binding {binding}, which the WGSL doesn't declare."),
        ));
    }
    Ok(())
}

/// The names the WebGL host looks up ([`HostBinding::glsl_name`] for each binding of the pass the
/// shader declares) must be in the GLSL, and every name naga's reflection gives a resource must be
/// the one the host looks up for it: a sampler is folded into its own slot's texture. naga numbers
/// uniform blocks in declaration order, so `Params_block_1Fragment` also needs `FrameUniforms`
/// declared first.
fn check_glsl_names(
    glsl: &str,
    names: &[GlslName],
    bindings: &[HostBinding],
    reflection: &Reflection,
    fragment_entry: &str,
) -> Vec<String> {
    let mut problems = Vec::new();
    for binding in bindings {
        if binding.resource == HostResource::Sampler || reflection.resource(HOST_GROUP, binding.binding).is_none() {
            continue;
        }
        let name = binding.glsl_name();
        if !glsl_declares(glsl, &name) {
            let hint = match binding.resource {
                HostResource::FrameUniforms | HostResource::Params => {
                    " Declare `frame` (binding 0) before `params` (binding 1)."
                }
                _ => "",
            };
            problems.push(format!(
                "The GLSL ES 3.00 output has no `{name}`, which the WebGL host looks up for @binding({}) (`{}`).{hint}",
                binding.binding, binding.var_name
            ));
        }
    }
    for (group, binding, name) in names {
        let expected = if *group == HOST_GROUP {
            bindings.iter().find(|host| host.binding == *binding).map(HostBinding::glsl_name)
        } else {
            None
        };
        match expected {
            Some(expected) if expected == *name => {}
            Some(expected) => problems.push(format!(
                "naga's GLSL ES 3.00 names @group({group}) @binding({binding}) `{name}`; the WebGL host looks it up \
                 as `{expected}`."
            )),
            None => problems.push(format!(
                "naga's GLSL ES 3.00 binds @group({group}) @binding({binding}) as `{name}`, which the WebGL host \
                 doesn't look up."
            )),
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

/// Whether `name` is a whole identifier in the GLSL.
fn glsl_declares(glsl: &str, name: &str) -> bool {
    glsl.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|word| word == name)
}

/// One shader pass to compile: the route an exporter (or any host) takes for a `wgsl` pass of a skin
/// or a module manifest's `wgsl` target.
#[derive(Debug, Clone, Copy)]
pub struct ShaderPass<'a> {
    /// The pass's params and inputs, in the module manifest's representation (params in order with
    /// their types, hidden ones included; inputs with their kinds and ports). Its `targets` aren't
    /// read: `libs` say what to link.
    pub view: &'a ModuleView,
    /// The pass's WGSL: a kernel (`fn shade`) or a complete module.
    pub source: &'a str,
    /// What diagnostics call the source (`shaders/currents.wgsl`).
    pub label: &'a str,
    /// Libs by name (`lt::hash`: a `wgsl` target's `libs`, a skin pass's `uses`).
    pub libs: &'a [String],
    /// `feedback: true` (§4.3): the pass also reads its own last frame, bound as `prev` in the slot
    /// after its texture inputs.
    pub feedback: bool,
    /// Searched for `spices/wgsl/<name>.wgsl` before the drawer.
    pub module_dir: Option<&'a Path>,
    /// The spice drawer (`libs/spices`).
    pub spices_dir: Option<&'a Path>,
    /// Reads the libs' files instead of the filesystem ([`WgslInput::files`]).
    pub files: Option<SourceFiles<'a>>,
    pub targets: TargetSet,
}

impl<'a> ShaderPass<'a> {
    /// A pass with no libs, no feedback and no folders, written to every target.
    pub fn new(view: &'a ModuleView, source: &'a str, label: &'a str) -> ShaderPass<'a> {
        ShaderPass {
            view,
            source,
            label,
            libs: &[],
            feedback: false,
            module_dir: None,
            spices_dir: None,
            files: None,
            targets: TargetSet::ALL,
        }
    }

    /// What the host binds for the pass ([`HostLayout::for_pass`]).
    pub fn layout(&self) -> Result<HostLayout, ShaderError> {
        HostLayout::for_pass(self.view, self.feedback)
    }
}

/// Compiles one pass against the layout its params and inputs make ([`ShaderPass::layout`]). A
/// kernel gets the generated prelude (canonical frame, `Params`, a texture and sampler per texture
/// input and for feedback, `lt_dpdy` / `lt_grad`) and entry points; a complete module is checked
/// against the same layout. [`CompiledShader::to_shader_bundle_json`] is the artifact: the targets
/// with the frame layout, `PackedLayout` and binding map of this compile.
pub fn compile_pass(pass: &ShaderPass<'_>) -> Result<CompiledShader, ShaderError> {
    let host = pass.layout()?;
    compile_wgsl(&WgslInput {
        source: pass.source,
        label: pass.label,
        libs: pass.libs,
        host: Some(&host),
        module_dir: pass.module_dir,
        spices_dir: pass.spices_dir,
        files: pass.files,
        mode: WgslMode::Auto,
        targets: pass.targets,
    })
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
    let libs = module.wgsl_target().map(|target| target.libs.clone()).unwrap_or_default();
    compile_pass(&ShaderPass { libs: &libs, module_dir, spices_dir, targets, ..ShaderPass::new(&module, source, label) })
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
    fn a_kernel_ships_its_frame_packed_layout_and_binding_map() {
        let host = host();
        let compiled = compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(KERNEL, "k.wgsl") }).unwrap();
        assert_eq!(compiled.frame, Some(FrameLayout::Canonical));
        assert_eq!(compiled.reflection.frame_layout(), Some(FrameLayout::Canonical));
        let bound: Vec<u32> = compiled.bindings.iter().map(|slot| slot.binding).collect();
        assert_eq!(bound, [0, 1]);
        assert_eq!(read_spirv(compiled.spirv.as_deref().unwrap()).unwrap().binding_pairs(), [(0, 0), (0, 1)]);

        let bundle = compiled.to_shader_bundle_json();
        assert_eq!(bundle["targets"], compiled.to_bundle_json()["targets"]);
        assert_eq!(bundle["frame_layout"]["layout"], "canonical");
        assert_eq!(bundle["frame_layout"]["size"], 48);
        assert_eq!(bundle["frame_layout"]["y_sign"]["glsl_es300"], 1.0);
        assert_eq!(bundle["frame_layout"]["y_sign"]["metal_msl"], -1.0);
        assert_eq!(
            bundle["packed_layout"],
            json!({ "packing": "std140", "size": 16, "params": [{ "param": "gain", "kind": "number", "type": "f32", "offset": 0, "size": 4 }] })
        );
        assert_eq!(bundle["binding_map"][0]["msl"], "buffer(0)");
        assert_eq!(bundle["binding_map"][1]["glsl"], "Params_block_1Fragment");
        assert_eq!(bundle["binding_map"][1]["spirv"], json!({ "descriptor_set": 0, "binding": 1 }));
        assert_eq!(bundle["binding_map"][1]["declared"], true);
        // The schema's CompiledShaderBundle reads it and keeps the three as unknown keys.
        let typed: dotwork_runtime::schema::CompiledShaderBundle = serde_json::from_value(bundle.clone()).unwrap();
        assert_eq!(typed.unknown.get("packed_layout"), Some(&bundle["packed_layout"]));
        assert_eq!(compiled.to_json()["binding_map"], bundle["binding_map"]);
    }

    /// Source image, mask, an overlay pass's surface and a video; a trigger takes no slot.
    fn five_slot_view() -> ModuleView {
        ModuleView::from_json(&json!({
            "inputs": [
                { "id": "source", "kind": "image", "port": "surface" },
                { "id": "mask", "kind": "mask", "port": "surface" },
                { "id": "overlay", "kind": "surface", "port": "surface" },
                { "id": "clip", "kind": "video" },
                { "id": "tap", "kind": "trigger" }
            ],
            "params": [{ "id": "gain", "type": "number" }]
        }))
        .unwrap()
    }

    /// Samples every slot of [`five_slot_view`] with feedback, each texture with its own sampler.
    const FIVE_SLOT_KERNEL: &str = "\
fn shade(uv: vec2<f32>) -> vec4<f32> {
    let base = textureSample(source_tex, source_samp, uv);
    let matte = textureSample(mask_tex, mask_samp, uv).r;
    let title = textureSample(overlay_tex, overlay_samp, uv);
    let film = textureSample(clip_tex, clip_samp, uv);
    let last = textureSample(prev_tex, prev_samp, uv);
    let fresh = mix(base, film, params.gain * matte);
    return mix(mix(fresh, last, 0.9 * frame.calm), title, title.a);
}
";

    /// `name -> attribute` for the arguments of an MSL function: the identifier before each `[[...]]`
    /// in its signature.
    fn msl_arguments(msl: &str, function: &str) -> BTreeMap<String, String> {
        let start = msl.find(&format!(" {function}(")).expect("the MSL defines the function");
        let end = start + msl[start..].find(") {").expect("the signature ends");
        let mut rest = &msl[start..end];
        let mut arguments = BTreeMap::new();
        while let Some(open) = rest.find("[[") {
            let close = open + rest[open..].find("]]").expect("the attribute closes");
            let before = rest[..open].trim_end();
            let name_at = before.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map_or(0, |at| at + 1);
            arguments.insert(before[name_at..].to_string(), rest[open + 2..close].to_string());
            rest = &rest[close + 2..];
        }
        arguments
    }

    #[test]
    fn the_naga_binding_maps_follow_the_pass_bindings() {
        let view = five_slot_view();
        let bindings = HostLayout::for_pass(&view, true).unwrap().bindings();
        let msl = msl_binding_map(&bindings);
        let at = |binding: u32| &msl[&ResourceBinding { group: 0, binding }];
        assert_eq!((at(0).buffer, at(1).buffer), (Some(0), Some(1)));
        assert_eq!(
            [2, 4, 6, 8, 10].map(|binding| at(binding).texture),
            [Some(0), Some(1), Some(2), Some(3), Some(4)]
        );
        for k in 0..5u8 {
            let sampler = &at(3 + 2 * u32::from(k)).sampler;
            assert!(matches!(sampler, Some(msl::BindSamplerTarget::Resource(index)) if *index == k), "{sampler:?}");
        }
        assert_eq!(msl.len(), 12);
        let glsl: Vec<(u32, u8)> =
            glsl_binding_map(&bindings).into_iter().map(|(binding, unit)| (binding.binding, unit)).collect();
        assert_eq!(glsl, [(0, 0), (1, 1), (2, 0), (4, 1), (6, 2), (8, 3), (10, 4)]);
    }

    #[test]
    fn a_pass_binds_every_texture_input_and_its_feedback_on_every_target() {
        let view = five_slot_view();
        let pass = ShaderPass { feedback: true, ..ShaderPass::new(&view, FIVE_SLOT_KERNEL, "five.wgsl") };
        let compiled = compile_pass(&pass).unwrap();
        assert_eq!(compiled.frame, Some(FrameLayout::Canonical));
        let table: Vec<(u32, &str, String)> = compiled
            .bindings
            .iter()
            .map(|binding| (binding.binding, binding.var_name.as_str(), binding.msl_attribute()))
            .collect();
        let expected = [
            (0, "frame", "buffer(0)"),
            (1, "params", "buffer(1)"),
            (2, "source_tex", "texture(0)"),
            (3, "source_samp", "sampler(0)"),
            (4, "mask_tex", "texture(1)"),
            (5, "mask_samp", "sampler(1)"),
            (6, "overlay_tex", "texture(2)"),
            (7, "overlay_samp", "sampler(2)"),
            (8, "clip_tex", "texture(3)"),
            (9, "clip_samp", "sampler(3)"),
            (10, "prev_tex", "texture(4)"),
            (11, "prev_samp", "sampler(4)"),
        ];
        assert_eq!(table, expected.map(|(binding, name, msl)| (binding, name, msl.to_string())));

        // Metal: naga put each resource at the table's index in fs_main's signature.
        let msl = compiled.metal_msl.as_deref().unwrap();
        let fs = &compiled.metal_entry_points.iter().find(|(wgsl, _)| wgsl == "fs_main").unwrap().1;
        let arguments = msl_arguments(msl, fs);
        for binding in &compiled.bindings {
            assert_eq!(arguments.get(&binding.var_name), Some(&binding.msl_attribute()), "{msl}");
        }
        assert!(!msl.contains("[[user(fake"), "{msl}");

        // GLSL: naga's own reflection names each resource the way the host looks it up, and the text
        // declares every name.
        let (module, info) = parse_and_validate(&compiled.wgsl, &compiled.segments).unwrap();
        let (_, names) = write_glsl_fragment(&module, &info, "fs_main", &compiled.bindings).unwrap();
        let looked_up: Vec<GlslName> =
            compiled.bindings.iter().map(|binding| (0, binding.binding, binding.glsl_name())).collect();
        assert_eq!(names, looked_up);
        let glsl = compiled.glsl_es300.as_deref().unwrap();
        for name in ["_group_0_binding_6_fs", "_group_0_binding_8_fs", "_group_0_binding_10_fs"] {
            assert!(glsl_declares(glsl, name), "{name}");
        }

        // SPIR-V: one variable at each (set 0, binding) of the table.
        let pairs = read_spirv(compiled.spirv.as_deref().unwrap()).unwrap().binding_pairs();
        assert_eq!(pairs, compiled.bindings.iter().map(HostBinding::spirv_binding).collect::<Vec<_>>());

        // The emitted table is the pass's, from its input list.
        let map = compiled.to_shader_bundle_json()["binding_map"].clone();
        assert_eq!(map.as_array().unwrap().len(), 12);
        assert_eq!(
            map[10],
            json!({
                "group": 0, "binding": 10, "name": "prev_tex", "resource": "texture", "slot": 4, "role": "feedback",
                "input": "prev", "wgsl_type": "texture_2d<f32>", "msl": "texture(4)", "glsl": "_group_0_binding_10_fs",
                "glsl_unit": 4, "spirv": { "descriptor_set": 0, "binding": 10 }, "declared": true
            })
        );
        assert_eq!(map[6]["input"], "overlay");
        assert_eq!(map[8]["role"], "video");
    }

    #[test]
    fn a_complete_module_reads_the_inputs_the_host_binds() {
        let view = five_slot_view();
        let layout = HostLayout::for_pass(&view, false).unwrap();
        let complete = format!("{}\n{KERNEL}\n{ENTRY_POINTS_WGSL}", layout.prelude_wgsl());
        let compiled = compile_wgsl(&WgslInput { host: Some(&layout), ..WgslInput::new(&complete, "c.wgsl") }).unwrap();
        assert_eq!(compiled.mode, WgslMode::Complete);
        assert_eq!(compiled.bindings.len(), 10);

        let problems = |source: &str| match compile_wgsl(&WgslInput { host: Some(&layout), ..WgslInput::new(source, "c.wgsl") })
        {
            Err(ShaderError::HostContract(problems)) => problems,
            other => panic!("expected a host contract error, got {other:?}"),
        };
        assert_eq!(
            problems(&complete.replace("var clip_tex", "var film_tex")),
            ["`film_tex` at @group(0) @binding(8): the host binds `clip_tex` there, filled from input \"clip\"."]
        );
        let extra = complete.replace("\n\nfn lt_dpdy", "\n@group(0) @binding(12) var extra_tex: texture_2d<f32>;\n\nfn lt_dpdy");
        assert_eq!(
            problems(&extra),
            [
                "`extra_tex` at @group(0) @binding(12) is texture slot 5's texture, but no input fills slot 5: the inputs \
                 fill slot 0 (source), slot 1 (mask), slot 2 (overlay), slot 3 (clip)."
            ]
        );
    }

    #[test]
    fn a_saved_legacy_frame_is_read_from_its_reflection() {
        let host = host();
        let legacy = format!(
            "{}\n{}\n@group(0) @binding(0) var<uniform> frame: FrameUniforms;\n@group(0) @binding(1) var<uniform> params: Params;\n\
             struct VsOut {{ @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, }}\n{KERNEL}\n{ENTRY_POINTS_WGSL}",
            FrameLayout::Legacy.wgsl_struct(),
            host.params.wgsl_struct()
        );
        let compiled = compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(&legacy, "saved.wgsl") }).unwrap();
        assert_eq!(compiled.mode, WgslMode::Complete);
        assert_eq!(compiled.frame, Some(FrameLayout::Legacy));
        assert_eq!(compiled.to_shader_bundle_json()["frame_layout"]["size"], 32);
        assert_eq!(compiled.to_shader_bundle_json()["frame_layout"]["y_sign"], Value::Null);
        assert!(compiled.notes.iter().any(|note| note.starts_with("FrameUniforms is the legacy 32-byte frame")));

        // A frame that is neither is refused, and the difference is named against the canonical one.
        let odd = legacy.replace("    calm: f32,\n", "    calm: f32,\n    aspect: f32,\n");
        match compile_wgsl(&WgslInput { host: Some(&host), ..WgslInput::new(&odd, "odd.wgsl") }).unwrap_err() {
            ShaderError::HostContract(problems) => {
                assert!(
                    problems
                        .iter()
                        .any(|problem| problem.starts_with("FrameUniforms:") && problem.contains("field 8")),
                    "{problems:?}"
                )
            }
            other => panic!("expected a host contract error, got {other}"),
        }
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
