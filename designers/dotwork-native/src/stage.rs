//! The canvas: a Dotwork `Player` drawn with wgpu into a `CAMetalLayer`.
//!
//! The engine (`dotwork-player-ffi`) writes every pass's frame record and params into one uniform
//! arena; this file uploads it and draws each pass as a full-screen triangle, the same way
//! `libs/player/src/engines/webgpu.ts` does on the web. Spike limits: one pass, no texture inputs.

use std::ffi::c_void;
use std::time::Instant;

use dotwork_player_ffi::{Player, PlayerOptions};

/// What the canvas draws at: every display frame, or snapped to a fixed rate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cap {
    Live,
    Fps(u32),
}

pub struct Stage {
    pub player: Player,
    gpu: Option<Gpu>,
    arena: Vec<u8>,
    cap: Cap,
    /// Wall-clock seconds not yet handed to the player (only used while capped).
    owed: f64,
    last: Instant,
    size_pts: (f64, f64),
    scale: f64,
    dirty: bool,
    /// Off-screen artboards hold still: their clock stops and nothing draws.
    pub visible: bool,
    /// The layer drawn into. A canvas that wasn't painted for a while can come back with a
    /// fresh view and layer, and then the stage attaches again.
    layer: *mut c_void,
    /// A layer that attaching to failed for, so it isn't tried again on every paint.
    refused: *mut c_void,
}

/// Bytes of the engine's frame record a shader reads when its bundle doesn't say.
const FRAME_RECORD_BYTES: usize = 48;
/// The uniform arena is sized in whole blocks of this many bytes.
const ARENA_BLOCK: usize = 256;
/// The engine's y direction for Metal, where clip space runs up.
const METAL_Y_SIGN: f32 = -1.0;
/// Pixels per point until the first `resize` gives the screen's own.
const START_SCALE: f64 = 2.0;
/// The most frames the display may hold queued, which wgpu takes as a hint.
const FRAME_LATENCY: u32 = 2;
/// Where a look's shader reads from, in bind group 0: its frame record, then its params.
const FRAME_BINDING: u32 = 0;
const PARAMS_BINDING: u32 = 1;

struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    arena_buf: wgpu::Buffer,
}

impl Stage {
    /// Read a bundle. A look this canvas can't draw yet is refused here, with a reason a person
    /// can read, so the canvas shows why instead of sitting blank.
    pub fn load(bundle_json: &str) -> Result<Self, String> {
        let player = Player::from_json(bundle_json, PlayerOptions::default()).map_err(|e| e.to_string())?;
        let passes = player.frame_passes().map_err(|e| e.to_string())?;
        let [pass] = passes else {
            return Err(format!("It draws in {} passes, and this app draws one for now.", passes.len()));
        };
        if !pass.inputs.is_empty() {
            return Err("It reads from textures, which this app can't draw yet.".into());
        }
        Ok(Self {
            player,
            gpu: None,
            arena: Vec::new(),
            cap: Cap::Live,
            owed: 0.0,
            last: Instant::now(),
            size_pts: (0.0, 0.0),
            scale: START_SCALE,
            dirty: true,
            visible: true,
            layer: std::ptr::null_mut(),
            refused: std::ptr::null_mut(),
        })
    }

    pub fn set_cap(&mut self, cap: Cap) {
        self.cap = cap;
        self.owed = 0.0;
        self.dirty = true;
    }

    /// Something changed outside the clock (a dial, a station): draw the next tick even if capped.
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    /// Attach to the hosted view's `CAMetalLayer`. Safety: `layer` must be a live `CAMetalLayer`.
    /// wgpu's surface retains it, so it stays alive for as long as the stage draws into it.
    pub unsafe fn attach(&mut self, layer: *mut c_void) -> Result<(), String> {
        let attached = unsafe { self.attach_to(layer) };
        self.refused = if attached.is_err() { layer } else { std::ptr::null_mut() };
        attached
    }

    /// Whether attaching to `layer` was tried and failed. Trying again would only fail again,
    /// and each try builds a GPU device.
    pub fn was_refused(&self, layer: *mut c_void) -> bool {
        !self.refused.is_null() && self.refused == layer
    }

