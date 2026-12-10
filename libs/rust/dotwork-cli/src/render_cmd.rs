//! `dotwork render <in> --out <file.png>`
//!
//! Renders a frame to PNG from:
//! - A `.dotwork` bundle, skin folder (`skin.json`), or module folder (`module.json`) using
//!   `dotwork-eval` + headless `wgpu` (from `dotwork-brushwork::wgpu`).
//! - A raster image (`.png`, `.jpg`, `.jpeg`) painted through `dotwork-brushwork` on headless GPU.
//! - A Paperclip `.pc` file (`target dotwork/skin`, `target dotwork/brushwork`, or `target html`).
//! - A legacy look folder (`look.json`).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Instant;

use base64::Engine as _;
use dotwork_headless_render::wgpu;
use dotwork_runtime::eval::{
    FrameClock, FrameRecord, HexColor, LiveRuntime, ModuleSet, RenderDocument,
    SceneTransitionRequest, Surface,
};
use dotwork_compiler::export::{
    encode_png, published_bundle, write_atomic, PackedBundle, Remix, RenderedFrame, SlotFill,
};
use dotwork_runtime::schema::skin::SKIN_FILE;
use dotwork_runtime::schema::Platform;
use serde_json::{json, Value};

use crate::export_cmd::load_or_compile_bundle;
use crate::{infer_mime, parse_kv, parse_scalar};

pub const DEFAULT_WIDTH: u32 = 512;
pub const DEFAULT_HEIGHT: u32 = 512;

pub struct RenderArgs {
    pub input: PathBuf,
    pub out: PathBuf,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub time: f64,
    pub frames: Option<u32>,
    pub spices: Option<PathBuf>,
    pub remix: Remix,
}

pub struct RenderOutput {
    pub kind: &'static str,
    pub width: u32,
    pub height: u32,
    pub png_bytes: Vec<u8>,
    pub backend: String,
    pub extra: Value,
}

/// Render `<input>` to PNG bytes and write atomically to `args.out`.
pub fn execute_render(args: &RenderArgs) -> Result<(Value, Vec<u8>), String> {
    if !args.input.exists() {
        return Err(format!("Input path does not exist: {}", args.input.display()));
    }
    if let Some(w) = args.width {
        if w == 0 || w > 8192 {
            return Err(format!("--width must be between 1 and 8192, got {w}."));
        }
    }
    if let Some(h) = args.height {
        if h == 0 || h > 8192 {
            return Err(format!("--height must be between 1 and 8192, got {h}."));
        }
    }
    if !args.time.is_finite() || args.time < 0.0 {
        return Err(format!("--time must be a finite non-negative number, got {}.", args.time));
    }

    let ext = args
        .input
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase);

    let output = if args.input.is_file()
        && matches!(ext.as_deref(), Some("png" | "jpg" | "jpeg"))
    {
        render_brushwork_image(args)?
    } else if args.input.is_file() && ext.as_deref() == Some("pc") {
        render_paperclip_file(args)?
    } else if is_look_only_path(&args.input) {
        render_look_folder(args)?
    } else {
        let packed = load_or_compile_bundle(
            &args.input,
            vec![Platform::Web],
            args.spices.as_deref(),
            &args.remix,
        )?;
        render_packed_bundle(&packed, args)?
    };

    write_atomic(&args.out, &output.png_bytes)
        .map_err(|e| format!("failed to write {}: {e}", args.out.display()))?;

    let summary = json!({
        "ok": true,
        "input": args.input.display().to_string(),
        "out": args.out.display().to_string(),
        "kind": output.kind,
        "width": output.width,
        "height": output.height,
        "time": args.time,
        "bytes": output.png_bytes.len(),
        "backend": output.backend,
        "details": output.extra,
    });
    Ok((summary, output.png_bytes))
}

fn is_look_only_path(path: &Path) -> bool {
    if path.is_file() {
        return path.file_name() == Some(OsStr::new("look.json"));
    }
    if path.is_dir() {
        return path.join("look.json").is_file()
            && !path.join(SKIN_FILE).is_file()
            && !path.join("module.json").is_file();
    }
    false
}

/// Open a headless wgpu device, falling back to software/fallback adapter when hardware is absent.
fn open_headless_gpu() -> Result<dotwork_headless_render::Gpu, String> {
    match dotwork_headless_render::Gpu::headless() {
        Ok(gpu) => Ok(gpu),
        Err(primary_err) => {
            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                ..Default::default()
            });
            let adapter = dotwork_headless_render::request_adapter(&instance, None)
                .or_else(|_| dotwork_headless_render::request_fallback_adapter(&instance, None))
                .map_err(|_| format!("headless GPU unavailable ({primary_err})"))?;
            dotwork_headless_render::Gpu::open(&adapter).map_err(|e| format!("GPU open failed: {e}"))
        }
    }
}

