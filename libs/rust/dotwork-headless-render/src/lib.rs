//! `dotwork-brushwork`: Brushwork, Dotwork's painterly renderer, as a library for hosts
//! (dotwork-ffi, `dotwork-cli render`) and the thin `dotwork-brushwork` sandbox binary. See
//! docs/unified-engine-and-designers-plan.md, section 4.3 (Crate 9).
//!
//! A [`Painter`] turns a source image into a painting on the GPU (wgpu + WGSL; Metal on Apple) in
//! the passes of [`SHADER_WGSL`]:
//! 1. `compute_tensor`, once: a Sobel structure tensor and a detail-adaptive stroke size;
//! 2. `compute_strokes`, each step: a jittered grid of strokes aligned to the tensor, following a
//!    smooth flow field where the image is flat, each stroke's pigment taken from the source with
//!    a little hue play;
//! 3. `compute_painting`, each step: every pixel gathers its neighbouring cells' strokes (curved
//!    procedural bristles) and mixes their pigment into the canvas so far with open Kubelka-Munk
//!    style subtractive mixing, building up paint height;
//! 4. `vs_present` / `fs_present`, each step: impasto relief lighting from the paint height, linen
//!    paper tooth and an optional deckled paper frame, drawn into any colour target.
//!
//! Strokes accumulate for [`Painter::target_frames`] steps ([`DEFAULT_TARGET_FRAMES`]); after that a
//! step only presents. The library never opens a window: [`Gpu::headless`] asks for an adapter with
//! no surface and [`Canvas`] is an offscreen target that reads back, so a CLI, a test or an FFI host
//! paints with no GUI session. A host with its own device, or a window surface, passes its device,
//! queue and texture view to the [`Painter`] instead.

#![forbid(unsafe_code)]

use std::fmt;
use std::path::Path;

pub use wgpu;

/// The renderer's WGSL: the `Params` uniform and every pass's entry point.
pub const SHADER_WGSL: &str = include_str!("shaders.wgsl");

/// Steps of stroke accumulation before a painting settles.
pub const DEFAULT_TARGET_FRAMES: u32 = 96;

/// A decoded image wider than [`FIT_WIDTH`] is scaled to fit `FIT_WIDTH` x [`FIT_HEIGHT`], aspect
/// kept, as the sandbox always has. Pixels a host passes to [`Source::from_rgba`] are used as given.
pub const FIT_WIDTH: u32 = 1280;
/// See [`FIT_WIDTH`].
pub const FIT_HEIGHT: u32 = 960;

/// Stroke cells beyond each edge of the grid, so strokes from just outside reach in. The shader's
/// `stroke_padding` (an `i32`; 3 has the same bits as a `u32`).
const STROKE_PADDING: u32 = 3;
/// Five `vec4<f32>` per stroke: placement, shape, pigment, bristles, grain.
const STROKE_RECORD_BYTES: u64 = 5 * 16;
/// The fields of the shader's `Params`, every one a 4-byte scalar.
const PARAM_COUNT: usize = 32;

// MARK: - Errors

/// Why the renderer couldn't do what it was asked.
#[derive(Debug)]
pub enum Error {
    /// An image couldn't be opened, decoded or written.
    Image(image::ImageError),
    /// No GPU adapter answered.
    NoAdapter,
    /// The adapter wouldn't open a device.
    Device(wgpu::RequestDeviceError),
    /// Pixels that don't make an image.
    InvalidSource(String),
    /// A style the renderer can't use.
    InvalidStyle(String),
    /// More than this device's limits allow.
    TooLarge(String),
    /// The painting couldn't be read back from the GPU.
    Readback(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Image(e) => write!(f, "image: {e}"),
            Self::NoAdapter => f.write_str("no GPU adapter found"),
            Self::Device(e) => write!(f, "failed to open the GPU device: {e}"),
            Self::InvalidSource(m) | Self::InvalidStyle(m) | Self::TooLarge(m) | Self::Readback(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Image(e) => Some(e),
            Self::Device(e) => Some(e),
            _ => None,
        }
    }
}

impl From<image::ImageError> for Error {
    fn from(e: image::ImageError) -> Self {
        Self::Image(e)
    }
}

