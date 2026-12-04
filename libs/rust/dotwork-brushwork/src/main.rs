use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    width: u32,
    height: u32,
    stroke_columns: u32,
    stroke_rows: u32,
    stroke_padding: i32,
    frame: u32,
    has_history: u32,
    frame_enabled: u32,

    grid_size: f32,
    brush_size: f32,
    brush_length: f32,
    brush_thinness: f32,
    brush_roundness: f32,
    brush_variation: f32,
    brush_bend: f32,
    paint_opacity: f32,

    hue_variation: f32,
    grain_strength: f32,
    grain_softness: f32,
    streak_length: f32,
    dry_edge: f32,
    bristle_density: f32,
    flow_scale: f32,
    flow_strength: f32,

    relief: f32,
    paper_texture: f32,
    frame_half_x: f32,
    frame_half_y: f32,

    ground_r: f32,
    ground_g: f32,
    ground_b: f32,
    light_z: f32,
}

struct BrushworkEngine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    params: Params,
    params_buf: wgpu::Buffer,
    tensor_pipe: wgpu::ComputePipeline,
    strokes_pipe: wgpu::ComputePipeline,
    painting_pipe: wgpu::ComputePipeline,
    present_pipe: wgpu::RenderPipeline,
    bg0: wgpu::BindGroup,
    bg_tensor_write: wgpu::BindGroup,
    bg1: wgpu::BindGroup,
    bg2_a_to_b: wgpu::BindGroup,
    bg2_b_to_a: wgpu::BindGroup,
    bg3_a: wgpu::BindGroup,
    bg3_b: wgpu::BindGroup,
    read_a: bool,
    tensor_ready: bool,
    target_frames: u32,
}