/// Render a compiled `PackedBundle` (single- or multi-pass WGSL) offscreen via headless `wgpu`.
fn render_packed_bundle(packed: &PackedBundle, args: &RenderArgs) -> Result<RenderOutput, String> {
    let width = args.width.unwrap_or(DEFAULT_WIDTH);
    let height = args.height.unwrap_or(DEFAULT_HEIGHT);

    let published = published_bundle(packed).map_err(|e| format!("publish bundle failed: {e}"))?;
    let doc = RenderDocument::from_schema(&published.bundle.document)
        .map_err(|e| format!("invalid render document: {}", e.message))?;
    let modules = ModuleSet::from_bundle(&published.bundle)
        .map_err(|e| format!("invalid module set: {}", e.message))?;

    let mut runtime = LiveRuntime::new();
    let target_scene = args
        .remix
        .scene
        .as_deref()
        .or(packed.bundle.config.scene.as_deref())
        .or_else(|| doc.scenes.first().map(|s| s.id.as_str()));
    if let Some(scene_id) = target_scene {
        let cut = SceneTransitionRequest {
            mode: "cut".to_string(),
            ..Default::default()
        };
        let _ = runtime.go_to_scene(&doc, &modules, scene_id, &cut, &FrameClock::default());
    }

    let clock = FrameClock::running(args.time);
    let surface = Surface {
        width: f64::from(width),
        height: f64::from(height),
        backing_scale: 1.0,
        mm_per_px: Some(dotwork_runtime::eval::DEFAULT_MM_PER_PX),
    };
    let plan = runtime.evaluate(&doc, &modules, &clock, &surface);

    let gpu = open_headless_gpu()?;
    let t0 = Instant::now();

    // Decode any bundled image/mask slot assets once onto the GPU.
    let mut slot_textures: BTreeMap<String, wgpu::Texture> = BTreeMap::new();
    if let Some(ref slot_map) = published.bundle.slot_assets {
        for (slot_id, asset_key) in slot_map {
            if let Some(asset) = published.bundle.assets.get(asset_key) {
                if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(&asset.data_base64)
                {
                    if let Ok(img) = image::load_from_memory(&raw) {
                        let rgba = img.to_rgba8();
                        let (aw, ah) = rgba.dimensions();
                        let tex = upload_rgba_texture(
                            &gpu.device,
                            &gpu.queue,
                            &format!("slot_{slot_id}"),
                            aw,
                            ah,
                            rgba.as_raw(),
                        );
                        slot_textures.insert(slot_id.clone(), tex);
                    }
                }
            }
        }
    }

    let fallback_tex = upload_rgba_texture(
        &gpu.device,
        &gpu.queue,
        "fallback_1x1",
        1,
        1,
        &[0, 0, 0, 255],
    );
    let fallback_view = fallback_tex.create_view(&Default::default());
    let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("dotwork_linear_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });

    // Edge lookup: (to_node, to_input) -> from_node
    let mut edge_sources: BTreeMap<(String, String), String> = BTreeMap::new();
    for edge in &published.bundle.document.edges {
        edge_sources.insert(
            (edge.to.node.clone(), edge.to.port.clone()),
            edge.from.node.clone(),
        );
    }

    // Determine how many frames to step (feedback passes warm up cleanly).
    let has_feedback = published.bundle.shaders.values().any(|s| {
        s.unknown
            .get("binding_map")
            .and_then(Value::as_array)
            .is_some_and(|arr| {
                arr.iter()
                    .any(|b| b.get("role").and_then(Value::as_str) == Some("feedback"))
            })
    });
    let steps = args.frames.unwrap_or(if has_feedback { 4 } else { 1 }).max(1);

    let mut pass_outputs: BTreeMap<String, wgpu::Texture> = BTreeMap::new();
    let mut prev_outputs: BTreeMap<String, wgpu::Texture> = BTreeMap::new();
    let mut final_node_id: Option<String> = None;

    for step in 0..steps {
        let step_time = if steps > 1 {
            args.time + (step as f64) * dotwork_runtime::eval::WARMUP_DT
        } else {
            args.time
        };
        let step_clock = FrameClock::running(step_time);
        let step_plan = runtime.evaluate(&doc, &modules, &step_clock, &surface);

        for node in &published.bundle.document.nodes {
            let shader = published.bundle.shaders.get(&node.module).ok_or_else(|| {
                format!(
                    "Node \"{}\" references module \"{}\" which has no compiled shader.",
                    node.id, node.module
                )
            })?;
            let wgsl_src = shader.targets.wgsl.as_deref().ok_or_else(|| {
                format!(
                    "Compiled shader for module \"{}\" has no WGSL target (compile with --targets web).",
                    node.module
                )
            })?;

            let evaluated = step_plan.pass(&node.id).or_else(|| plan.pass(&node.id));
            let packed_floats: Vec<f32> = evaluated
                .map(|p| p.packed.floats.clone())
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| vec![0.0; 4]);
            let params_bytes: Vec<u8> = packed_floats
                .iter()
                .flat_map(|f| f.to_le_bytes())
                .collect();

            let frame_record = FrameRecord {
                resolution: [width as f32, height as f32],
                backing_scale: 1.0,
                mm_per_px: dotwork_runtime::eval::DEFAULT_MM_PER_PX as f32,
                ambient_secs: step_time as f32,
                cue_secs: step_time as f32,
                transition_secs: 0.0,
                calm: 0.0,
                aspect: width as f32 / height.max(1) as f32,
                y_sign: -1.0,
                frame_index: step,
            };
            let frame_bytes = frame_record.to_bytes();

            let frame_len = match FrameRecord::emitted_bytes(shader) {
                Ok(Some(n)) if n <= frame_bytes.len() => n,
                _ => frame_bytes.len(),
            };

            let frame_buf = create_uniform_buffer(&gpu.device, "frame_uniforms", &frame_bytes[..frame_len]);
            let params_buf = create_uniform_buffer(&gpu.device, "params_uniforms", &params_bytes);

            let shader_module = gpu
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(&node.module),
                    source: wgpu::ShaderSource::Wgsl(wgsl_src.into()),
                });

            let target_tex = create_render_texture(&gpu.device, &node.id, width, height);
            let target_view = target_tex.create_view(&Default::default());

            // Build explicit bind group layout from shader's binding_map (or default frame+params).
            let bindings = parse_shader_bindings(shader);
            let mut bgl_entries: Vec<wgpu::BindGroupLayoutEntry> = Vec::new();
            let mut tex_views: Vec<(u32, wgpu::TextureView)> = Vec::new();

            for b in &bindings {
                if !b.declared {
                    continue;
                }
                match b.resource.as_str() {
                    "frame_uniforms" | "params" => {
                        bgl_entries.push(wgpu::BindGroupLayoutEntry {
                            binding: b.binding,
                            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        });
                    }
                    "texture" => {
                        bgl_entries.push(wgpu::BindGroupLayoutEntry {
                            binding: b.binding,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        });
                        let view = if b.role.as_deref() == Some("feedback") {
                            prev_outputs
                                .get(&node.id)
                                .map(|t| t.create_view(&Default::default()))
                        } else if let Some(ref input_name) = b.input {
                            edge_sources
                                .get(&(node.id.clone(), input_name.clone()))
                                .and_then(|src_node| pass_outputs.get(src_node))
                                .or_else(|| slot_textures.get(input_name))
                                .map(|t| t.create_view(&Default::default()))
                        } else {
                            None
                        };
                        if let Some(v) = view {
                            tex_views.push((b.binding, v));
                        }
                    }
                    "sampler" => {
                        bgl_entries.push(wgpu::BindGroupLayoutEntry {
                            binding: b.binding,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            count: None,
                        });
                    }
                    _ => {}
                }
            }

            let bgl = gpu
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("dotwork_pass_bgl"),
                    entries: &bgl_entries,
                });

            let mut bg_entries: Vec<wgpu::BindGroupEntry<'_>> = Vec::new();
            for b in &bindings {
                if !b.declared {
                    continue;
                }
                match b.resource.as_str() {
                    "frame_uniforms" => {
                        bg_entries.push(wgpu::BindGroupEntry {
                            binding: b.binding,
                            resource: frame_buf.as_entire_binding(),
                        });
                    }
                    "params" => {
                        bg_entries.push(wgpu::BindGroupEntry {
                            binding: b.binding,
                            resource: params_buf.as_entire_binding(),
                        });
                    }
                    "texture" => {
                        let view_ref = tex_views
                            .iter()
                            .find(|(idx, _)| *idx == b.binding)
                            .map(|(_, v)| v)
                            .unwrap_or(&fallback_view);
                        bg_entries.push(wgpu::BindGroupEntry {
                            binding: b.binding,
                            resource: wgpu::BindingResource::TextureView(view_ref),
                        });
                    }
                    "sampler" => {
                        bg_entries.push(wgpu::BindGroupEntry {
                            binding: b.binding,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        });
                    }
                    _ => {}
                }
            }

            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("dotwork_pass_bg"),
                layout: &bgl,
                entries: &bg_entries,
            });

            let pipeline_layout =
                gpu.device
                    .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                        label: Some("dotwork_pass_layout"),
                        bind_group_layouts: &[&bgl],
                        push_constant_ranges: &[],
                    });

            let pipeline = gpu
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("dotwork_pass_pipeline"),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader_module,
                        entry_point: Some("vs_main"),
                        buffers: &[],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader_module,
                        entry_point: Some("fs_main"),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    multiview: None,
                    cache: None,
                });

            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("dotwork_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rpass.set_pipeline(&pipeline);
                rpass.set_bind_group(0, &bind_group, &[]);
                rpass.draw(0..3, 0..1);
            }
            gpu.queue.submit(Some(encoder.finish()));

            pass_outputs.insert(node.id.clone(), target_tex);
            final_node_id = Some(node.id.clone());
        }

        if step + 1 < steps {
            prev_outputs.clear();
            for (k, v) in std::mem::take(&mut pass_outputs) {
                prev_outputs.insert(k, v);
            }
        }
    }

    let output_node = if !published.bundle.document.output.node.is_empty() {
        published.bundle.document.output.node.clone()
    } else {
        final_node_id.ok_or_else(|| "Bundle has no render passes to draw.".to_string())?
    };
    let final_tex = pass_outputs
        .get(&output_node)
        .ok_or_else(|| format!("Output pass \"{output_node}\" did not produce a texture."))?;

    let rgba = readback_rgba(&gpu.device, &gpu.queue, final_tex, width, height)?;
    let gpu_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let png_bytes = encode_png(&RenderedFrame {
        width,
        height,
        rgba,
        gpu_ms: Some(gpu_ms),
    })?;

    Ok(RenderOutput {
        kind: "skin-wgsl",
        width,
        height,
        png_bytes,
        backend: format!("{:?} ({})", gpu.adapter.backend, gpu.adapter.name),
        extra: json!({
            "skinHash": packed.bundle.skin_hash,
            "passes": published.bundle.document.nodes.len(),
            "steps": steps,
            "gpuMs": (gpu_ms * 100.0).round() / 100.0,
        }),
    })
}