// MARK: - Source images

/// An RGBA8 image to paint, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl Source {
    /// Pixels as given: `width * height * 4` bytes of RGBA8, rows top to bottom.
    pub fn from_rgba(rgba: Vec<u8>, width: u32, height: u32) -> Result<Self, Error> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidSource(format!("An image needs pixels; this one is {width} x {height}.")));
        }
        let expected = u64::from(width) * u64::from(height) * 4;
        if rgba.len() as u64 != expected {
            return Err(Error::InvalidSource(format!(
                "{width} x {height} RGBA8 is {expected} bytes, not {}.",
                rgba.len()
            )));
        }
        Ok(Self { rgba, width, height })
    }

    /// An encoded image (PNG or JPEG), fitted as the sandbox fits it ([`FIT_WIDTH`]).
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        Self::fitted(image::load_from_memory(bytes)?)
    }

    /// An image file (PNG or JPEG), fitted as the sandbox fits it ([`FIT_WIDTH`]).
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::fitted(image::open(path)?)
    }

    fn fitted(img: image::DynamicImage) -> Result<Self, Error> {
        let img = if img.width() > FIT_WIDTH {
            img.resize(FIT_WIDTH, FIT_HEIGHT, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        Self::from_rgba(rgba.into_raw(), width, height)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// Write RGBA8 pixels to `path` in the format its extension names (PNG for the sandbox).
pub fn save_rgba(path: impl AsRef<Path>, rgba: &[u8], width: u32, height: u32) -> Result<(), Error> {
    image::save_buffer(path, rgba, width, height, image::ColorType::Rgba8)?;
    Ok(())
}

// MARK: - Style

/// How a painting looks: brush, pigment, paper, relief, frame and ground. [`Style::default`] is the
/// sandbox's look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Stroke cells down the image's height (more cells, smaller strokes). Fixed once a [`Painter`]
    /// is made: it sizes the stroke buffer.
    pub grid_size: f32,
    pub brush_size: f32,
    pub brush_length: f32,
    pub brush_thinness: f32,
    /// 0 square-ended to 1 round-ended.
    pub brush_roundness: f32,
    /// How far each stroke strays from the brush, between broad, dab and streak profiles.
    pub brush_variation: f32,
    /// Curvature of each stroke's centreline.
    pub brush_bend: f32,
    pub paint_opacity: f32,
    /// Hue play in each stroke's pigment.
    pub hue_variation: f32,
    /// Dry-brush breakup of the bristles.
    pub grain_strength: f32,
    pub grain_softness: f32,
    pub streak_length: f32,
    /// Paint load at a stroke's long edges.
    pub dry_edge: f32,
    /// Bristle ridges across a stroke.
    pub bristle_density: f32,
    /// Scale and pull of the flow field strokes follow where the image is flat.
    pub flow_scale: f32,
    pub flow_strength: f32,
    /// Impasto: how strongly paint height catches the light.
    pub relief: f32,
    /// Linen paper tooth where the paint is thin.
    pub paper_texture: f32,
    /// A deckled paper frame around the painting.
    pub framed: bool,
    /// Half the painted area's width and height inside the frame, as fractions of the image.
    pub frame_half: [f32; 2],
    /// The canvas ground under the first strokes, RGB 0 to 1.
    pub ground: [f32; 3],
    /// The light's height over the canvas.
    pub light_z: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            grid_size: 24.0,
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
            framed: false,
            frame_half: [0.44, 0.43],
            ground: [0.05, 0.07, 0.12],
            light_z: 0.55,
        }
    }
}

impl Style {
    /// The finest stroke grid a painter takes.
    pub const MAX_GRID_SIZE: f32 = 256.0;
    /// The top of the sandbox's relief range (its `[` and `]` keys).
    pub const MAX_RELIEF: f32 = 0.8;

