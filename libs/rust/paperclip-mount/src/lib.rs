//! `paperclip-mount` — Standalone Paperclip Mount (`.pcm`) compiler.
//!
//! Pure, zero-I/O, zero-`dotwork-*` sibling crate that:
//! 1. Parses `.pcm` files (explicit bindings, `bind ui.*` & `on * -> *` wildcards, nested `each`
//!    editorial collections, variant-matched `each ... match`, conditional `when` submounts, and
//!    typed `slot ... extern` third-party UI adapters).
//! 2. Resolves mounts deterministically with deep type-graph validation against `ui.manifest.v1` +
//!    `machine.manifest.v1`.
//! 3. Emits canonical `binding.evidence.v1` JSON (per-instance coverage, 1:1 edge correspondence,
//!    and mandatory SHA-256 provenance over `.pcm` + manifests) for independent verification by
//!    Air Rail (`rail check --require-binding-evidence`).
//! 4. Generates zero-`any` strict TypeScript React (`--target react`) and Direct-DOM (`--target dom`,
//!    compatible with `@dotwork/pc-dom` `PcDomHandle` / `SlotHandle`) mounts with deduplicated
//!    OR-merged `*Disabled` state gating and real `setSignalDisabled` enforcement.

#![forbid(unsafe_code)]

pub mod ast;
pub mod codegen;
pub mod evidence;
pub mod parser;
pub mod resolve;
pub mod sha256;

use serde_json::Value;

pub use ast::{
    EachBody, ImportDecl, MatchArm, MatchMountArm, MountDecl, MountItem, PcmFile, SignalArg,
    SignalArgValue, Span, SubMountDecl,
};
pub use codegen::{
    emit_dom_mounts, emit_dom_mounts_with_runtime, emit_react_mounts, TargetKind,
};
pub use evidence::{
    render_binding_evidence_json, BindingEvidenceV1, ProvenanceBlock, ProvenanceInput,
    BINDING_EVIDENCE_PRODUCER, BINDING_EVIDENCE_SCHEMA,
};
pub use parser::{parse_pcm, ParseError};
pub use resolve::{
    normalize_workspace_rel_path, resolve_pcm, resolve_relative_pcm_path, ImportLoadError,
    ManifestIndex, MountedInstanceEvidence, PcmSource, ResolveDiagnostic, ResolvedEdge,
    ResolvedMount,
};

/// Raw source-backed manifest input (path + exact UTF-8 bytes) so `paperclip-mount` parses AND
/// computes SHA-256 provenance internally without performing any filesystem I/O.
#[derive(Debug, Clone)]
pub struct ManifestSource {
    pub path: String,
    pub raw_bytes: Vec<u8>,
}