struct ParsedBinding {
    binding: u32,
    resource: String,
    input: Option<String>,
    role: Option<String>,
    declared: bool,
}

fn parse_shader_bindings(shader: &dotwork_runtime::schema::CompiledShaderBundle) -> Vec<ParsedBinding> {
    if let Some(arr) = shader.unknown.get("binding_map").and_then(Value::as_array) {
        let mut list = Vec::with_capacity(arr.len());
        for item in arr {
            let Some(binding) = item.get("binding").and_then(Value::as_u64).map(|n| n as u32)
            else {
                continue;
            };
            let resource = item
                .get("resource")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let input = item
                .get("input")
                .and_then(Value::as_str)
                .map(str::to_string);
            let role = item.get("role").and_then(Value::as_str).map(str::to_string);
            let declared = item
                .get("declared")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            list.push(ParsedBinding {
                binding,
                resource,
                input,
                role,
                declared,
            });
        }
        if !list.is_empty() {
            return list;
        }
    }
    vec![
        ParsedBinding {
            binding: 0,
            resource: "frame_uniforms".to_string(),
            input: None,
            role: None,
            declared: true,
        },
        ParsedBinding {
            binding: 1,
            resource: "params".to_string(),
            input: None,
            role: None,
            declared: true,
        },
    ]
}

