//! Strict `portable-gpu` compiler for cross-platform custom engines running identically on
//! Apple Metal (MSL 2.4), WebGPU (re-emitted WGSL), and WebGL2 (GLSL ES 3.00 VS+FS).
//!
//! Enforces the common-subset WGSL profile at compile time with structured `file:line:col` +
//! 1-line fix recipes, generates single-source per-instance vertex layouts (WGSL struct,
//! zero-alloc TS writer, Metal `MTLVertexDescriptor`, WebGL2 attribute pointers), and emits
//! content-hashed multi-backend shader bundles.

use std::collections::BTreeMap;

use naga::back::{glsl, msl, wgsl as wgsl_back};
use naga::front::wgsl;
use naga::proc::{BoundsCheckPolicies, Layouter};
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use naga::{
    AddressSpace, ArraySize, Binding, Expression, ImageClass, Module, ResourceBinding, ShaderStage,
    Span, TypeInner,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::shader::enforce_highp;

/// Hard resource budgets enforced across Metal, WebGPU, and WebGL2.
pub const MAX_PORTABLE_VERTEX_ATTRIBS: usize = 16;
pub const MAX_PORTABLE_VARYINGS: usize = 15;
pub const MAX_PORTABLE_TEXTURE_DIM: u32 = 2048;
/// Metal buffer index where vertex/instance buffers begin (uniform buffers occupy 0..15).
pub const METAL_INSTANCE_BUFFER_INDEX: u32 = 16;
pub const PORTABLE_GPU_PROFILE_VERSION: &str = "portable-gpu/v1+naga-24";

/// Structured compile-time diagnostic with exact source position and a 1-line fix recipe
/// wired directly into Studio's "Fix with AI" card and CLI output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableGpuDiagnostic {
    pub code: String,
    pub message: String,
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub fix_recipe: String,
}

impl PortableGpuDiagnostic {
    pub fn format_one_line(&self) -> String {
        format!(
            "{}:{}:{}: [{}] {} — Fix: {}",
            self.file, self.line, self.col, self.code, self.message, self.fix_recipe
        )
    }
}

/// Allowed per-instance vertex attribute formats (identical across Metal, WebGPU, and WebGL2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstanceFormat {
    #[serde(rename = "f32")]
    F32,
    #[serde(rename = "f32x2")]
    F32x2,
    #[serde(rename = "f32x3")]
    F32x3,
    #[serde(rename = "f32x4")]
    F32x4,
    #[serde(rename = "unorm8x4")]
    Unorm8x4,
    #[serde(rename = "u32")]
    U32,
}

impl InstanceFormat {
    pub fn byte_size(self) -> u32 {
        match self {
            Self::F32 | Self::Unorm8x4 | Self::U32 => 4,
            Self::F32x2 => 8,
            Self::F32x3 => 12,
            Self::F32x4 => 16,
        }
    }