    /// Why the renderer can't use this style, if it can't: every number finite, the grid 1 to
    /// [`Style::MAX_GRID_SIZE`] cells, and the frame's half extents 0 to 0.5.
    pub fn check(&self) -> Result<(), Error> {
        let numbers = [
            ("grid_size", self.grid_size),
            ("brush_size", self.brush_size),
            ("brush_length", self.brush_length),
            ("brush_thinness", self.brush_thinness),
            ("brush_roundness", self.brush_roundness),
            ("brush_variation", self.brush_variation),
            ("brush_bend", self.brush_bend),
            ("paint_opacity", self.paint_opacity),
            ("hue_variation", self.hue_variation),
            ("grain_strength", self.grain_strength),
            ("grain_softness", self.grain_softness),
            ("streak_length", self.streak_length),
            ("dry_edge", self.dry_edge),
            ("bristle_density", self.bristle_density),
            ("flow_scale", self.flow_scale),
            ("flow_strength", self.flow_strength),
            ("relief", self.relief),
            ("paper_texture", self.paper_texture),
            ("frame_half", self.frame_half[0]),
            ("frame_half", self.frame_half[1]),
            ("ground", self.ground[0]),
            ("ground", self.ground[1]),
            ("ground", self.ground[2]),
            ("light_z", self.light_z),
        ];
        if let Some((name, value)) = numbers.iter().find(|(_, v)| !v.is_finite()) {
            return Err(Error::InvalidStyle(format!("{name} must be a finite number, not {value}.")));
        }
        if !(1.0..=Self::MAX_GRID_SIZE).contains(&self.grid_size) {
            return Err(Error::InvalidStyle(format!(
                "grid_size must be 1 to {}, not {}.",
                Self::MAX_GRID_SIZE,
                self.grid_size
            )));
        }
        if self.frame_half.iter().any(|h| !(0.0..=0.5).contains(h)) {
            return Err(Error::InvalidStyle(format!(
                "frame_half must be 0 to 0.5 each, not {:?}.",
                self.frame_half
            )));
        }
        Ok(())
    }
}

// MARK: - Layout and uniforms

/// The image and its stroke grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Grid {
    width: u32,
    height: u32,
    columns: u32,
    rows: u32,
}

impl Grid {
    /// The sandbox's grid for an image, in the same `f32` arithmetic; `None` past `u32`.
    fn new(width: u32, height: u32, grid_size: f32) -> Option<Self> {
        let aspect = width as f32 / height.max(1) as f32;
        // `as` saturates, and the sums are in u64, so no size overflows.
        let columns = u64::from((grid_size * aspect).ceil() as u32) + u64::from(STROKE_PADDING * 2);
        let rows = u64::from(grid_size.ceil() as u32) + u64::from(STROKE_PADDING * 2);
        Some(Self { width, height, columns: u32::try_from(columns).ok()?, rows: u32::try_from(rows).ok()? })
    }

    fn strokes(&self) -> u64 {
        u64::from(self.columns) * u64::from(self.rows)
    }
}

/// The shader's `Params`, field by field in its order, each as the 4 bytes' `u32` bits.
fn params(grid: &Grid, style: &Style, frame: u32, has_history: bool) -> [(&'static str, u32); PARAM_COUNT] {
    let s = style;
    [
        ("width", grid.width),
        ("height", grid.height),
        ("stroke_columns", grid.columns),
        ("stroke_rows", grid.rows),
        ("stroke_padding", STROKE_PADDING),
        ("frame", frame),
        ("has_history", u32::from(has_history)),
        ("frame_enabled", u32::from(s.framed)),
        ("grid_size", s.grid_size.to_bits()),
        ("brush_size", s.brush_size.to_bits()),
        ("brush_length", s.brush_length.to_bits()),
        ("brush_thinness", s.brush_thinness.to_bits()),
        ("brush_roundness", s.brush_roundness.to_bits()),
        ("brush_variation", s.brush_variation.to_bits()),
        ("brush_bend", s.brush_bend.to_bits()),
        ("paint_opacity", s.paint_opacity.to_bits()),
        ("hue_variation", s.hue_variation.to_bits()),
        ("grain_strength", s.grain_strength.to_bits()),
        ("grain_softness", s.grain_softness.to_bits()),
        ("streak_length", s.streak_length.to_bits()),
        ("dry_edge", s.dry_edge.to_bits()),
        ("bristle_density", s.bristle_density.to_bits()),
        ("flow_scale", s.flow_scale.to_bits()),
        ("flow_strength", s.flow_strength.to_bits()),
        ("relief", s.relief.to_bits()),
        ("paper_texture", s.paper_texture.to_bits()),
        ("frame_half_x", s.frame_half[0].to_bits()),
        ("frame_half_y", s.frame_half[1].to_bits()),
        ("ground_r", s.ground[0].to_bits()),
        ("ground_g", s.ground[1].to_bits()),
        ("ground_b", s.ground[2].to_bits()),
        ("light_z", s.light_z.to_bits()),
    ]
}

// MARK: - GPU

/// An instance on the platform's primary backends (Metal on Apple, Vulkan, DX12).
pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::PRIMARY, ..Default::default() })
}