fn create_uniform_buffer(device: &wgpu::Device, label: &str, bytes: &[u8]) -> wgpu::Buffer {
    let min_len = bytes.len().max(16);
    let aligned_len = min_len.div_ceil(16) * 16;
    let mut padded = vec![0u8; aligned_len];
    padded[..bytes.len()].copy_from_slice(bytes);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: padded.len() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: true,
    });
    buf.slice(..).get_mapped_range_mut().copy_from_slice(&padded);
    buf.unmap();
    buf
}

fn create_render_texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn upload_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> wgpu::Texture {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        size,
    );
    tex
}

fn readback_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let unpadded_bpr = width * 4;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("dotwork_render_readback"),
        size: u64::from(padded_bpr) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::Maintain::Wait);
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(format!("GPU readback map failed: {e}")),
        Err(_) => return Err("GPU readback channel closed unexpectedly.".to_string()),
    }
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity(unpadded_bpr as usize * height as usize);
    for row in 0..height as usize {
        let start = row * padded_bpr as usize;
        pixels.extend_from_slice(&mapped[start..start + unpadded_bpr as usize]);
    }
    drop(mapped);
    readback.unmap();
    Ok(pixels)
}

/// Paint a raster image through `dotwork-brushwork` on headless GPU.
fn render_brushwork_image(args: &RenderArgs) -> Result<RenderOutput, String> {
    let mut img = image::open(&args.input)
        .map_err(|e| format!("failed to decode {}: {e}", args.input.display()))?;
    if let (Some(w), Some(h)) = (args.width, args.height) {
        img = img.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    } else if let Some(w) = args.width {
        let h = ((img.height() as f64 / img.width().max(1) as f64) * w as f64)
            .round()
            .max(1.0) as u32;
        img = img.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    } else if let Some(h) = args.height {
        let w = ((img.width() as f64 / img.height().max(1) as f64) * h as f64)
            .round()
            .max(1.0) as u32;
        img = img.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    }
    let rgba_src = img.to_rgba8();
    let (width, height) = rgba_src.dimensions();
    let source = dotwork_headless_render::Source::from_rgba(rgba_src.into_raw(), width, height)
        .map_err(|e| e.to_string())?;

    let mut style = dotwork_headless_render::Style::default();
    apply_brushwork_style_params(&mut style, &args.remix.params);
    style.check().map_err(|e| e.to_string())?;

    let gpu = open_headless_gpu()?;
    let t0 = Instant::now();
    let canvas = dotwork_headless_render::Canvas::new(&gpu.device, width, height);
    let mut painter = dotwork_headless_render::Painter::new(
        &gpu.device,
        &gpu.queue,
        dotwork_headless_render::Canvas::FORMAT,
        &source,
        &style,
    )
    .map_err(|e| e.to_string())?;
    let target_frames = args.frames.unwrap_or(dotwork_headless_render::DEFAULT_TARGET_FRAMES).max(1);
    painter.set_target_frames(target_frames);
    painter.paint(&gpu.device, &gpu.queue, canvas.view());
    let rgba = canvas
        .read_rgba(&gpu.device, &gpu.queue)
        .map_err(|e| e.to_string())?;
    let gpu_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let png_bytes = encode_png(&RenderedFrame {
        width,
        height,
        rgba,
        gpu_ms: Some(gpu_ms),
    })?;

    Ok(RenderOutput {
        kind: "brushwork-image",
        width,
        height,
        png_bytes,
        backend: format!("{:?} ({})", gpu.adapter.backend, gpu.adapter.name),
        extra: json!({
            "frames": target_frames,
            "gridSize": style.grid_size,
            "relief": style.relief,
            "gpuMs": (gpu_ms * 100.0).round() / 100.0,
        }),
    })
}