    pub fn wgsl_type(self) -> &'static str {
        match self {
            Self::F32 => "f32",
            Self::F32x2 => "vec2<f32>",
            Self::F32x3 => "vec3<f32>",
            Self::F32x4 | Self::Unorm8x4 => "vec4<f32>",
            Self::U32 => "u32",
        }
    }

    pub fn metal_vertex_format(self) -> &'static str {
        match self {
            Self::F32 => "float",
            Self::F32x2 => "float2",
            Self::F32x3 => "float3",
            Self::F32x4 => "float4",
            Self::Unorm8x4 => "uchar4Normalized",
            Self::U32 => "uint",
        }
    }

    pub fn webgpu_format(self) -> &'static str {
        match self {
            Self::F32 => "float32",
            Self::F32x2 => "float32x2",
            Self::F32x3 => "float32x3",
            Self::F32x4 => "float32x4",
            Self::Unorm8x4 => "unorm8x4",
            Self::U32 => "uint32",
        }
    }

    /// WebGL2 `(components, glTypeName, normalized, integerAttrib)` descriptor.
    pub fn webgl2_descriptor(self) -> (u32, &'static str, bool, bool) {
        match self {
            Self::F32 => (1, "FLOAT", false, false),
            Self::F32x2 => (2, "FLOAT", false, false),
            Self::F32x3 => (3, "FLOAT", false, false),
            Self::F32x4 => (4, "FLOAT", false, false),
            Self::Unorm8x4 => (4, "UNSIGNED_BYTE", true, false),
            Self::U32 => (1, "UNSIGNED_INT", false, true),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceFieldSpec {
    pub name: String,
    pub format: InstanceFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledInstanceAttribute {
    pub name: String,
    pub location: u32,
    pub format: InstanceFormat,
    pub offset_bytes: u32,
    pub size_bytes: u32,
    pub wgsl_type: String,
    pub metal_format: String,
    pub webgpu_format: String,
    pub webgl2_components: u32,
    pub webgl2_type: String,
    pub webgl2_normalized: bool,
    pub webgl2_integer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledInstanceLayout {
    pub stride_bytes: u32,
    pub metal_buffer_index: u32,
    pub attributes: Vec<CompiledInstanceAttribute>,
    pub wgsl_struct: String,
    pub ts_writer: String,
}

/// Compiles a single-source `instanceLayout` from `schema.json` into a packed vertex descriptor,
/// WGSL `InstanceIn` struct, and zero-alloc TypeScript `DataView` writer.
pub fn compile_instance_layout(
    fields: &[InstanceFieldSpec],
    file: &str,
) -> Result<CompiledInstanceLayout, Vec<PortableGpuDiagnostic>> {
    if fields.len() > MAX_PORTABLE_VERTEX_ATTRIBS {
        return Err(vec![PortableGpuDiagnostic {
            code: "portable_gpu.max_vertex_attribs".to_string(),
            message: format!(
                "instanceLayout declares {} attributes, exceeding portable-gpu limit of {MAX_PORTABLE_VERTEX_ATTRIBS}.",
                fields.len()
            ),
            file: file.to_string(),
            line: 1,
            col: 1,
            fix_recipe: format!(
                "Pack instance fields into <= {MAX_PORTABLE_VERTEX_ATTRIBS} locations (e.g. combine scalars into f32x4 or use unorm8x4 for RGBA)."
            ),
        }]);
    }

    let mut attributes = Vec::with_capacity(fields.len());
    let mut offset = 0u32;
    let mut wgsl_lines = vec!["struct InstanceIn {".to_string()];
    let mut ts_params = Vec::with_capacity(fields.len());
    let mut ts_writes = Vec::new();

    for (idx, field) in fields.iter().enumerate() {
        let loc = idx as u32;
        let size = field.format.byte_size();
        // Every allowed format is a multiple of 4 bytes, keeping Metal/WebGPU/WebGL2 stride aligned.
        let (gl_comps, gl_type, gl_norm, gl_int) = field.format.webgl2_descriptor();
        attributes.push(CompiledInstanceAttribute {
            name: field.name.clone(),
            location: loc,
            format: field.format,
            offset_bytes: offset,
            size_bytes: size,
            wgsl_type: field.format.wgsl_type().to_string(),
            metal_format: field.format.metal_vertex_format().to_string(),
            webgpu_format: field.format.webgpu_format().to_string(),
            webgl2_components: gl_comps,
            webgl2_type: gl_type.to_string(),
            webgl2_normalized: gl_norm,
            webgl2_integer: gl_int,
        });
        wgsl_lines.push(format!(
            "    @location({loc}) {}: {},",
            field.name,
            field.format.wgsl_type()
        ));

        match field.format {
            InstanceFormat::F32 => {
                ts_params.push(format!("{}: number", field.name));
                ts_writes.push(format!(
                    "  view.setFloat32(base + {offset}, {}, true);",
                    field.name
                ));
            }
            InstanceFormat::F32x2 => {
                ts_params.push(format!("{}X: number, {}Y: number", field.name, field.name));
                ts_writes.push(format!(
                    "  view.setFloat32(base + {offset}, {}X, true);\n  view.setFloat32(base + {}, {}Y, true);",
                    field.name,
                    offset + 4,
                    field.name
                ));
            }
            InstanceFormat::F32x3 => {
                ts_params.push(format!(
                    "{}X: number, {}Y: number, {}Z: number",
                    field.name, field.name, field.name
                ));
                ts_writes.push(format!(
                    "  view.setFloat32(base + {offset}, {}X, true);\n  view.setFloat32(base + {}, {}Y, true);\n  view.setFloat32(base + {}, {}Z, true);",
                    field.name,
                    offset + 4,
                    field.name,
                    offset + 8,
                    field.name
                ));
            }
            InstanceFormat::F32x4 => {
                ts_params.push(format!(
                    "{}X: number, {}Y: number, {}Z: number, {}W: number",
                    field.name, field.name, field.name, field.name
                ));
                ts_writes.push(format!(
                    "  view.setFloat32(base + {offset}, {}X, true);\n  view.setFloat32(base + {}, {}Y, true);\n  view.setFloat32(base + {}, {}Z, true);\n  view.setFloat32(base + {}, {}W, true);",
                    field.name,
                    offset + 4,
                    field.name,
                    offset + 8,
                    field.name,
                    offset + 12,
                    field.name
                ));
            }
            InstanceFormat::Unorm8x4 => {
                ts_params.push(format!(
                    "{}R: number, {}G: number, {}B: number, {}A: number",
                    field.name, field.name, field.name, field.name
                ));
                ts_writes.push(format!(
                    "  view.setUint8(base + {offset}, Math.max(0, Math.min(255, Math.round({}R * 255))));\n  view.setUint8(base + {}, Math.max(0, Math.min(255, Math.round({}G * 255))));\n  view.setUint8(base + {}, Math.max(0, Math.min(255, Math.round({}B * 255))));\n  view.setUint8(base + {}, Math.max(0, Math.min(255, Math.round({}A * 255))));",
                    field.name,
                    offset + 1,
                    field.name,
                    offset + 2,
                    field.name,
                    offset + 3,
                    field.name
                ));
            }
            InstanceFormat::U32 => {
                ts_params.push(format!("{}: number", field.name));
                ts_writes.push(format!(
                    "  view.setUint32(base + {offset}, {} >>> 0, true);",
                    field.name
                ));
            }
        }
        offset += size;
    }

    wgsl_lines.push("};".to_string());
    let stride = offset;
    let ts_writer = format!(
        "export const INSTANCE_STRIDE_BYTES = {stride};\nexport function writeInstance(\n  view: DataView,\n  index: number,\n  {}\n): void {{\n  const base = index * {stride};\n{}\n}}\n",
        ts_params.join(",\n  "),
        ts_writes.join("\n")
    );

    Ok(CompiledInstanceLayout {
        stride_bytes: stride,
        metal_buffer_index: METAL_INSTANCE_BUFFER_INDEX,
        attributes,
        wgsl_struct: wgsl_lines.join("\n"),
        ts_writer,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PortableBlendMode {
    #[default]
    None,
    PremultipliedAlpha,
    Additive,
    Multiply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PortableLoadOp {
    #[default]
    Clear,
    Load,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PortableTextureColorSpace {
    #[default]
    Srgb,
    Linear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PortableTextureFilter {
    #[default]
    Linear,
    Nearest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PortableTextureWrap {
    #[default]
    Clamp,
    Repeat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableAssetTextureSpec {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub color_space: PortableTextureColorSpace,
    #[serde(default)]
    pub filter: PortableTextureFilter,
    #[serde(default)]
    pub wrap: PortableTextureWrap,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableGpuPassRequest {
    pub id: String,
    pub wgsl_source: String,
    pub file: String,
    #[serde(default)]
    pub blend: PortableBlendMode,
    #[serde(default)]
    pub load_op: PortableLoadOp,
    #[serde(default)]
    pub is_final_present: bool,
    /// Feedback format when pass uses ping-pong feedback; ONLY `"rgba16float"` is permitted.
    #[serde(default)]
    pub feedback_format: Option<String>,
    #[serde(default)]
    pub instance_layout: Vec<InstanceFieldSpec>,
    #[serde(default)]
    pub asset_textures: Vec<PortableAssetTextureSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflectedUniformField {
    pub name: String,
    pub offset: u32,
    pub size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflectedUniformBlock {
    pub name: String,
    pub group: u32,
    pub binding: u32,
    pub size_bytes: u32,
    pub alignment: u32,
    pub fields: Vec<ReflectedUniformField>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledPortableGpuPass {
    pub id: String,
    pub profile: String,
    pub content_hash: String,
    pub blend: PortableBlendMode,
    pub load_op: PortableLoadOp,
    pub is_final_present: bool,
    pub feedback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    pub wgsl: String,
    pub metal_msl: String,
    pub glsl_es300_vs: String,
    pub glsl_es300_fs: String,
    /// Per-stage reflected GLSL UBO block names (WebGL2 MUST bind both VS and FS blocks!).
    pub glsl_vertex_ubo_blocks: Vec<String>,
    pub glsl_fragment_ubo_blocks: Vec<String>,
    pub glsl_uses_first_instance_uniform: bool,
    pub uniform_blocks: Vec<ReflectedUniformBlock>,
    pub instance_layout: Option<CompiledInstanceLayout>,
}

fn span_to_line_col(source: &str, span: Span) -> (u32, u32) {
    let start = span.to_range().map(|r| r.start).unwrap_or(0).min(source.len());
    let prefix = &source[..start];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32 + 1;
    let col = prefix
        .rfind('\n')
        .map(|i| (start - i) as u32)
        .unwrap_or(start as u32 + 1);
    (line, col)
}

/// Validates WGSL source strictly against the `portable-gpu` profile (common subset across
/// Apple Metal MSL 2.4, WebGPU, and WebGL2 GLSL ES 3.00).
pub fn validate_portable_gpu_wgsl(
    source: &str,
    file: &str,
) -> Result<(Module, ModuleInfo), Vec<PortableGpuDiagnostic>> {
    let module = match wgsl::parse_str(source) {
        Ok(m) => m,
        Err(err) => {
            let loc = err.location(source);
            let (line, col) = loc
                .map(|l| (l.line_number, l.line_position))
                .unwrap_or((1, 1));
            return Err(vec![PortableGpuDiagnostic {
                code: "portable_gpu.wgsl_syntax".to_string(),
                message: err.message().to_string(),
                file: file.to_string(),
                line,
                col,
                fix_recipe: "Fix the WGSL syntax error at the reported line and column.".to_string(),
            }]);
        }
    };

    let mut diags = Vec::new();

    // 1. Reject `@compute` entry points and verify both `vs_main` + `fs_main` exist.
    let mut has_vs = false;
    let mut has_fs = false;
    for ep in &module.entry_points {
        match ep.stage {
            ShaderStage::Compute => {
                diags.push(PortableGpuDiagnostic {
                    code: "portable_gpu.no_compute_stage".to_string(),
                    message: format!(
                        "Compute entry point `{}` is disallowed in portable-gpu (WebGL2 has no compute shaders).",
                        ep.name
                    ),
                    file: file.to_string(),
                    line: 1,
                    col: 1,
                    fix_recipe: "Replace `@compute` with a `@vertex` + `@fragment` ping-pong feedback pass using `rgba16float`.".to_string(),
                });
            }
            ShaderStage::Vertex => {
                if ep.name == "vs_main" {
                    has_vs = true;
                }
                let mut attrib_count = 0usize;
                for arg in &ep.function.arguments {
                    attrib_count += count_location_bindings(&module, arg.ty, arg.binding.as_ref());
                }
                if attrib_count > MAX_PORTABLE_VERTEX_ATTRIBS {
                    diags.push(PortableGpuDiagnostic {
                        code: "portable_gpu.max_vertex_attribs".to_string(),
                        message: format!(
                            "Vertex shader `{}` uses {attrib_count} vertex attributes (max {MAX_PORTABLE_VERTEX_ATTRIBS}).",
                            ep.name
                        ),
                        file: file.to_string(),
                        line: 1,
                        col: 1,
                        fix_recipe: format!(
                            "Pack vertex/instance inputs into <= {MAX_PORTABLE_VERTEX_ATTRIBS} `@location` slots (derive quad corners from `@builtin(vertex_index)`)."
                        ),
                    });
                }
                if let Some(res) = &ep.function.result {
                    let varyings = count_location_bindings(&module, res.ty, res.binding.as_ref());
                    if varyings > MAX_PORTABLE_VARYINGS {
                        diags.push(PortableGpuDiagnostic {
                            code: "portable_gpu.max_varyings".to_string(),
                            message: format!(
                                "Vertex shader `{}` outputs {varyings} varyings (max {MAX_PORTABLE_VARYINGS}).",
                                ep.name
                            ),
                            file: file.to_string(),
                            line: 1,
                            col: 1,
                            fix_recipe: format!(
                                "Pack inter-stage outputs into <= {MAX_PORTABLE_VARYINGS} `@location` fields."
                            ),
                        });
                    }
                }
            }
            ShaderStage::Fragment => {
                if ep.name == "fs_main" {
                    has_fs = true;
                }
            }
        }
    }

    if !has_vs || !has_fs {
        let missing = match (has_vs, has_fs) {
            (false, false) => "vs_main and fs_main",
            (false, true) => "vs_main",
            (true, false) => "fs_main",
            (true, true) => unreachable!(),
        };
        diags.push(PortableGpuDiagnostic {
            code: "portable_gpu.missing_stage".to_string(),
            message: format!("portable-gpu pass must declare both `@vertex fn vs_main` and `@fragment fn fs_main` (missing {missing})."),
            file: file.to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Define `@vertex fn vs_main(...)` and `@fragment fn fs_main(...)` entry points.".to_string(),
        });
    }

    // 2. Reject `var<storage>`, storage textures, atomics, and runtime-sized arrays.
    for (handle, gv) in module.global_variables.iter() {
        let span = module.global_variables.get_span(handle);
        let (line, col) = span_to_line_col(source, span);
        if matches!(gv.space, AddressSpace::Storage { .. }) {
            let name = gv.name.as_deref().unwrap_or("<unnamed>");
            diags.push(PortableGpuDiagnostic {
                code: "portable_gpu.no_storage_buffer".to_string(),
                message: format!(
                    "Storage buffer `var<storage>` (`{name}`) is disallowed in portable-gpu (unsupported on WebGL2)."
                ),
                file: file.to_string(),
                line,
                col,
                fix_recipe: "Use `var<uniform>`, per-instance vertex attributes (`instanceLayout`), or an `rgba16float` feedback texture instead.".to_string(),
            });
        }
        if let TypeInner::Image {
            class: ImageClass::Storage { .. },
            ..
        } = module.types[gv.ty].inner
        {
            let name = gv.name.as_deref().unwrap_or("<unnamed>");
            diags.push(PortableGpuDiagnostic {
                code: "portable_gpu.no_storage_texture".to_string(),
                message: format!(
                    "Storage texture `{name}` (`texture_storage_*`) is disallowed in portable-gpu (unsupported on WebGL2)."
                ),
                file: file.to_string(),
                line,
                col,
                fix_recipe: "Render to an offscreen `rgba16float` pass target and read it via `texture_2d<f32>` + `sampler`.".to_string(),
            });
        }
    }

    for (handle, ty) in module.types.iter() {
        let span = module.types.get_span(handle);
        let (line, col) = span_to_line_col(source, span);
        match &ty.inner {
            TypeInner::Atomic(_) => {
                diags.push(PortableGpuDiagnostic {
                    code: "portable_gpu.no_atomics".to_string(),
                    message: "Atomic types (`atomic<u32>` / `atomic<i32>`) are disallowed in portable-gpu.".to_string(),
                    file: file.to_string(),
                    line,
                    col,
                    fix_recipe: "Remove atomics and accumulate values with additive or premultiplied-alpha fragment blending.".to_string(),
                });
            }
            TypeInner::Array {
                size: ArraySize::Dynamic,
                ..
            } => {
                diags.push(PortableGpuDiagnostic {
                    code: "portable_gpu.no_array_length".to_string(),
                    message: "Runtime-sized arrays (`array<T>`) are disallowed in portable-gpu.".to_string(),
                    file: file.to_string(),
                    line,
                    col,
                    fix_recipe: "Use a fixed-size array `array<T, N>` or per-instance vertex attributes.".to_string(),
                });
            }
            _ => {}
        }
    }

    // Check `arrayLength(...)` expressions in all functions and entry points.
    for (_, func) in module.functions.iter() {
        check_func_exprs(func, source, file, &mut diags);
    }
    for ep in &module.entry_points {
        check_func_exprs(&ep.function, source, file, &mut diags);
    }

    if !diags.is_empty() {
        return Err(diags);
    }

    // 3. Naga strict validation with zero optional capabilities.
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module).map_err(|err| {
        let (line, col) = err
            .spans()
            .next()
            .map(|(s, _)| span_to_line_col(source, *s))
            .unwrap_or((1, 1));
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.naga_validation".to_string(),
            message: err.as_inner().to_string(),
            file: file.to_string(),
            line,
            col,
            fix_recipe: "Resolve the WGSL type/binding validation error reported by Naga.".to_string(),
        }]
    })?;

    Ok((module, info))
}

fn check_func_exprs(
    func: &naga::Function,
    source: &str,
    file: &str,
    diags: &mut Vec<PortableGpuDiagnostic>,
) {
    for (handle, expr) in func.expressions.iter() {
        if matches!(expr, Expression::ArrayLength(_)) {
            let (line, col) = span_to_line_col(source, func.expressions.get_span(handle));
            diags.push(PortableGpuDiagnostic {
                code: "portable_gpu.no_array_length".to_string(),
                message: "`arrayLength(...)` is disallowed in portable-gpu (requires storage buffers).".to_string(),
                file: file.to_string(),
                line,
                col,
                fix_recipe: "Pass element counts through a `var<uniform>` field instead of calling `arrayLength`.".to_string(),
            });
        }
    }
}

fn count_location_bindings(
    module: &Module,
    ty: naga::Handle<naga::Type>,
    direct_binding: Option<&Binding>,
) -> usize {
    if matches!(direct_binding, Some(Binding::Location { .. })) {
        return 1;
    }
    if let TypeInner::Struct { members, .. } = &module.types[ty].inner {
        return members
            .iter()
            .filter(|m| matches!(m.binding, Some(Binding::Location { .. })))
            .count();
    }
    0
}

fn build_msl_binding_map(module: &Module) -> msl::BindingMap {
    let mut map = msl::BindingMap::new();
    let mut next_buffer = 0u8;
    let mut next_texture = 0u8;
    let mut next_sampler = 0u8;

    let mut globals: Vec<_> = module
        .global_variables
        .iter()
        .filter_map(|(_, gv)| gv.binding.clone().map(|b| (b, gv.ty, gv.space)))
        .collect();
    globals.sort_by_key(|(b, _, _)| (b.group, b.binding));

    for (binding, ty, space) in globals {
        let target = match (&module.types[ty].inner, space) {
            (_, AddressSpace::Uniform) => {
                let slot = next_buffer;
                next_buffer = next_buffer.saturating_add(1);
                msl::BindTarget {
                    buffer: Some(slot),
                    ..Default::default()
                }
            }
            (TypeInner::Image { .. }, _) => {
                let slot = next_texture;
                next_texture = next_texture.saturating_add(1);
                msl::BindTarget {
                    texture: Some(slot),
                    ..Default::default()
                }
            }
            (TypeInner::Sampler { .. }, _) => {
                let slot = next_sampler;
                next_sampler = next_sampler.saturating_add(1);
                msl::BindTarget {
                    sampler: Some(msl::BindSamplerTarget::Resource(slot)),
                    ..Default::default()
                }
            }
            _ => msl::BindTarget::default(),
        };
        map.insert(binding, target);
    }
    map
}

fn build_glsl_binding_map(module: &Module) -> glsl::BindingMap {
    let mut map = glsl::BindingMap::new();
    let mut bindings: Vec<ResourceBinding> = module
        .global_variables
        .iter()
        .filter_map(|(_, gv)| gv.binding.clone())
        .collect();
    bindings.sort_by_key(|b| (b.group, b.binding));
    for (idx, rb) in bindings.into_iter().enumerate() {
        map.insert(rb, idx as u8);
    }
    map
}

fn reflect_uniform_blocks(module: &Module) -> Vec<ReflectedUniformBlock> {
    let mut layouter = Layouter::default();
    if layouter.update(module.to_ctx()).is_err() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (_, gv) in module.global_variables.iter() {
        if gv.space != AddressSpace::Uniform {
            continue;
        }
        let Some(ref binding) = gv.binding else { continue };
        let ty = &module.types[gv.ty];
        let layout = layouter[gv.ty];
        let mut fields = Vec::new();
        if let TypeInner::Struct { members, .. } = &ty.inner {
            for m in members {
                let m_layout = layouter[m.ty];
                fields.push(ReflectedUniformField {
                    name: m.name.clone().unwrap_or_default(),
                    offset: m.offset,
                    size: m_layout.size,
                });
            }
        }
        out.push(ReflectedUniformBlock {
            name: gv
                .name
                .clone()
                .or_else(|| ty.name.clone())
                .unwrap_or_else(|| format!("uniform_{}_{}", binding.group, binding.binding)),
            group: binding.group,
            binding: binding.binding,
            size_bytes: layout.size,
            alignment: layout.alignment.round_up(1),
            fields,
        });
    }
    out.sort_by_key(|b| (b.group, b.binding));
    out
}

fn extract_glsl_ubo_blocks(glsl_src: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    for line in glsl_src.lines() {
        let trimmed = line.trim();
        let rest = trimmed
            .strip_prefix("layout(std140) uniform ")
            .or_else(|| trimmed.strip_prefix("uniform "));
        if let Some(rest) = rest {
            if let Some(brace_pos) = rest.find('{') {
                let name = rest[..brace_pos].trim();
                if !name.is_empty() && !name.contains(' ') {
                    blocks.push(name.to_string());
                }
            }
        }
    }
    blocks
}

fn emit_glsl_stage(
    module: &Module,
    info: &ModuleInfo,
    stage: ShaderStage,
    entry: &str,
    flags: glsl::WriterFlags,
    bindings: glsl::BindingMap,
    file: &str,
) -> Result<String, Vec<PortableGpuDiagnostic>> {
    let options = glsl::Options {
        version: glsl::Version::Embedded {
            version: 300,
            is_webgl: true,
        },
        writer_flags: flags,
        binding_map: bindings,
        ..Default::default()
    };
    let pipeline = glsl::PipelineOptions {
        shader_stage: stage,
        entry_point: entry.to_string(),
        multiview: None,
    };
    let mut out = String::new();
    let mut writer = glsl::Writer::new(
        &mut out,
        module,
        info,
        &options,
        &pipeline,
        BoundsCheckPolicies::default(),
    )
    .map_err(|e| {
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.glsl_emit".to_string(),
            message: format!("GLSL ES 3.00 {entry} writer init failed: {e}"),
            file: file.to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Simplify WGSL constructs for GLSL ES 3.00 compatibility.".to_string(),
        }]
    })?;
    writer.write().map_err(|e| {
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.glsl_emit".to_string(),
            message: format!("GLSL ES 3.00 {entry} emit failed: {e}"),
            file: file.to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Simplify WGSL constructs for GLSL ES 3.00 compatibility.".to_string(),
        }]
    })?;
    Ok(out)
}

/// Validates and compiles a single `portable-gpu` pass into Metal MSL 2.4, GLSL ES 3.00 VS+FS,
/// canonical re-emitted WGSL, reflected std140 uniform layouts, and single-source `instanceLayout`.
pub fn compile_portable_gpu_pass(
    req: &PortableGpuPassRequest,
) -> Result<CompiledPortableGpuPass, Vec<PortableGpuDiagnostic>> {
    let mut diags = Vec::new();

    // Validate pass-level portable-gpu invariants before shader compilation.
    if req.is_final_present && req.load_op == PortableLoadOp::Load {
        diags.push(PortableGpuDiagnostic {
            code: "portable_gpu.present_load_op".to_string(),
            message: format!(
                "Pass `{}` sets `loadOp: \"load\"` on the final present pass (only offscreen passes support `loadOp: \"load\"`).",
                req.id
            ),
            file: req.file.clone(),
            line: 1,
            col: 1,
            fix_recipe: "Keep accumulation in an offscreen `rgba16float` pass (`loadOp: \"load\"`) and copy it to the swapchain in a final present pass (`loadOp: \"clear\"`).".to_string(),
        });
    }

    if let Some(fmt) = req.feedback_format.as_deref() {
        if fmt != "rgba16float" && fmt != "rgba16_float" {
            diags.push(PortableGpuDiagnostic {
                code: "portable_gpu.feedback_format".to_string(),
                message: format!(
                    "Pass `{}` requests feedback format `{fmt}`, but portable-gpu feedback targets MUST be linear `rgba16float`.",
                    req.id
                ),
                file: req.file.clone(),
                line: 1,
                col: 1,
                fix_recipe: "Change feedback format to `\"rgba16float\"` (never 32-bit float or rgba8).".to_string(),
            });
        }
    }

    for tex in &req.asset_textures {
        let max_dim = tex.width.unwrap_or(0).max(tex.height.unwrap_or(0));
        if max_dim > MAX_PORTABLE_TEXTURE_DIM {
            diags.push(PortableGpuDiagnostic {
                code: "portable_gpu.max_texture_dim".to_string(),
                message: format!(
                    "Static asset texture `{}` ({}) exceeds max dimension {MAX_PORTABLE_TEXTURE_DIM}px (got {max_dim}px).",
                    tex.id, tex.path
                ),
                file: req.file.clone(),
                line: 1,
                col: 1,
                fix_recipe: format!(
                    "Resize `{}` to <= {MAX_PORTABLE_TEXTURE_DIM}x{MAX_PORTABLE_TEXTURE_DIM}px for guaranteed WebGL2 & iOS Metal portability.",
                    tex.path
                ),
            });
        }
    }

    let compiled_layout = if req.instance_layout.is_empty() {
        None
    } else {
        match compile_instance_layout(&req.instance_layout, &req.file) {
            Ok(layout) => Some(layout),
            Err(mut layout_diags) => {
                diags.append(&mut layout_diags);
                None
            }
        }
    };

    if !diags.is_empty() {
        return Err(diags);
    }

    let (module, info) = validate_portable_gpu_wgsl(&req.wgsl_source, &req.file)?;

    // 1. Re-emitted canonical WGSL (ensures WebGPU/Tint/Safari uniformity matches Naga).
    let canonical_wgsl =
        wgsl_back::write_string(&module, &info, wgsl_back::WriterFlags::empty()).map_err(|e| {
            vec![PortableGpuDiagnostic {
                code: "portable_gpu.wgsl_emit".to_string(),
                message: format!("Canonical WGSL re-emission failed: {e}"),
                file: req.file.clone(),
                line: 1,
                col: 1,
                fix_recipe: "Check WGSL types and bindings for standard WGSL compatibility.".to_string(),
            }]
        })?;

    // 2. Metal MSL 2.4 (vs_main + fs_main, uniforms at buffer(0..15), vertex buffer at 16+).
    let msl_resources = build_msl_binding_map(&module);
    let per_entry_point_map: BTreeMap<String, msl::EntryPointResources> = module
        .entry_points
        .iter()
        .map(|ep| {
            (
                ep.name.clone(),
                msl::EntryPointResources {
                    resources: msl_resources.clone(),
                    ..Default::default()
                },
            )
        })
        .collect();
    let msl_opts = msl::Options {
        lang_version: (2, 4),
        per_entry_point_map,
        fake_missing_bindings: false,
        ..Default::default()
    };
    let (metal_msl, _) =
        msl::write_string(&module, &info, &msl_opts, &msl::PipelineOptions::default()).map_err(
            |e| {
                vec![PortableGpuDiagnostic {
                    code: "portable_gpu.msl_emit".to_string(),
                    message: format!("Metal MSL 2.4 emit failed: {e}"),
                    file: req.file.clone(),
                    line: 1,
                    col: 1,
                    fix_recipe: "Check resource bindings and vertex attribute types for Metal MSL 2.4.".to_string(),
                }]
            },
        )?;

    // 3. GLSL ES 3.00 Vertex + Fragment (ADJUST_COORDINATE_SPACE on offscreen FBOs so top-left Y
    // matches Metal/WebGPU; final present pass skips Y-flip so the swapchain displays right-side-up).
    let mut glsl_flags = glsl::WriterFlags::INCLUDE_UNUSED_ITEMS;
    if !req.is_final_present {
        glsl_flags |= glsl::WriterFlags::ADJUST_COORDINATE_SPACE;
    }
    let glsl_bindings = build_glsl_binding_map(&module);
    let glsl_es300_vs = emit_glsl_stage(
        &module,
        &info,
        ShaderStage::Vertex,
        "vs_main",
        glsl_flags,
        glsl_bindings.clone(),
        &req.file,
    )?;
    let raw_fs = emit_glsl_stage(
        &module,
        &info,
        ShaderStage::Fragment,
        "fs_main",
        glsl_flags,
        glsl_bindings,
        &req.file,
    )?;
    let glsl_es300_fs = enforce_highp(raw_fs).map_err(|e| {
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.glsl_highp".to_string(),
            message: format!("GLSL highp enforcement failed: {e}"),
            file: req.file.clone(),
            line: 1,
            col: 1,
            fix_recipe: "Ensure fragment shader uses standard f32/i32 precision compatible with WebGL2.".to_string(),
        }]
    })?;

    let glsl_vertex_ubo_blocks = extract_glsl_ubo_blocks(&glsl_es300_vs);
    let glsl_fragment_ubo_blocks = extract_glsl_ubo_blocks(&glsl_es300_fs);
    let glsl_uses_first_instance_uniform = glsl_es300_vs.contains("naga_vs_first_instance");
    let uniform_blocks = reflect_uniform_blocks(&module);

    // 4. Deterministic content hash covering Naga version + profile + all compiled outputs.
    let mut hasher = Sha256::new();
    hasher.update(PORTABLE_GPU_PROFILE_VERSION.as_bytes());
    hasher.update(b"\0");
    hasher.update(canonical_wgsl.as_bytes());
    hasher.update(b"\0");
    hasher.update(metal_msl.as_bytes());
    hasher.update(b"\0");
    hasher.update(glsl_es300_vs.as_bytes());
    hasher.update(b"\0");
    hasher.update(glsl_es300_fs.as_bytes());
    let content_hash = format!("sha256:{:x}", hasher.finalize());

    Ok(CompiledPortableGpuPass {
        id: req.id.clone(),
        profile: PORTABLE_GPU_PROFILE_VERSION.to_string(),
        content_hash,
        blend: req.blend,
        load_op: req.load_op,
        is_final_present: req.is_final_present,
        feedback: req.feedback_format.is_some(),
        feedback_format: req.feedback_format.clone(),
        scale: None,
        inputs: Vec::new(),
        wgsl: canonical_wgsl,
        metal_msl,
        glsl_es300_vs,
        glsl_es300_fs,
        glsl_vertex_ubo_blocks,
        glsl_fragment_ubo_blocks,
        glsl_uses_first_instance_uniform,
        uniform_blocks,
        instance_layout: compiled_layout,
    })
}

/// Compiles an in-memory map of files for a `portable-gpu` custom engine (`schema.json`,
/// `engine.ts` / `engine.js` + local modules, and `passes/*.wgsl`) into a self-contained `.dotwork`
/// bundle JSON artifact (`runtimeClass: "portable-gpu"`) executable directly on Apple Metal +
/// `JavaScriptCore`, WebGPU, and WebGL2.
pub fn compile_portable_gpu_engine_files(
    files: &BTreeMap<String, String>,
) -> Result<serde_json::Value, Vec<PortableGpuDiagnostic>> {
    let schema_raw = files.get("schema.json").cloned().ok_or_else(|| {
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.missing_schema".to_string(),
            message: "Missing `schema.json` in portable-gpu engine files.".to_string(),
            file: "schema.json".to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Create a valid `schema.json` with `\"runtime\": \"portable-gpu\"`.".to_string(),
        }]
    })?;
    let schema_val: serde_json::Value = serde_json::from_str(&schema_raw).map_err(|e| {
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.invalid_schema".to_string(),
            message: format!("Invalid schema.json: {e}"),
            file: "schema.json".to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Fix JSON syntax in schema.json.".to_string(),
        }]
    })?;

    let runtime_kind = schema_val
        .get("runtime")
        .and_then(|v| v.as_str())
        .unwrap_or("web-dom");
    if runtime_kind != "portable-gpu" {
        return Err(vec![PortableGpuDiagnostic {
            code: "portable_gpu.wrong_runtime".to_string(),
            message: format!(
                "Engine schema declares `runtime: \"{runtime_kind}\"`, expected `\"portable-gpu\"`."
            ),
            file: "schema.json".to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Set `\"runtime\": \"portable-gpu\"` in schema.json.".to_string(),
        }]);
    }

    let engine_id = schema_val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("custom/engine")
        .to_string();
    let title = schema_val
        .get("label")
        .and_then(|v| v.as_str())
        .unwrap_or(&engine_id)
        .to_string();
    let max_instances = schema_val
        .get("maxInstances")
        .and_then(|v| v.as_u64())
        .map(|n| n.clamp(1, 65_536) as usize)
        .unwrap_or(1024);

    let mut instance_fields: Vec<InstanceFieldSpec> = Vec::new();
    if let Some(arr) = schema_val.get("instanceLayout").and_then(|v| v.as_array()) {
        for item in arr {
            let field: InstanceFieldSpec = serde_json::from_value(item.clone()).map_err(|e| {
                vec![PortableGpuDiagnostic {
                    code: "portable_gpu.invalid_instance_layout".to_string(),
                    message: format!("Invalid instanceLayout field in schema.json: {e}"),
                    file: "schema.json".to_string(),
                    line: 1,
                    col: 1,
                    fix_recipe: "Use `{ \"name\": \"...\", \"format\": \"f32|f32x2|f32x3|f32x4|unorm8x4|u32\" }`.".to_string(),
                }]
            })?;
            instance_fields.push(field);
        }
    }

    // Discover passes/*.wgsl deterministically (non-present passes sorted first, present.wgsl last).
    let mut wgsl_entries: Vec<(String, String, String)> = Vec::new();
    for (rel, content) in files {
        let norm = rel.trim_start_matches("./");
        if let Some(rest) = norm.strip_prefix("passes/") {
            if let Some(stem) = rest.strip_suffix(".wgsl") {
                if !stem.contains('/') && !stem.is_empty() {
                    wgsl_entries.push((stem.to_string(), norm.to_string(), content.clone()));
                }
            }
        }
    }
    wgsl_entries.sort_by(|a, b| {
        let a_present = a.0 == "present";
        let b_present = b.0 == "present";
        a_present.cmp(&b_present).then_with(|| a.1.cmp(&b.1))
    });
    if wgsl_entries.is_empty() {
        return Err(vec![PortableGpuDiagnostic {
            code: "portable_gpu.missing_passes".to_string(),
            message: "No `.wgsl` shader passes found under `passes/`.".to_string(),
            file: "passes/".to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Add at least one `passes/<name>.wgsl` pass (and `passes/present.wgsl`).".to_string(),
        }]);
    }

    let mut compiled_passes = Vec::with_capacity(wgsl_entries.len());
    let mut compiled_layout: Option<CompiledInstanceLayout> = None;
    for (stem, rel, wgsl_source) in wgsl_entries {
        let is_present = stem == "present";
        let req = PortableGpuPassRequest {
            id: stem,
            wgsl_source,
            file: rel,
            blend: if is_present {
                PortableBlendMode::None
            } else {
                PortableBlendMode::PremultipliedAlpha
            },
            load_op: if is_present {
                PortableLoadOp::Clear
            } else {
                PortableLoadOp::Load
            },
            is_final_present: is_present,
            feedback_format: if is_present {
                None
            } else {
                Some("rgba16float".to_string())
            },
            instance_layout: if is_present {
                Vec::new()
            } else {
                instance_fields.clone()
            },
            asset_textures: Vec::new(),
        };
        let compiled = compile_portable_gpu_pass(&req)?;
        if compiled_layout.is_none() {
            compiled_layout = compiled.instance_layout.clone();
        }
        compiled_passes.push(compiled);
    }

    // Bundle `engine.ts` (or `engine.js`) in-process via `oxc` as a zero-DOM `PortableGpuEngine` IIFE script.
    let mut code_files = BTreeMap::new();
    for (rel, content) in files {
        let norm = rel.trim_start_matches("./");
        let ext = std::path::Path::new(norm)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        if matches!(ext, "ts" | "tsx" | "js" | "mjs" | "json") {
            code_files.insert(norm.to_string(), content.clone());
        }
    }
    code_files.insert("schema.json".to_string(), schema_raw);
    let entry_file = if code_files.contains_key("engine.ts") {
        "engine.ts"
    } else if code_files.contains_key("engine.js") {
        "engine.js"
    } else {
        "engine.ts"
    };
    let bundled = crate::code_bundler::bundle_code_entry(
        &code_files,
        entry_file,
        crate::code_bundler::BundleTarget::PortableGpuEngine,
    );
    if !bundled.ok {
        return Err(bundled
            .diagnostics
            .into_iter()
            .map(|d| PortableGpuDiagnostic {
                code: "portable_gpu.script_bundle".to_string(),
                message: d.message,
                file: d.file.unwrap_or_else(|| entry_file.to_string()),
                line: d.line.unwrap_or(1),
                col: d.column.unwrap_or(1),
                fix_recipe: "Fix the TypeScript/JavaScript error in engine.ts.".to_string(),
            })
            .collect());
    }

    let mut script_hasher = Sha256::new();
    script_hasher.update(bundled.js.as_bytes());
    let script_sha = format!("sha256:{:x}", script_hasher.finalize());

    let stride_bytes = compiled_layout
        .as_ref()
        .map(|l| l.stride_bytes)
        .unwrap_or(20);

    Ok(serde_json::json!({
        "format": "dotwork.bundle",
        "version": 1,
        "runtimeClass": "portable-gpu",
        "capabilities": ["portable-gpu", "gpu-engine-js"],
        "id": engine_id,
        "title": title,
        "portableGpu": {
            "profile": PORTABLE_GPU_PROFILE_VERSION,
            "maxInstances": max_instances,
            "strideBytes": stride_bytes,
            "fixedStepSecs": 1.0 / 60.0,
            "seed": 42,
            "instanceLayout": compiled_layout,
            "passes": compiled_passes,
        },
        "scripts": [
            {
                "role": "gpu-engine",
                "entry": "engine.js",
                "sha256": script_sha,
                "source": bundled.js,
            }
        ],
    }))
}

/// Attaches a lowered `.pc` generic-engine scene (`nodes`, `tokens`, `params`) onto a compiled
/// `portable-gpu` `.dotwork` bundle JSON so Apple Metal (`DotworkView`) renders the authored
/// Paperclip scene nodes & tokens directly (with live `.role(...)` / `.param(...)` / `.driver(...)`
/// overrides layered on top at runtime).
pub fn attach_portable_gpu_scene(
    bundle: &mut serde_json::Value,
    generic_payload: &serde_json::Value,
    component_name: Option<&str>,
) {
    let mut nodes: Vec<serde_json::Value> = Vec::new();
    let mut params = serde_json::Map::new();
    if let Some(comps) = generic_payload.get("components").and_then(|v| v.as_array()) {
        let chosen = component_name
            .and_then(|want| {
                comps
                    .iter()
                    .find(|c| c.get("name").and_then(|v| v.as_str()) == Some(want))
            })
            .or_else(|| {
                comps
                    .iter()
                    .find(|c| c.get("isPublic").and_then(|v| v.as_bool()) == Some(true))
            })
            .or_else(|| comps.first());
        if let Some(comp) = chosen {
            if let Some(root) = comp.get("root") {
                if !root.is_null() {
                    nodes.push(root.clone());
                }
            }
            if let Some(p_obj) = comp.get("props").and_then(|v| v.as_object()) {
                for (k, v) in p_obj {
                    if !v.is_null() {
                        params.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    }
    if nodes.is_empty() {
        if let Some(frames) = generic_payload.get("frames").and_then(|v| v.as_array()) {
            nodes.extend(frames.iter().cloned());
        }
    }
    let tokens = generic_payload
        .get("tokens")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let scene = serde_json::json!({
        "nodes": nodes,
        "tokens": tokens,
        "params": params,
        "drivers": {},
        "variants": {},
    });
    if let Some(pg) = bundle
        .get_mut("portableGpu")
        .and_then(|v| v.as_object_mut())
    {
        pg.insert("scene".to_string(), scene);
    }
}

/// Compiles a complete `portable-gpu` custom engine directory (`schema.json` + `engine.ts` +
/// nested helper `.ts`/`.js`/`.json` modules + `passes/*.wgsl`) into a self-contained `.dotwork`
/// bundle JSON artifact (`runtimeClass: "portable-gpu"`) executable directly on Apple Metal +
/// `JavaScriptCore`, WebGPU, and WebGL2.
pub fn compile_portable_gpu_engine_dir(
    engine_dir: &std::path::Path,
) -> Result<serde_json::Value, Vec<PortableGpuDiagnostic>> {
    fn collect_recursive(
        root: &std::path::Path,
        dir: &std::path::Path,
        files: &mut BTreeMap<String, String>,
    ) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') || matches!(name, "node_modules" | "dist" | "target") {
                continue;
            }
            if p.is_dir() {
                collect_recursive(root, &p, files);
            } else if p.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                if matches!(ext, "ts" | "tsx" | "js" | "mjs" | "json" | "wgsl") {
                    if let (Ok(rel), Ok(content)) =
                        (p.strip_prefix(root), std::fs::read_to_string(&p))
                    {
                        let key = rel.to_string_lossy().replace('\\', "/");
                        files.insert(key, content);
                    }
                }
            }
        }
    }

    let mut files = BTreeMap::new();
    let schema_path = engine_dir.join("schema.json");
    let schema_raw = std::fs::read_to_string(&schema_path).map_err(|e| {
        vec![PortableGpuDiagnostic {
            code: "portable_gpu.missing_schema".to_string(),
            message: format!("Failed to read {}: {e}", schema_path.display()),
            file: "schema.json".to_string(),
            line: 1,
            col: 1,
            fix_recipe: "Create a valid `schema.json` with `\"runtime\": \"portable-gpu\"`.".to_string(),
        }]
    })?;
    collect_recursive(engine_dir, engine_dir, &mut files);
    files.insert("schema.json".to_string(), schema_raw);

    compile_portable_gpu_engine_files(&files)
}

/// Canonical single-source WGSL shaders owned by `dotwork-brushwork` (re-exported for compiler callers).
pub use dotwork_brushwork::shaders::{
    BRUSHWORK_BLOOM_H_WGSL, BRUSHWORK_BLOOM_V_WGSL, BRUSHWORK_MAX_INSTANCES,
    BRUSHWORK_PRESENT_WGSL, BRUSHWORK_STROKES_WGSL,
};

/// Compiles the canonical 4-pass Brushwork WGSL pipeline (`brushwork-strokes` -> `brushwork-bloom-h`
/// -> `brushwork-bloom-v` -> `brushwork-present`) through Naga into Apple Metal (MSL 2.4), WebGPU
/// (WGSL), and WebGL2 (GLSL ES 3.00) in one build step.
///
/// Memoized via `OnceLock` because both WGSL inputs and layout descriptors are compile-time constants:
/// subsequent Brushwork rolls and craft variants skip redundant Naga shader compilation completely.
pub fn compile_brushwork_portable_gpu() -> Result<serde_json::Value, Vec<PortableGpuDiagnostic>> {
    static CACHED: std::sync::OnceLock<Result<serde_json::Value, Vec<PortableGpuDiagnostic>>> =
        std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| compile_brushwork_portable_gpu_uncached())
        .clone()
}

fn compile_brushwork_portable_gpu_uncached() -> Result<serde_json::Value, Vec<PortableGpuDiagnostic>> {
    let instance_fields = vec![
        InstanceFieldSpec {
            name: "p0".to_string(),
            format: InstanceFormat::F32x2,
        },
        InstanceFieldSpec {
            name: "p1".to_string(),
            format: InstanceFormat::F32x2,
        },
        InstanceFieldSpec {
            name: "size_depth".to_string(),
            format: InstanceFormat::F32x2,
        },
        InstanceFieldSpec {
            name: "color".to_string(),
            format: InstanceFormat::Unorm8x4,
        },
        InstanceFieldSpec {
            name: "brush".to_string(),
            format: InstanceFormat::Unorm8x4,
        },
        InstanceFieldSpec {
            name: "motion".to_string(),
            format: InstanceFormat::F32x2,
        },
        InstanceFieldSpec {
            name: "taper".to_string(),
            format: InstanceFormat::Unorm8x4,
        },
        InstanceFieldSpec {
            name: "material".to_string(),
            format: InstanceFormat::Unorm8x4,
        },
    ];
    let compiled_layout = compile_instance_layout(&instance_fields, "brushwork_strokes.wgsl")?;
    let strokes_pass = compile_portable_gpu_pass(&PortableGpuPassRequest {
        id: "brushwork-strokes".to_string(),
        wgsl_source: BRUSHWORK_STROKES_WGSL.to_string(),
        file: "brushwork_strokes.wgsl".to_string(),
        blend: PortableBlendMode::PremultipliedAlpha,
        load_op: PortableLoadOp::Clear,
        is_final_present: false,
        feedback_format: None,
        instance_layout: instance_fields,
        asset_textures: Vec::new(),
    })?;
    let mut bloom_h_pass = compile_portable_gpu_pass(&PortableGpuPassRequest {
        id: "brushwork-bloom-h".to_string(),
        wgsl_source: BRUSHWORK_BLOOM_H_WGSL.to_string(),
        file: "brushwork_bloom_h.wgsl".to_string(),
        blend: PortableBlendMode::None,
        load_op: PortableLoadOp::Clear,
        is_final_present: false,
        feedback_format: None,
        instance_layout: Vec::new(),
        asset_textures: Vec::new(),
    })?;
    bloom_h_pass.scale = Some(0.5);
    bloom_h_pass.inputs = vec!["brushwork-strokes".to_string()];

    let mut bloom_v_pass = compile_portable_gpu_pass(&PortableGpuPassRequest {
        id: "brushwork-bloom-v".to_string(),
        wgsl_source: BRUSHWORK_BLOOM_V_WGSL.to_string(),
        file: "brushwork_bloom_v.wgsl".to_string(),
        blend: PortableBlendMode::None,
        load_op: PortableLoadOp::Clear,
        is_final_present: false,
        feedback_format: None,
        instance_layout: Vec::new(),
        asset_textures: Vec::new(),
    })?;
    bloom_v_pass.scale = Some(0.5);
    bloom_v_pass.inputs = vec!["brushwork-bloom-h".to_string()];

    let mut present_pass = compile_portable_gpu_pass(&PortableGpuPassRequest {
        id: "brushwork-present".to_string(),
        wgsl_source: BRUSHWORK_PRESENT_WGSL.to_string(),
        file: "brushwork_present.wgsl".to_string(),
        blend: PortableBlendMode::None,
        load_op: PortableLoadOp::Clear,
        is_final_present: true,
        feedback_format: None,
        instance_layout: Vec::new(),
        asset_textures: Vec::new(),
    })?;
    present_pass.inputs = vec![
        "brushwork-strokes".to_string(),
        "brushwork-bloom-v".to_string(),
    ];

    Ok(serde_json::json!({
        "profile": PORTABLE_GPU_PROFILE_VERSION,
        "maxInstances": BRUSHWORK_MAX_INSTANCES,
        "strideBytes": compiled_layout.stride_bytes,
        "fixedStepSecs": 1.0 / 60.0,
        "seed": 42,
        "instanceLayout": compiled_layout,
        "passes": [strokes_pass, bloom_h_pass, bloom_v_pass, present_pass],
    }))
}

#[cfg(test)]
mod t43_tests {
    use super::*;

    const MINIMAL_WGSL: &str = r#"
struct Frame { res: vec2<f32>, time: f32, dt: f32 };
@group(0) @binding(0) var<uniform> frame: Frame;
@vertex fn vs_main(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
@fragment fn fs_main() -> @location(0) vec4<f32> {
    return vec4<f32>(frame.time, 0.0, 0.0, 1.0);
}
"#;

    #[test]
    fn compiled_portable_gpu_pass_emits_feedback_metadata_for_metal_parity() {
        let fb_pass = compile_portable_gpu_pass(&PortableGpuPassRequest {
            id: "wash".to_string(),
            wgsl_source: MINIMAL_WGSL.to_string(),
            file: "passes/wash.wgsl".to_string(),
            blend: PortableBlendMode::PremultipliedAlpha,
            load_op: PortableLoadOp::Load,
            is_final_present: false,
            feedback_format: Some("rgba16float".to_string()),
            instance_layout: Vec::new(),
            asset_textures: Vec::new(),
        })
        .expect("compile feedback pass");
        assert!(fb_pass.feedback);
        assert_eq!(fb_pass.feedback_format.as_deref(), Some("rgba16float"));
        let fb_json = serde_json::to_value(&fb_pass).unwrap();
        assert_eq!(fb_json["feedback"], serde_json::json!(true));
        assert_eq!(fb_json["feedbackFormat"], serde_json::json!("rgba16float"));

        let present_pass = compile_portable_gpu_pass(&PortableGpuPassRequest {
            id: "present".to_string(),
            wgsl_source: MINIMAL_WGSL.to_string(),
            file: "passes/present.wgsl".to_string(),
            blend: PortableBlendMode::None,
            load_op: PortableLoadOp::Clear,
            is_final_present: true,
            feedback_format: None,
            instance_layout: Vec::new(),
            asset_textures: Vec::new(),
        })
        .expect("compile present pass");
        assert!(!present_pass.feedback);
        assert!(present_pass.feedback_format.is_none());
        let present_json = serde_json::to_value(&present_pass).unwrap();
        assert_eq!(present_json["feedback"], serde_json::json!(false));
        assert!(present_json.get("feedbackFormat").is_none());
    }

    #[test]
    fn canonical_brushwork_wgsl_compiles_cleanly_to_msl_wgsl_and_glsl_via_naga() {
        let gpu = compile_brushwork_portable_gpu()
            .expect("brushwork WGSL passes must compile cleanly via Naga");
        assert_eq!(gpu["strideBytes"], serde_json::json!(48));
        assert_eq!(gpu["maxInstances"], serde_json::json!(BRUSHWORK_MAX_INSTANCES));
        let passes = gpu["passes"].as_array().expect("passes array");
        assert_eq!(passes.len(), 4);
        assert_eq!(passes[0]["id"], "brushwork-strokes");
        assert_eq!(passes[1]["id"], "brushwork-bloom-h");
        assert_eq!(passes[2]["id"], "brushwork-bloom-v");
        assert_eq!(passes[3]["id"], "brushwork-present");
        let msl0 = passes[0]["metalMsl"].as_str().expect("strokes metalMsl");
        let msl3 = passes[3]["metalMsl"].as_str().expect("present metalMsl");
        assert!(msl0.contains("vs_main") && msl0.contains("fs_main"));
        assert!(msl3.contains("vs_main") && msl3.contains("fs_main"));
        assert!(passes[0]["glslEs300Vs"].as_str().unwrap().contains("#version 300 es"));
        assert!(passes[0]["glslEs300Fs"].as_str().unwrap().contains("#version 300 es"));
        assert!(passes[0]["wgsl"].as_str().unwrap().contains("fn vs_main"));
    }

    #[test]
    fn example_watercolor_and_marker_portable_gpu_engines_compile_for_apple_metal() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("repo root");

        for (slug, expected_id, expected_stride) in [
            ("watercolor-sim", "custom/watercolor", 20usize),
            ("marker", "custom/marker", 72usize),
        ] {
            let dir = repo_root
                .join("examples")
                .join("paperclip")
                .join("engines")
                .join(slug);
            let mut bundle = compile_portable_gpu_engine_dir(&dir)
                .unwrap_or_else(|e| panic!("compile {slug}: {e:?}"));
            assert_eq!(bundle["runtimeClass"], "portable-gpu");
            assert_eq!(bundle["id"], expected_id);
            assert_eq!(
                bundle["portableGpu"]["strideBytes"],
                serde_json::json!(expected_stride)
            );
            let passes = bundle["portableGpu"]["passes"].as_array().expect("passes");
            assert!(passes.len() >= 2, "{slug} should have render + present passes");
            for pass in passes {
                let msl = pass["metalMsl"].as_str().expect("metalMsl");
                assert!(msl.contains("vs_main") && msl.contains("fs_main"));
            }
            let script = bundle["scripts"][0]["source"].as_str().expect("engine.js");
            assert!(script.contains("__dotworkGpuEngine"), "{slug} IIFE missing global");

            let fake_generic = serde_json::json!({
                "tokens": { "accent": "#52ffd8" },
                "components": [{
                    "name": "Demo",
                    "isPublic": true,
                    "props": { "wetness": 0.8 },
                    "root": { "tag": "Paper", "args": { "tint": "#f5f0e6" }, "children": [] }
                }]
            });
            attach_portable_gpu_scene(&mut bundle, &fake_generic, Some("Demo"));
            assert_eq!(bundle["portableGpu"]["scene"]["tokens"]["accent"], "#52ffd8");
            assert_eq!(bundle["portableGpu"]["scene"]["nodes"][0]["tag"], "Paper");
            assert_eq!(bundle["portableGpu"]["scene"]["params"]["wetness"], 0.8);
        }
    }

    #[test]
    fn golden_portable_gpu_fixture_matches_live_compiler_and_runtime_schema() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .expect("repo root");
        let engine_dir = repo_root
            .join("examples")
            .join("paperclip")
            .join("engines")
            .join("watercolor-sim");
        let mut live = compile_portable_gpu_engine_dir(&engine_dir)
            .expect("compile watercolor-sim portable-gpu engine");
        let scene_doc = serde_json::json!({
            "tokens": { "accent": "#52ffd8", "surface": "#f5f0e6" },
            "components": [{
                "name": "Demo",
                "isPublic": true,
                "props": { "wetness": 0.72 },
                "root": {
                    "tag": "Paper",
                    "args": { "tint": "#f5f0e6", "wetness": 0.72 },
                    "children": [
                        {
                            "tag": "Wash",
                            "args": { "x": 0.5, "y": 0.5, "radius": 0.25, "color": "#52ffd8" }
                        }
                    ]
                }
            }]
        });
        attach_portable_gpu_scene(&mut live, &scene_doc, Some("Demo"));

        // Must parse & validate cleanly through dotwork-runtime's canonical bundle schema.
        let live_json = serde_json::to_string_pretty(&live).expect("serialize live bundle");
        let parsed: dotwork_runtime::schema::DotworkBundle =
            serde_json::from_str(&live_json).expect("deserialize DotworkBundle");
        assert_eq!(
            parsed.runtime_class,
            dotwork_runtime::schema::RuntimeClass::PortableGpu
        );
        assert!(parsed.portable_gpu.is_some());
        let issues = parsed.problems();
        assert!(
            issues.is_empty(),
            "golden portable-gpu bundle must pass DotworkBundle::problems() cleanly: {issues:?}"
        );

        let fixture_path = manifest_dir
            .join("tests")
            .join("fixtures")
            .join("golden_portable_gpu.dotwork.json");
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            std::fs::create_dir_all(fixture_path.parent().unwrap()).expect("create fixtures dir");
            std::fs::write(&fixture_path, format!("{live_json}\n")).expect("write golden fixture");
        }
        let disk_raw = std::fs::read_to_string(&fixture_path).unwrap_or_else(|e| {
            panic!(
                "missing golden fixture {} ({e}); run UPDATE_GOLDEN=1 cargo test -p dotwork-compiler golden_portable_gpu",
                fixture_path.display()
            )
        });
        let disk_val: serde_json::Value =
            serde_json::from_str(&disk_raw).expect("parse golden fixture JSON");
        assert_eq!(
            live, disk_val,
            "golden_portable_gpu.dotwork.json drifted from live compiler output (re-run with UPDATE_GOLDEN=1)"
        );
    }
}