/// The high-performance adapter, compatible with `surface` when there is one.
pub fn request_adapter(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<wgpu::Adapter, Error> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface,
        force_fallback_adapter: false,
    }))
    .ok_or(Error::NoAdapter)
}

/// Software/fallback adapter (e.g. llvmpipe/lavapipe/WARP) when no hardware GPU is present.
pub fn request_fallback_adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, Error> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: surface,
        force_fallback_adapter: true,
    }))
    .ok_or(Error::NoAdapter)
}

/// The high-performance adapter, asked for with no surface: no window or GUI session needed.
pub fn headless_adapter() -> Result<wgpu::Adapter, Error> {
    request_adapter(&instance(), None)
}

/// A device and queue to paint with.
#[derive(Debug)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The adapter's name and backend.
    pub adapter: wgpu::AdapterInfo,
}

impl Gpu {
    /// A device on [`headless_adapter`]: no window or GUI session needed.
    pub fn headless() -> Result<Self, Error> {
        Self::open(&headless_adapter()?)
    }

    /// A device on an adapter the host chose.
    pub fn open(adapter: &wgpu::Adapter) -> Result<Self, Error> {
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default(), None)).map_err(Error::Device)?;
        Ok(Self { device, queue, adapter: adapter.get_info() })
    }

    /// Block until the GPU has finished everything submitted.
    pub fn wait(&self) {
        let _ = self.device.poll(wgpu::Maintain::Wait);
    }
}

/// An offscreen colour target a [`Painter`] presents into, read back as RGBA8.
#[derive(Debug)]
pub struct Canvas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl Canvas {
    /// The format to make the painter with, for this target.
    pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("brushwork_canvas"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, width, height }
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// What the canvas shows, as RGBA8 rows top to bottom. Waits for the GPU.
    pub fn read_rgba(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Vec<u8>, Error> {
        let (w, h) = (self.width, self.height);
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let unpadded_bpr = w * 4;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("brushwork_readback"),
            size: u64::from(padded_bpr) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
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
        queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = device.poll(wgpu::Maintain::Wait);
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(Error::Readback(format!("Mapping the painting for reading failed: {e}."))),
            Err(_) => return Err(Error::Readback("The GPU never finished mapping the painting.".to_owned())),
        }
        let mapped = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity(unpadded_bpr as usize * h as usize);
        for row in 0..h as usize {
            let start = row * padded_bpr as usize;
            pixels.extend_from_slice(&mapped[start..start + unpadded_bpr as usize]);
        }
        drop(mapped);
        readback.unmap();
        Ok(pixels)
    }
}

/// Paint `source` to a settled painting offscreen and read it back: RGBA8 at the source's size.
pub fn paint_offscreen(gpu: &Gpu, source: &Source, style: &Style) -> Result<Vec<u8>, Error> {
    let canvas = Canvas::new(&gpu.device, source.width(), source.height());
    let mut painter = Painter::new(&gpu.device, &gpu.queue, Canvas::FORMAT, source, style)?;
    painter.paint(&gpu.device, &gpu.queue, canvas.view());
    canvas.read_rgba(&gpu.device, &gpu.queue)
}

// MARK: - Painter

/// One painting in progress: its pipelines, stroke buffer and the two history textures strokes
/// accumulate in. The host owns the device, queue and target; the painter borrows them per call.
#[derive(Debug)]
pub struct Painter {
    grid: Grid,
    style: Style,
    frame: u32,
    has_history: bool,
    target_frames: u32,
    read_a: bool,
    tensor_ready: bool,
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
}