fn apply_brushwork_style_params(
    style: &mut dotwork_headless_render::Style,
    params: &BTreeMap<String, Value>,
) {
    let f = |k: &str| params.get(k).and_then(Value::as_f64).map(|v| v as f32);
    if let Some(v) = f("grid_size").or_else(|| f("gridSize")) {
        style.grid_size = v;
    }
    if let Some(v) = f("brush_size").or_else(|| f("brushSize")) {
        style.brush_size = v;
    }
    if let Some(v) = f("brush_length").or_else(|| f("brushLength")) {
        style.brush_length = v;
    }
    if let Some(v) = f("paint_opacity").or_else(|| f("paintOpacity")) {
        style.paint_opacity = v;
    }
    if let Some(v) = f("relief") {
        style.relief = v;
    }
    if let Some(v) = f("paper_texture").or_else(|| f("paperTexture")) {
        style.paper_texture = v;
    }
    if let Some(v) = params.get("framed").and_then(Value::as_bool) {
        style.framed = v;
    }
}

/// Render a Paperclip `.pc` file (`dotwork/skin`, `dotwork/brushwork`, or `html`).
fn render_paperclip_file(args: &RenderArgs) -> Result<RenderOutput, String> {
    let graph = paperclip::PcGraph::load_fs(&args.input)
        .map_err(|e| format!("failed to parse {}: {e}", args.input.display()))?;
    let entry_doc = graph.entry_doc()?;
    let target = entry_doc.target.as_deref().unwrap_or("html");

    match target {
        "dotwork/skin" => {
            if let Ok(packed) = load_or_compile_bundle(
                &args.input,
                vec![Platform::Web],
                args.spices.as_deref(),
                &args.remix,
            ) {
                if !packed.bundle.baked.shaders.is_empty() {
                    return render_packed_bundle(&packed, args);
                }
            }
            let skin = dotwork_paperclip::lower_skin(&graph, None)
                .map_err(|e| format!("failed to lower dotwork/skin: {e}"))?;
            let mut palette = Vec::new();
            for p in &skin.params {
                if let Some(hex) = p.default.as_str().and_then(HexColor::parse) {
                    palette.push((p.id.clone(), [
                        (hex.r * 255.0).round() as u8,
                        (hex.g * 255.0).round() as u8,
                        (hex.b * 255.0).round() as u8,
                        (hex.a * 255.0).round() as u8,
                    ]));
                }
            }
            let width = args.width.unwrap_or(DEFAULT_WIDTH);
            let height = args.height.unwrap_or(DEFAULT_HEIGHT);
            let rgba = render_palette_preview(width, height, &palette);
            let png_bytes = encode_png(&RenderedFrame {
                width,
                height,
                rgba,
                gpu_ms: None,
            })?;
            Ok(RenderOutput {
                kind: "paperclip-skin",
                width,
                height,
                png_bytes,
                backend: "software".to_string(),
                extra: json!({
                    "skinId": skin.id,
                    "skinName": skin.name,
                    "params": skin.params.len(),
                }),
            })
        }
        "dotwork/brushwork" => {
            let book = dotwork_paperclip::lower_book(&graph, None)
                .map_err(|e| format!("failed to lower dotwork/brushwork: {e}"))?;
            let width = args.width.unwrap_or(DEFAULT_WIDTH);
            let height = args.height.unwrap_or(DEFAULT_HEIGHT);
            let mut palette = Vec::new();
            if let Some(ref pal) = book.palette {
                for (name, val) in pal {
                    if let Some(c) = val.as_str().and_then(HexColor::parse) {
                        palette.push((
                            name.clone(),
                            [
                                (c.r * 255.0).round() as u8,
                                (c.g * 255.0).round() as u8,
                                (c.b * 255.0).round() as u8,
                                255,
                            ],
                        ));
                    }
                }
            }
            let base_rgba = render_palette_preview(width, height, &palette);
            // Paint through Brushwork GPU if available, else emit software canvas cleanly.
            let (rgba, backend) = match open_headless_gpu() {
                Ok(gpu) => {
                    let source =
                        dotwork_headless_render::Source::from_rgba(base_rgba.clone(), width, height)
                            .map_err(|e| e.to_string())?;
                    let mut style = dotwork_headless_render::Style::default();
                    apply_brushwork_style_params(&mut style, &args.remix.params);
                    let canvas = dotwork_headless_render::Canvas::new(&gpu.device, width, height);
                    if let Ok(mut painter) = dotwork_headless_render::Painter::new(
                        &gpu.device,
                        &gpu.queue,
                        dotwork_headless_render::Canvas::FORMAT,
                        &source,
                        &style,
                    ) {
                        painter.set_target_frames(args.frames.unwrap_or(16).max(1));
                        painter.paint(&gpu.device, &gpu.queue, canvas.view());
                        match canvas.read_rgba(&gpu.device, &gpu.queue) {
                            Ok(painted) => (
                                painted,
                                format!("{:?} ({})", gpu.adapter.backend, gpu.adapter.name),
                            ),
                            Err(_) => (base_rgba, "software".to_string()),
                        }
                    } else {
                        (base_rgba, "software".to_string())
                    }
                }
                Err(_) => (base_rgba, "software".to_string()),
            };
            let png_bytes = encode_png(&RenderedFrame {
                width,
                height,
                rgba,
                gpu_ms: None,
            })?;
            Ok(RenderOutput {
                kind: "paperclip-brushwork",
                width,
                height,
                png_bytes,
                backend,
                extra: json!({
                    "name": book.name,
                    "scenes": book.scenes.len(),
                    "entities": book.entities.len(),
                }),
            })
        }
        _ => {
            let lowered = paperclip_html::lower_html_css(&graph)
                .map_err(|e| format!("failed to lower Paperclip HTML/CSS: {e}"))?;
            let width = args.width.unwrap_or(DEFAULT_WIDTH);
            let height = args.height.unwrap_or(DEFAULT_HEIGHT);
            let palette = extract_css_colors(&lowered.css);
            let rgba = render_html_preview(width, height, &lowered, &palette);
            let png_bytes = encode_png(&RenderedFrame {
                width,
                height,
                rgba,
                gpu_ms: None,
            })?;
            Ok(RenderOutput {
                kind: "paperclip-html",
                width,
                height,
                png_bytes,
                backend: "software".to_string(),
                extra: json!({
                    "target": target,
                    "components": lowered.components.iter().map(|c| &c.name).collect::<Vec<_>>(),
                    "cssBytes": lowered.css.len(),
                }),
            })
        }
    }
}