impl BrushworkEngine {
    fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        surface_format: wgpu::TextureFormat,
        src_rgba: &[u8],
        width: u32,
        height: u32,
        framed: bool,
    ) -> Self {
        let grid_size = 24.0_f32;
        let aspect = width as f32 / height.max(1) as f32;
        let stroke_padding = 3_i32;
        let stroke_columns = (grid_size * aspect).ceil() as u32 + (stroke_padding * 2) as u32;
        let stroke_rows = grid_size.ceil() as u32 + (stroke_padding * 2) as u32;
        let stroke_count = (stroke_columns * stroke_rows) as u64;

        let params = Params {
            width,
            height,
            stroke_columns,
            stroke_rows,
            stroke_padding,
            frame: 0,
            has_history: 0,
            frame_enabled: if framed { 1 } else { 0 },

            grid_size,
            brush_size: 1.15,
            brush_length: 1.45,
            brush_thinness: 1.25,
            brush_roundness: 0.65,
            brush_variation: 0.60,
            brush_bend: 0.24,
            paint_opacity: 0.84,

            hue_variation: 0.65,
            grain_strength: 0.64,
            grain_softness: 0.12,
            streak_length: 1.5,
            dry_edge: 0.30,
            bristle_density: 26.0,
            flow_scale: 3.0,
            flow_strength: 0.9,

            relief: 0.22,
            paper_texture: 0.14,
            frame_half_x: 0.44,
            frame_half_y: 0.43,

            ground_r: 0.05,
            ground_g: 0.07,
            ground_b: 0.12,
            light_z: 0.55,
        };

        let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&params_buf, 0, bytemuck::bytes_of(&params));

        let tex_size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let source_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("source"),
            size: tex_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &source_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            src_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            tex_size,
        );

        let make_storage_tex = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: tex_size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
        };

        let tensor_tex = make_storage_tex("tensor");
        let hist_a = make_storage_tex("history_a");
        let hist_b = make_storage_tex("history_b");

        let strokes_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("strokes"),
            size: stroke_count * 5 * 16,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("brushwork_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });

        let bgl0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl0"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let bgl_tensor_write = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl_tensor_write"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba16Float,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
                count: None,
            }],
        });

        let bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl1"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let bgl2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl2"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let bgl3 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl3"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });

        let tensor_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tensor_layout"),
            bind_group_layouts: &[&bgl0, &bgl_tensor_write],
            push_constant_ranges: &[],
        });
        let strokes_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("strokes_layout"),
            bind_group_layouts: &[&bgl0, &bgl1],
            push_constant_ranges: &[],
        });
        let painting_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("painting_layout"),
            bind_group_layouts: &[&bgl0, &bgl2],
            push_constant_ranges: &[],
        });
        let present_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("present_layout"),
            bind_group_layouts: &[&bgl0, &bgl3],
            push_constant_ranges: &[],
        });

        let tensor_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("compute_tensor"),
            layout: Some(&tensor_layout),
            module: &shader,
            entry_point: Some("compute_tensor"),
            compilation_options: Default::default(),
            cache: None,
        });
        let strokes_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("compute_strokes"),
            layout: Some(&strokes_layout),
            module: &shader,
            entry_point: Some("compute_strokes"),
            compilation_options: Default::default(),
            cache: None,
        });
        let painting_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("compute_painting"),
            layout: Some(&painting_layout),
            module: &shader,
            entry_point: Some("compute_painting"),
            compilation_options: Default::default(),
            cache: None,
        });
        let present_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("present"),
            layout: Some(&present_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_present"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_present"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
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

        let src_view = source_tex.create_view(&Default::default());
        let tensor_view = tensor_tex.create_view(&Default::default());
        let hist_a_view = hist_a.create_view(&Default::default());
        let hist_b_view = hist_b.create_view(&Default::default());

        let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg0"),
            layout: &bgl0,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: params_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&src_view) },
            ],
        });
        let bg_tensor_write = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg_tensor_write"),
            layout: &bgl_tensor_write,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tensor_view) },
            ],
        });
        let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg1"),
            layout: &bgl1,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tensor_view) },
                wgpu::BindGroupEntry { binding: 1, resource: strokes_buf.as_entire_binding() },
            ],
        });
        let bg2_a_to_b = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg2_a_to_b"),
            layout: &bgl2,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: strokes_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&hist_a_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&hist_b_view) },
            ],
        });
        let bg2_b_to_a = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg2_b_to_a"),
            layout: &bgl2,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: strokes_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&hist_b_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&hist_a_view) },
            ],
        });
        let bg3_a = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg3_a"),
            layout: &bgl3,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&hist_a_view),
            }],
        });
        let bg3_b = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg3_b"),
            layout: &bgl3,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&hist_b_view),
            }],
        });

        Self {
            device,
            queue,
            width,
            height,
            params,
            params_buf,
            tensor_pipe,
            strokes_pipe,
            painting_pipe,
            present_pipe,
            bg0,
            bg_tensor_write,
            bg1,
            bg2_a_to_b,
            bg2_b_to_a,
            bg3_a,
            bg3_b,
            read_a: true,
            tensor_ready: false,
            target_frames: 96,
        }
    }

    fn reset(&mut self) {
        self.params.frame = 0;
        self.params.has_history = 0;
        self.read_a = true;
    }

    fn step_and_present(&mut self, target_view: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());

        if !self.tensor_ready {
            self.queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.tensor_pipe);
            pass.set_bind_group(0, &self.bg0, &[]);
            pass.set_bind_group(1, &self.bg_tensor_write, &[]);
            pass.dispatch_workgroups(self.width.div_ceil(8), self.height.div_ceil(8), 1);
            self.tensor_ready = true;
        }

        if self.params.frame < self.target_frames {
            self.queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.strokes_pipe);
                pass.set_bind_group(0, &self.bg0, &[]);
                pass.set_bind_group(1, &self.bg1, &[]);
                let total = self.params.stroke_columns * self.params.stroke_rows;
                pass.dispatch_workgroups(total.div_ceil(64), 1, 1);
            }
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.painting_pipe);
                pass.set_bind_group(0, &self.bg0, &[]);
                pass.set_bind_group(1, if self.read_a { &self.bg2_a_to_b } else { &self.bg2_b_to_a }, &[]);
                pass.dispatch_workgroups(self.width.div_ceil(8), self.height.div_ceil(8), 1);
            }
            self.read_a = !self.read_a;
            self.params.frame += 1;
            self.params.has_history = 1;
        } else {
            self.queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
        }

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("present_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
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
            rpass.set_pipeline(&self.present_pipe);
            rpass.set_bind_group(0, &self.bg0, &[]);
            rpass.set_bind_group(1, if self.read_a { &self.bg3_a } else { &self.bg3_b }, &[]);
            rpass.draw(0..3, 0..1);
        }

        self.queue.submit(Some(encoder.finish()));
    }
}