impl Painter {
    /// A painter for `source` that presents into `target_format` targets. Refuses a style
    /// [`Style::check`] refuses, and an image or stroke grid past the device's limits.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        source: &Source,
        style: &Style,
    ) -> Result<Self, Error> {
        style.check()?;
        let (width, height) = (source.width(), source.height());
        let limits = device.limits();
        let max_side = limits.max_texture_dimension_2d;
        if width > max_side || height > max_side {
            return Err(Error::TooLarge(format!(
                "{width} x {height} is larger than this device's {max_side}-pixel textures."
            )));
        }
        let too_many = || {
            Error::TooLarge(format!(
                "A grid of {} for a {width} x {height} image needs more strokes than this device holds.",
                style.grid_size
            ))
        };
        let grid = Grid::new(width, height, style.grid_size).ok_or_else(too_many)?;
        let stroke_bytes = grid.strokes() * STROKE_RECORD_BYTES;
        let max_groups = u64::from(limits.max_compute_workgroups_per_dimension);
        let fits = stroke_bytes <= u64::from(limits.max_storage_buffer_binding_size).min(limits.max_buffer_size)
            && grid.strokes().div_ceil(64) <= max_groups
            && u64::from(width.div_ceil(8)) <= max_groups
            && u64::from(height.div_ceil(8)) <= max_groups;
        if !fits {
            return Err(too_many());
        }

        let params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: (PARAM_COUNT * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let tex_size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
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
            source.rgba(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * width), rows_per_image: Some(height) },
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
            size: stroke_bytes,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("brushwork_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER_WGSL.into()),
        });

        let sampled = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let storage_write = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format: wgpu::TextureFormat::Rgba16Float,
                view_dimension: wgpu::TextureViewDimension::D2,
            },
            count: None,
        };
        let storage_buffer = |binding: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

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
                sampled(1, wgpu::ShaderStages::COMPUTE),
            ],
        });
        let bgl_tensor_write = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl_tensor_write"),
            entries: &[storage_write(0)],
        });
        let bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl1"),
            entries: &[sampled(0, wgpu::ShaderStages::COMPUTE), storage_buffer(1, false)],
        });
        let bgl2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl2"),
            entries: &[storage_buffer(0, true), sampled(1, wgpu::ShaderStages::COMPUTE), storage_write(2)],
        });
        let bgl3 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl3"),
            entries: &[sampled(0, wgpu::ShaderStages::FRAGMENT)],
        });

        let layout = |label: &str, second: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[&bgl0, second],
                push_constant_ranges: &[],
            })
        };
        let tensor_layout = layout("tensor_layout", &bgl_tensor_write);
        let strokes_layout = layout("strokes_layout", &bgl1);
        let painting_layout = layout("painting_layout", &bgl2);
        let present_layout = layout("present_layout", &bgl3);

        let compute = |label: &str, layout: &wgpu::PipelineLayout| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                module: &shader,
                entry_point: Some(label),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let tensor_pipe = compute("compute_tensor", &tensor_layout);
        let strokes_pipe = compute("compute_strokes", &strokes_layout);
        let painting_pipe = compute("compute_painting", &painting_layout);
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
                    format: target_format,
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
        let view = wgpu::BindingResource::TextureView;
        // Bindings 0, 1, 2, ... in order.
        let group = |label: &str, layout: &wgpu::BindGroupLayout, resources: Vec<wgpu::BindingResource<'_>>| {
            let entries: Vec<wgpu::BindGroupEntry<'_>> =
                (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &entries })
        };
        let bg0 = group("bg0", &bgl0, vec![params_buf.as_entire_binding(), view(&src_view)]);
        let bg_tensor_write = group("bg_tensor_write", &bgl_tensor_write, vec![view(&tensor_view)]);
        let bg1 = group("bg1", &bgl1, vec![view(&tensor_view), strokes_buf.as_entire_binding()]);
        let bg2_a_to_b =
            group("bg2_a_to_b", &bgl2, vec![strokes_buf.as_entire_binding(), view(&hist_a_view), view(&hist_b_view)]);
        let bg2_b_to_a =
            group("bg2_b_to_a", &bgl2, vec![strokes_buf.as_entire_binding(), view(&hist_b_view), view(&hist_a_view)]);
        let bg3_a = group("bg3_a", &bgl3, vec![view(&hist_a_view)]);
        let bg3_b = group("bg3_b", &bgl3, vec![view(&hist_b_view)]);

        let painter = Self {
            grid,
            style: *style,
            frame: 0,
            has_history: false,
            target_frames: DEFAULT_TARGET_FRAMES,
            read_a: true,
            tensor_ready: false,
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
        };
        painter.upload(queue);
        Ok(painter)
    }

    /// The image's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.grid.width, self.grid.height)
    }

    pub fn style(&self) -> &Style {
        &self.style
    }

    /// A new look from the next step on; strokes already painted stay ([`Painter::reset`] repaints).
    /// The grid size can't change: it sized the stroke buffer, so a new grid needs a new painter.
    pub fn set_style(&mut self, style: Style) -> Result<(), Error> {
        style.check()?;
        if style.grid_size.to_bits() != self.style.grid_size.to_bits() {
            return Err(Error::InvalidStyle(format!(
                "grid_size is fixed at {} once a painter is made; make a new painter for {}.",
                self.style.grid_size, style.grid_size
            )));
        }
        self.style = style;
        Ok(())
    }

    /// Frame or unframe the painting and repaint it from the ground (the sandbox's F key).
    pub fn set_framed(&mut self, framed: bool) {
        self.style.framed = framed;
        self.reset();
    }

    /// Move the relief by `delta`, held to 0 to [`Style::MAX_RELIEF`] (the sandbox's `[` and `]`
    /// keys). Shows at the next step without repainting. A delta that isn't finite is ignored.
    pub fn nudge_relief(&mut self, delta: f32) {
        if delta.is_finite() {
            self.style.relief = (self.style.relief + delta).clamp(0.0, Style::MAX_RELIEF);
        }
    }

    /// Accumulation steps painted since the last reset.
    pub fn frames_painted(&self) -> u32 {
        self.frame
    }

    pub fn target_frames(&self) -> u32 {
        self.target_frames
    }

    /// How many steps paint strokes before the painting settles.
    pub fn set_target_frames(&mut self, frames: u32) {
        self.target_frames = frames;
    }

    /// Every accumulation step is painted: a step now only presents.
    pub fn is_settled(&self) -> bool {
        self.frame >= self.target_frames
    }

    /// Start the painting again from the ground (the sandbox's R key).
    pub fn reset(&mut self) {
        self.frame = 0;
        self.has_history = false;
        self.read_a = true;
    }

    fn upload(&self, queue: &wgpu::Queue) {
        let words = params(&self.grid, &self.style, self.frame, self.has_history).map(|(_, word)| word);
        queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&words));
    }

    /// One step: the structure tensor the first time, a pass of strokes until the painting settles,
    /// then the impasto lighting into `target` (a view of a [`Painter::new`] `target_format`
    /// texture), submitted on `queue`.
    pub fn step_and_present(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView) {
        let mut encoder = device.create_command_encoder(&Default::default());
        let (width, height) = self.size();

        if !self.tensor_ready {
            self.upload(queue);
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.tensor_pipe);
            pass.set_bind_group(0, &self.bg0, &[]);
            pass.set_bind_group(1, &self.bg_tensor_write, &[]);
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
            self.tensor_ready = true;
        }

        self.upload(queue);
        if !self.is_settled() {
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.strokes_pipe);
                pass.set_bind_group(0, &self.bg0, &[]);
                pass.set_bind_group(1, &self.bg1, &[]);
                pass.dispatch_workgroups((self.grid.columns * self.grid.rows).div_ceil(64), 1, 1);
            }
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.painting_pipe);
                pass.set_bind_group(0, &self.bg0, &[]);
                pass.set_bind_group(1, if self.read_a { &self.bg2_a_to_b } else { &self.bg2_b_to_a }, &[]);
                pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
            }
            self.read_a = !self.read_a;
            self.frame += 1;
            self.has_history = true;
        }

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("present_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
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

        queue.submit(Some(encoder.finish()));
    }

    /// Step until the painting settles, at least once so `target` shows it. Returns the steps
    /// taken: [`Painter::target_frames`] for a fresh painter.
    pub fn paint(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView) -> u32 {
        let mut steps = 0;
        loop {
            self.step_and_present(device, queue, target);
            steps += 1;
            if self.is_settled() {
                return steps;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `struct Params` in the WGSL: each field's name and type, in order.
    fn wgsl_params() -> Vec<(&'static str, &'static str)> {
        let body = SHADER_WGSL
            .split("struct Params {")
            .nth(1)
            .and_then(|rest| rest.split("};").next())
            .expect("struct Params in the WGSL");
        body.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with("//"))
            .map(|line| {
                let (name, ty) = line.trim_end_matches(',').split_once(':').unwrap_or_else(|| panic!("field {line}"));
                (name.trim(), ty.trim())
            })
            .collect()
    }

    #[test]
    fn params_pack_in_the_shader_struct_order() {
        let fields = wgsl_params();
        // Only 4-byte scalars, so field i sits at byte 4i and the struct is PARAM_COUNT * 4 bytes, a
        // multiple of 16 as a uniform needs.
        assert!(fields.iter().all(|(_, ty)| matches!(*ty, "u32" | "i32" | "f32")), "{fields:?}");
        assert_eq!(fields.len(), PARAM_COUNT);
        assert_eq!((PARAM_COUNT * 4) % 16, 0);

        let grid = Grid::new(200, 100, 24.0).expect("grid");
        let packed = params(&grid, &Style::default(), 7, true);
        let names: Vec<&str> = packed.iter().map(|(name, _)| *name).collect();
        let wgsl: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, wgsl);

        let word = |name: &str| packed.iter().find(|(n, _)| *n == name).map(|(_, w)| *w).expect(name);
        assert_eq!((word("width"), word("height")), (200, 100));
        assert_eq!((word("stroke_columns"), word("stroke_rows")), (54, 30), "48 and 24 cells, 3 more each side");
        assert_eq!(word("stroke_padding") as i32, 3);
        assert_eq!((word("frame"), word("has_history"), word("frame_enabled")), (7, 1, 0));
        assert_eq!(f32::from_bits(word("brush_size")), 1.15);
        assert_eq!(f32::from_bits(word("relief")), 0.22);
        assert_eq!(f32::from_bits(word("frame_half_y")), 0.43);
        assert_eq!(f32::from_bits(word("ground_b")), 0.12);
        assert_eq!(f32::from_bits(word("light_z")), 0.55);
        let framed = params(&grid, &Style { framed: true, ..Style::default() }, 0, false);
        assert_eq!(framed[7], ("frame_enabled", 1));
    }

    #[test]
    fn the_grid_is_the_sandboxs_and_never_overflows() {
        assert_eq!(Grid::new(100, 100, 24.0).map(|g| (g.columns, g.rows)), Some((30, 30)));
        assert_eq!(Grid::new(100, 0, 24.0).map(|g| g.rows), Some(30), "a zero height reads as 1");
        // 256 cells across an image 2^32 times wider than tall: past u32, refused rather than wrapped.
        assert_eq!(Grid::new(u32::MAX, 1, Style::MAX_GRID_SIZE), None);
    }

    #[test]
    fn styles_and_sources_are_checked() {
        assert!(Style::default().check().is_ok());
        assert!(Style { grid_size: 0.5, ..Style::default() }.check().is_err());
        assert!(Style { grid_size: 300.0, ..Style::default() }.check().is_err());
        assert!(Style { relief: f32::NAN, ..Style::default() }.check().is_err());
        assert!(Style { frame_half: [0.6, 0.4], ..Style::default() }.check().is_err());

        assert!(matches!(Source::from_rgba(vec![0; 10], 2, 2), Err(Error::InvalidSource(_))));
        assert!(matches!(Source::from_rgba(Vec::new(), 0, 3), Err(Error::InvalidSource(_))));
        let s = Source::from_rgba(vec![7; 2 * 3 * 4], 2, 3).expect("2 x 3");
        assert_eq!((s.width(), s.height(), s.rgba().len()), (2, 3, 24));
        assert!(matches!(Source::decode(b"not an image"), Err(Error::Image(_))));
    }
}