/// Render a legacy `look.json` folder by extracting its color dials into a deterministic preview PNG.
fn render_look_folder(args: &RenderArgs) -> Result<RenderOutput, String> {
    let check = dotwork_compiler::service::look_check(&args.input);
    if check["ok"] != Value::Bool(true) {
        return Err(format!("look.json check failed: {check}"));
    }
    let look_file = if args.input.is_file() {
        args.input.clone()
    } else {
        args.input.join("look.json")
    };
    let raw = std::fs::read_to_string(&look_file)
        .map_err(|e| format!("read {}: {e}", look_file.display()))?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", look_file.display()))?;
    let mut palette = Vec::new();
    if let Some(dials) = val.get("dials").and_then(Value::as_array) {
        for dial in dials {
            let id = dial
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("color")
                .to_string();
            if let Some(hex) = dial
                .get("default")
                .and_then(Value::as_str)
                .and_then(HexColor::parse)
            {
                palette.push((
                    id,
                    [
                        (hex.r * 255.0).round() as u8,
                        (hex.g * 255.0).round() as u8,
                        (hex.b * 255.0).round() as u8,
                        (hex.a * 255.0).round() as u8,
                    ],
                ));
            }
        }
    }
    let width = args.width.unwrap_or(DEFAULT_WIDTH);
    let height = args.height.unwrap_or(DEFAULT_HEIGHT);
    let rgba = render_palette_preview(width, height, &palette);
    let png_bytes = encode_png(&RenderedFrame {
        width,
        height,
        rgba,
        gpu_ms: None,
    })?;
    Ok(RenderOutput {
        kind: "look",
        width,
        height,
        png_bytes,
        backend: "software".to_string(),
        extra: json!({
            "name": val.get("name").cloned().unwrap_or(Value::Null),
            "colors": palette.len(),
        }),
    })
}