fn load_source_image(path: &PathBuf) -> (Vec<u8>, u32, u32) {
    let img = image::open(path).expect("failed to open input image");
    let resized = if img.width() > 1280 {
        img.resize(1280, 960, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    (rgba.into_raw(), w, h)
}

fn run_headless(input: PathBuf, output: PathBuf, framed: bool) {
    let (rgba, w, h) = load_source_image(&input);
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("no GPU adapter found");
    let info = adapter.get_info();
    println!("GPU Adapter: {} ({:?})", info.name, info.backend);

    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None))
        .expect("failed to open GPU device");

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let out_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("headless_out"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let out_view = out_tex.create_view(&Default::default());

    let t0 = Instant::now();
    let mut engine = BrushworkEngine::new(device, queue, format, &rgba, w, h, framed);
    for _ in 0..engine.target_frames {
        engine.step_and_present(&out_view);
    }
    engine.device.poll(wgpu::Maintain::Wait);
    let elapsed = t0.elapsed();
    println!(
        "Rendered {} impasto Metal compute accumulation passes at {}x{} in {:.1} ms ({:.2} ms/frame)",
        engine.target_frames,
        w,
        h,
        elapsed.as_secs_f64() * 1000.0,
        elapsed.as_secs_f64() * 1000.0 / engine.target_frames as f64,
    );

    // Read back rendered PNG
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let unpadded_bpr = w * 4;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let readback = engine.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (padded_bpr * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = engine.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &out_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    engine.queue.submit(Some(enc.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    engine.device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();

    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h as usize {
        let start = row * padded_bpr as usize;
        pixels.extend_from_slice(&mapped[start..start + unpadded_bpr as usize]);
    }
    drop(mapped);
    readback.unmap();

    image::save_buffer(&output, &pixels, w, h, image::ColorType::Rgba8).expect("failed to save PNG");
    println!("Saved native Metal render -> {}", output.display());
}

struct InteractiveApp {
    input: PathBuf,
    framed: bool,
    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    engine: Option<BrushworkEngine>,
}

impl ApplicationHandler for InteractiveApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (rgba, w, h) = load_source_image(&self.input);
        let attrs = Window::default_attributes()
            .with_title("Dotwork Brushwork — Native Metal (R: Repaint, F: Frame, [/]: Relief)")
            .with_inner_size(winit::dpi::LogicalSize::new(w.min(1200), h.min(840)));
        let win = Arc::new(event_loop.create_window(attrs).expect("create window"));

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });
        let surface = instance.create_surface(win.clone()).expect("create Metal surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("no adapter");
        println!("Interactive GPU: {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default(), None))
            .expect("device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
        let size = win.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let engine = BrushworkEngine::new(device, queue, format, &rgba, w, h, self.framed);
        self.window = Some(win);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        self.engine = Some(engine);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let (Some(surface), Some(cfg), Some(engine)) =
                    (&self.surface, &mut self.surface_config, &self.engine)
                {
                    if new_size.width > 0 && new_size.height > 0 {
                        cfg.width = new_size.width;
                        cfg.height = new_size.height;
                        surface.configure(&engine.device, cfg);
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event: KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, .. },
                ..
            } => {
                if let Some(engine) = &mut self.engine {
                    match code {
                        KeyCode::Escape => event_loop.exit(),
                        KeyCode::KeyR => engine.reset(),
                        KeyCode::KeyF => {
                            engine.params.frame_enabled = 1 - engine.params.frame_enabled;
                            engine.reset();
                        }
                        KeyCode::BracketRight => {
                            engine.params.relief = (engine.params.relief + 0.05).min(0.8);
                        }
                        KeyCode::BracketLeft => {
                            engine.params.relief = (engine.params.relief - 0.05).max(0.0);
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(surface), Some(engine), Some(win)) =
                    (&self.surface, &mut self.engine, &self.window)
                {
                    if let Ok(frame) = surface.get_current_texture() {
                        let view = frame.texture.create_view(&Default::default());
                        engine.step_and_present(&view);
                        frame.present();
                    }
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let framed = args.iter().any(|a| a == "--framed");
    let positional: Vec<&String> = args.iter().skip(1).filter(|a| !a.starts_with("--")).collect();

    if args.iter().any(|a| a == "--headless") {
        let input = PathBuf::from(positional.first().expect("usage: --headless <in.jpg> <out.png>"));
        let output = PathBuf::from(positional.get(1).expect("usage: --headless <in.jpg> <out.png>"));
        run_headless(input, output, framed);
        return;
    }

    let input = PathBuf::from(
        positional
            .first()
            .expect("usage: dotwork-brushwork <image.jpg> [--framed] | --headless <in> <out.png>"),
    );
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = InteractiveApp {
        input,
        framed,
        window: None,
        surface: None,
        surface_config: None,
        engine: None,
    };
    event_loop.run_app(&mut app).expect("run app");
}