    unsafe fn attach_to(&mut self, layer: *mut c_void) -> Result<(), String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = unsafe { instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer)) }
            .map_err(|e| format!("surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .map_err(|e| format!("adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|e| format!("device: {e}"))?;

        // Same colour handling as the web player: a non-sRGB swap format, so the shader's output
        // bytes land as-is.
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| *f == wgpu::TextureFormat::Bgra8Unorm)
            .or_else(|| caps.formats.first().copied())
            .ok_or("the display offers no drawable format")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: FRAME_LATENCY,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
        };

        // The engine's frame plan: y_sign -1 for Metal, the device's uniform alignment.
        let align = device.limits().min_uniform_buffer_offset_alignment as usize;
        let arena_len = self.player.open_frame_plan(METAL_Y_SIGN, align).map_err(|e| e.to_string())?;
        let layouts: Vec<_> = self.player.frame_plan().ok_or("no frame plan")?.layouts().cloned().collect();
        let [pass] = layouts.as_slice() else {
            return Err(format!("spike draws one pass; this look has {}", layouts.len()));
        };
        if !pass.spec.inputs.is_empty() {
            return Err("spike draws passes without texture inputs only".into());
        }
        let shader_key = pass.spec.shader.clone().ok_or("pass has no shader")?;
        let wgsl = self
            .player
            .shader(&shader_key)
            .and_then(|s| s.targets.wgsl.clone())
            .ok_or("bundle has no WGSL for this pass")?;
        let frame_bytes = self.player.frame_layout_bytes(&shader_key).unwrap_or(FRAME_RECORD_BYTES) as u64;

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("look"),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("look"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let arena_bytes = arena_len.max(ARENA_BLOCK).div_ceil(ARENA_BLOCK) * ARENA_BLOCK;
        let arena_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("arena"),
            size: arena_bytes as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: FRAME_BINDING,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &arena_buf,
                offset: pass.frame.start as u64,
                size: wgpu::BufferSize::new(frame_bytes),
            }),
        }];
        if !pass.params.is_empty() {
            entries.push(wgpu::BindGroupEntry {
                binding: PARAMS_BINDING,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &arena_buf,
                    offset: pass.params.start as u64,
                    size: wgpu::BufferSize::new(pass.params.len() as u64),
                }),
            });
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("look"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });

        self.layer = layer;
        self.size_pts = (0.0, 0.0);
        self.arena = vec![0; arena_bytes];
        self.gpu = Some(Gpu { surface, device, queue, config, pipeline, bind_group, arena_buf });
        self.last = Instant::now();
        self.dirty = true;
        Ok(())
    }

    /// Whether the stage draws into `layer` now.
    pub fn is_attached_to(&self, layer: *mut c_void) -> bool {
        self.gpu.is_some() && self.layer == layer
    }

    /// The canvas's size in points and the screen's pixels per point.
    pub fn resize(&mut self, width_pts: f64, height_pts: f64, scale: f64) {
        if (width_pts, height_pts) == self.size_pts && scale == self.scale {
            return;
        }
        self.size_pts = (width_pts, height_pts);
        self.scale = scale;
        self.player.set_surface(width_pts, height_pts, scale, None);
        let (w, h) = self.player.drawable_size();
        if let Some(gpu) = &mut self.gpu {
            gpu.config.width = w.max(1);
            gpu.config.height = h.max(1);
            gpu.surface.configure(&gpu.device, &gpu.config);
        }
        self.dirty = true;
    }

    /// The pixel size the layer's drawable should have.
    pub fn drawable_size(&self) -> (u32, u32) {
        self.player.drawable_size()
    }

    /// One display tick. Moves the clock and draws, or skips when capped and no step is due.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64();
        self.last = now;
        if !self.visible || self.gpu.is_none() || self.size_pts.0 < 1.0 || self.size_pts.1 < 1.0 {
            return;
        }
        match self.cap {
            Cap::Live => self.player.advance(dt),
            Cap::Fps(fps) => {
                // Stepped motion: the clock only moves in whole 1/fps steps, so the look holds
                // each frame like film on twos or threes.
                let step = 1.0 / fps as f64;
                self.owed += dt;
                if self.owed < step && !self.dirty {
                    return;
                }
                let steps = (self.owed / step).floor();
                self.owed -= steps * step;
                if steps > 0.0 {
                    self.player.advance(steps * step);
                }
            }
        }
        self.dirty = false;
        self.draw();
    }

    fn draw(&mut self) {
        let Some(gpu) = &self.gpu else { return };
        if let Err(e) = self.player.eval_frame_into(&mut self.arena) {
            eprintln!("frame: {e}");
            return;
        }
        gpu.queue.write_buffer(&gpu.arena_buf, 0, &self.arena);
        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("look"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&gpu.pipeline);
            pass.set_bind_group(0, &gpu.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
        frame.present();
    }
}