impl ManifestSource {
    pub fn new(path: impl Into<String>, raw_bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            path: path.into(),
            raw_bytes: raw_bytes.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompileOptions {
    pub pcm_path: String,
    pub target: TargetKind,
    pub extra_provenance: Vec<ProvenanceInput>,
}

#[derive(Debug, Clone)]
pub struct CompileOutput {
    pub mounts: Vec<ResolvedMount>,
    pub code: String,
    pub evidences: Vec<BindingEvidenceV1>,
}

impl CompileOutput {
    /// Records the exact SHA-256 of the compiler-emitted `self.code` at `output_path` in every
    /// `binding.evidence.v1` document's `provenance.outputs`. Hashing `self.code` directly inside
    /// `paperclip-mount` guarantees output provenance matches emitted bytes without performing I/O.
    pub fn record_output_provenance(&mut self, output_path: impl Into<String>) {
        let artifact = ProvenanceInput::from_bytes(output_path, self.code.as_bytes());
        for ev in &mut self.evidences {
            ev.provenance.outputs.retain(|o| o.path != artifact.path);
            ev.provenance.outputs.push(artifact.clone());
        }
    }
}

#[derive(Debug)]
pub enum CompileError {
    Parse(ParseError),
    Manifest(String),
    Resolve(Vec<ResolveDiagnostic>),
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompileError::Parse(e) => write!(f, "{e}"),
            CompileError::Manifest(e) => write!(f, "manifest error: {e}"),
            CompileError::Resolve(ds) => {
                for (i, d) in ds.iter().enumerate() {
                    if i > 0 {
                        writeln!(f)?;
                    }
                    write!(f, "{d}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for CompileError {}

/// Compiles a `.pcm` source string against source-backed `ui.manifest.v1` + `machine.manifest.v1`
/// inputs, hashing `.pcm` AND every manifest input directly inside `paperclip-mount` (zero I/O)
/// so `binding.evidence.v1` provenance is guaranteed complete whenever manifests are supplied.
pub fn compile_pcm_verified(
    pcm_src: &str,
    pcm_path: &str,
    ui_sources: &[ManifestSource],
    machine_sources: &[ManifestSource],
    target: TargetKind,
) -> Result<CompileOutput, CompileError> {
    compile_pcm_verified_with_runtime(pcm_src, pcm_path, ui_sources, machine_sources, target, None)
}

/// Like `compile_pcm_verified`, with an optional `dom_runtime_import` specifier (e.g.
/// `"@example/pc-dom"`) for `--target dom` so generated mount files import shared runtime
/// helpers once instead of inlining ~270 lines of preamble per panel.
pub fn compile_pcm_verified_with_runtime(
    pcm_src: &str,
    pcm_path: &str,
    ui_sources: &[ManifestSource],
    machine_sources: &[ManifestSource],
    target: TargetKind,
    dom_runtime_import: Option<&str>,
) -> Result<CompileOutput, CompileError> {
    let root = PcmSource::new(pcm_path, pcm_src);
    compile_pcm_verified_with_imports(
        &root,
        &[],
        ui_sources,
        machine_sources,
        target,
        dom_runtime_import,
    )
}

/// Compiles a root `.pcm` file using a host-provided pure import loader callback (single-pass
/// parsing, path boundary validation, and logical + canonical cycle detection all live inside
/// `paperclip-mount` with zero filesystem I/O). Records the owning root `.pcm` in `source` and
/// hashes the root `.pcm`, every transitively imported fragment, and every manifest input into
/// flat `provenance.inputs`.
pub fn compile_pcm_verified_with_loader<F>(
    root_pcm: &PcmSource,
    load_import: F,
    ui_sources: &[ManifestSource],
    machine_sources: &[ManifestSource],
    target: TargetKind,
    dom_runtime_import: Option<&str>,
) -> Result<CompileOutput, CompileError>
where
    F: FnMut(&str) -> Result<PcmSource, ImportLoadError>,
{
    let mut ui_manifests = Vec::with_capacity(ui_sources.len());
    let mut machine_manifests = Vec::with_capacity(machine_sources.len());
    let mut extra_provenance = Vec::with_capacity(ui_sources.len() + machine_sources.len());

    for src in ui_sources {
        let val: Value = serde_json::from_slice(&src.raw_bytes)
            .map_err(|e| CompileError::Manifest(format!("invalid JSON in '{}': {e}", src.path)))?;
        extra_provenance.push(ProvenanceInput::from_bytes(&src.path, &src.raw_bytes));
        ui_manifests.push(val);
    }
    for src in machine_sources {
        let val: Value = serde_json::from_slice(&src.raw_bytes)
            .map_err(|e| CompileError::Manifest(format!("invalid JSON in '{}': {e}", src.path)))?;
        extra_provenance.push(ProvenanceInput::from_bytes(&src.path, &src.raw_bytes));
        machine_manifests.push(val);
    }

    compile_pcm_internal(
        &root_pcm.src,
        &root_pcm.path,
        root_pcm.canonical_id.clone(),
        load_import,
        &ui_manifests,
        &machine_manifests,
        &CompileOptions {
            pcm_path: root_pcm.effective_provenance_path().to_string(),
            target,
            extra_provenance,
        },
        !ui_sources.is_empty() && !machine_sources.is_empty(),
        dom_runtime_import,
    )
}

/// Convenience wrapper around `compile_pcm_verified_with_loader` for callers supplying an
/// in-memory slice of pre-loaded `.pcm` fragment modules.
pub fn compile_pcm_verified_with_imports(
    root_pcm: &PcmSource,
    imported_pcms: &[PcmSource],
    ui_sources: &[ManifestSource],
    machine_sources: &[ManifestSource],
    target: TargetKind,
    dom_runtime_import: Option<&str>,
) -> Result<CompileOutput, CompileError> {
    let mut by_rel: std::collections::BTreeMap<String, &PcmSource> =
        std::collections::BTreeMap::new();
    for src in imported_pcms {
        let norm = normalize_workspace_rel_path(&src.path).map_err(|msg| {
            CompileError::Resolve(vec![ResolveDiagnostic {
                code: "PCM-IMPORT-ESCAPE",
                message: msg,
                span: Span::default(),
            }])
        })?;
        if let Some(prev) = by_rel.insert(norm.clone(), src) {
            if prev.src != src.src {
                return Err(CompileError::Resolve(vec![ResolveDiagnostic {
                    code: "PCM-IMPORT-CONFLICT",
                    message: format!("conflicting module sources supplied for '{norm}'"),
                    span: Span::default(),
                }]));
            }
        }
    }
    compile_pcm_verified_with_loader(
        root_pcm,
        |target_rel| {
            by_rel.get(target_rel).map(|s| (*s).clone()).ok_or_else(|| {
                ImportLoadError::NotFound(format!("imported .pcm file '{target_rel}' not found"))
            })
        },
        ui_sources,
        machine_sources,
        target,
        dom_runtime_import,
    )
}

/// Compiles a `.pcm` source string against pre-parsed `ui.manifest.v1` + `machine.manifest.v1`
/// JSON documents. Always emits `complete: false` because raw manifest bytes were not hashed by
/// `paperclip-mount`; use `compile_pcm_verified` with `ManifestSource` inputs for closed-mode
/// `complete: true` evidence!
pub fn compile_pcm(
    pcm_src: &str,
    ui_manifests: &[Value],
    machine_manifests: &[Value],
    opts: &CompileOptions,
) -> Result<CompileOutput, CompileError> {
    compile_pcm_internal(
        pcm_src,
        &opts.pcm_path,
        None,
        |target_rel| {
            Err(ImportLoadError::NotFound(format!(
                "imported .pcm file '{target_rel}' not found"
            )))
        },
        ui_manifests,
        machine_manifests,
        opts,
        false,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn compile_pcm_internal<F>(
    pcm_src: &str,
    root_rel_path: &str,
    root_canon_id: Option<String>,
    load_import: F,
    ui_manifests: &[Value],
    machine_manifests: &[Value],
    opts: &CompileOptions,
    manifests_provenance_verified: bool,
    dom_runtime_import: Option<&str>,
) -> Result<CompileOutput, CompileError>
where
    F: FnMut(&str) -> Result<PcmSource, ImportLoadError>,
{
    let ast = parse_pcm(pcm_src).map_err(CompileError::Parse)?;
    let index = ManifestIndex::from_manifests(ui_manifests, machine_manifests)
        .map_err(CompileError::Manifest)?;
    let (mounts, imported_prov) = if ast.imports.is_empty() {
        let mounts = resolve_pcm(&ast, &index).map_err(CompileError::Resolve)?;
        (mounts, Vec::new())
    } else {
        let norm_root = normalize_workspace_rel_path(root_rel_path).map_err(|msg| {
            CompileError::Resolve(vec![ResolveDiagnostic {
                code: "PCM-IMPORT-ESCAPE",
                message: msg,
                span: Span::default(),
            }])
        })?;
        let bundle = resolve::resolve_pcm_with_loader(
            norm_root,
            ast,
            opts.pcm_path.clone(),
            root_canon_id,
            pcm_src.as_bytes().to_vec(),
            load_import,
            &index,
        )
        .map_err(CompileError::Resolve)?;
        (bundle.mounts, bundle.imported_provenance)
    };

    let mut prov_inputs = vec![ProvenanceInput::from_bytes(
        &opts.pcm_path,
        pcm_src.as_bytes(),
    )];
    for (frag_path, frag_bytes) in imported_prov {
        prov_inputs.push(ProvenanceInput::from_bytes(frag_path, &frag_bytes));
    }
    prov_inputs.extend(opts.extra_provenance.iter().cloned());

    let code = match opts.target {
        TargetKind::React => emit_react_mounts(&mounts),
        TargetKind::Dom => emit_dom_mounts_with_runtime(&mounts, dom_runtime_import),
    };
    let pcm_components: Vec<String> = {
        let mut seen = std::collections::BTreeSet::new();
        let mut ordered = Vec::with_capacity(mounts.len());
        for m in &mounts {
            if seen.insert(m.component.clone()) {
                ordered.push(m.component.clone());
            }
        }
        ordered
    };
    let evidences = mounts
        .iter()
        .map(|m| {
            evidence::emit_binding_evidence_v1(
                &opts.pcm_path,
                m,
                opts.target.as_str(),
                pcm_components.clone(),
                prov_inputs.clone(),
                manifests_provenance_verified,
            )
        })
        .collect();

    Ok(CompileOutput {
        mounts,
        code,
        evidences,
    })
}