fn extract_css_colors(css: &str) -> Vec<(String, [u8; 4])> {
    let mut out = Vec::new();
    let bytes = css.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            let token = &css[start..i];
            if matches!(token.len(), 4 | 7 | 9) {
                if let Some(c) = HexColor::parse(token) {
                    let rgba = [
                        (c.r * 255.0).round() as u8,
                        (c.g * 255.0).round() as u8,
                        (c.b * 255.0).round() as u8,
                        (c.a * 255.0).round() as u8,
                    ];
                    if !out.iter().any(|(_, existing)| existing == &rgba) {
                        out.push((token.to_string(), rgba));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn render_palette_preview(width: u32, height: u32, palette: &[(String, [u8; 4])]) -> Vec<u8> {
    let fallback = [
        ("bg".to_string(), [16, 18, 28, 255]),
        ("accent".to_string(), [99, 102, 241, 255]),
        ("highlight".to_string(), [244, 114, 182, 255]),
    ];
    let colors: &[(String, [u8; 4])] = if palette.is_empty() { &fallback } else { palette };
    let bg = colors[0].1;
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        let fy = y as f32 / height.max(1) as f32;
        for x in 0..width {
            let fx = x as f32 / width.max(1) as f32;
            let idx = ((y * width + x) * 4) as usize;
            let c = if colors.len() == 1 {
                bg
            } else {
                let t = (fx * 0.65 + fy * 0.35).clamp(0.0, 1.0);
                let scaled = t * (colors.len() - 1) as f32;
                let lo = (scaled.floor() as usize).min(colors.len() - 1);
                let hi = (lo + 1).min(colors.len() - 1);
                let frac = scaled - lo as f32;
                let a = colors[lo].1;
                let b = colors[hi].1;
                [
                    (a[0] as f32 * (1.0 - frac) + b[0] as f32 * frac).round() as u8,
                    (a[1] as f32 * (1.0 - frac) + b[1] as f32 * frac).round() as u8,
                    (a[2] as f32 * (1.0 - frac) + b[2] as f32 * frac).round() as u8,
                    255,
                ]
            };
            rgba[idx..idx + 4].copy_from_slice(&c);
        }
    }
    rgba
}

fn render_html_preview(
    width: u32,
    height: u32,
    lowered: &paperclip_html::HtmlCssOutput,
    palette: &[(String, [u8; 4])],
) -> Vec<u8> {
    let bg = palette
        .first()
        .map(|(_, c)| *c)
        .unwrap_or([18, 20, 26, 255]);
    let surface = palette
        .get(1)
        .map(|(_, c)| *c)
        .unwrap_or([30, 34, 46, 255]);
    let accent = palette
        .get(2)
        .map(|(_, c)| *c)
        .unwrap_or([99, 102, 241, 255]);

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for px in rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&bg);
    }

    let count = lowered.components.len().max(1) as u32;
    let pad = (width.min(height) / 16).max(8);
    let card_h = ((height.saturating_sub(pad * (count + 1))) / count).max(16);
    let card_w = width.saturating_sub(pad * 2).max(16);

    for i in 0..count {
        let x0 = pad;
        let y0 = pad + i * (card_h + pad);
        let fill = if i % 2 == 0 { surface } else { accent };
        fill_rect(&mut rgba, width, height, x0, y0, card_w, card_h, fill);
        // Subtle top border stripe in accent color.
        fill_rect(&mut rgba, width, height, x0, y0, card_w, 3.min(card_h), accent);
    }
    rgba
}

fn fill_rect(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    color: [u8; 4],
) {
    let x1 = (x0 + w).min(canvas_w);
    let y1 = (y0 + h).min(canvas_h);
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = ((y * canvas_w + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&color);
        }
    }
}

pub fn run_render_cli(arguments: &[String]) -> u8 {
    let mut input: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut time: f64 = 0.0;
    let mut frames: Option<u32> = None;
    let mut spices: Option<PathBuf> = None;
    let mut remix = Remix::default();

    let mut i = 0;
    while i < arguments.len() {
        let arg = arguments[i].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<&str, u8> {
            *idx += 1;
            arguments.get(*idx).map(String::as_str).ok_or_else(|| {
                eprintln!("{flag} requires a value.");
                2
            })
        };
        match arg {
            "--out" | "-o" => match next(&mut i, arg) {
                Ok(v) => out = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--width" | "-w" => match next(&mut i, arg) {
                Ok(v) => match v.parse::<u32>() {
                    Ok(n) => width = Some(n),
                    Err(_) => {
                        eprintln!("--width expects a positive integer, got \"{v}\".");
                        return 2;
                    }
                },
                Err(c) => return c,
            },
            "--height" | "-H" => match next(&mut i, arg) {
                Ok(v) => match v.parse::<u32>() {
                    Ok(n) => height = Some(n),
                    Err(_) => {
                        eprintln!("--height expects a positive integer, got \"{v}\".");
                        return 2;
                    }
                },
                Err(c) => return c,
            },
            "--time" | "-t" => match next(&mut i, arg) {
                Ok(v) => match v.parse::<f64>() {
                    Ok(n) => time = n,
                    Err(_) => {
                        eprintln!("--time expects seconds as a number, got \"{v}\".");
                        return 2;
                    }
                },
                Err(c) => return c,
            },
            "--frames" => match next(&mut i, arg) {
                Ok(v) => match v.parse::<u32>() {
                    Ok(n) => frames = Some(n),
                    Err(_) => {
                        eprintln!("--frames expects a positive integer, got \"{v}\".");
                        return 2;
                    }
                },
                Err(c) => return c,
            },
            "--seed" => match next(&mut i, arg) {
                Ok(v) => remix.seed = Some(v.to_string()),
                Err(c) => return c,
            },
            "--scene" => match next(&mut i, arg) {
                Ok(v) => remix.scene = Some(v.to_string()),
                Err(c) => return c,
            },
            "--spices" => match next(&mut i, arg) {
                Ok(v) => spices = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--set" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.params.insert(k.to_string(), parse_scalar(v));
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "--role" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.roles.insert(k.to_string(), v.to_string());
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "--slot" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        let p = Path::new(v);
                        let fill = if p.is_file() {
                            match std::fs::read(p) {
                                Ok(bytes) => SlotFill::Asset {
                                    mime_type: infer_mime(p).to_string(),
                                    bytes,
                                },
                                Err(e) => {
                                    eprintln!("read {}: {e}", p.display());
                                    return 1;
                                }
                            }
                        } else {
                            SlotFill::Text(v.to_string())
                        };
                        remix.slots.insert(k.to_string(), fill);
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork render <in> --out <file.png> \
                     [--width <px>] [--height <px>] [--time <secs>] [--seed <seed>] \
                     [--scene <id>] [--frames <n>] [--spices <dir>] \
                     [--set k=v] [--role r=#hex] [--slot k=v]"
                );
                return 0;
            }
            flag if flag.starts_with('-') => {
                eprintln!("Unknown flag \"{flag}\".");
                return 2;
            }
            positional => {
                if input.is_some() {
                    eprintln!("Unexpected extra argument \"{positional}\".");
                    return 2;
                }
                input = Some(PathBuf::from(positional));
            }
        }
        i += 1;
    }

    let Some(input) = input else {
        eprintln!("Usage: dotwork render <in> --out <file.png> [options]");
        return 2;
    };
    let Some(out) = out else {
        eprintln!("Missing required --out <file.png>.");
        return 2;
    };

    let render_args = RenderArgs {
        input,
        out,
        width,
        height,
        time,
        frames,
        spices,
        remix,
    };

    match execute_render(&render_args) {
        Ok((summary, _)) => {
            println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
            0
        }
        Err(err) => {
            eprintln!("Render failed: {err}");
            1
        }
    }
}
