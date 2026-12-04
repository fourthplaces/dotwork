// Dotwork Painterly — Native Metal / WebGPU WGSL Compute Pipeline
// Inspired by Maxime Heckel's painting9 + Shades of Halftone (#breaking-the-grid):
//   Pass 1 (compute_tensor):   4px Sobel structure tensor + adaptive detail sizing
//   Pass 2 (compute_strokes):  jittered grid strokes aligned to tensor + smooth flow field
//   Pass 3 (compute_painting): neighbor-cell gather, curved procedural bristles, physical pigment mixing
//   Pass 4 (light_painting):   Sobel impasto relief lighting + woven linen paper tooth + deckled border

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
};

fn random(p: vec2f) -> f32 {
  return fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453123);
}

fn hash22(p: vec2f) -> vec2f {
  return fract(sin(vec2f(
    dot(p, vec2f(127.1, 311.7)),
    dot(p, vec2f(269.5, 183.3))
  )) * 43758.5453);
}

fn brush_noise(p: vec2f) -> f32 {
  let cell = floor(p);
  let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(random(cell), random(cell + vec2f(1.0, 0.0)), u.x),
    mix(random(cell + vec2f(0.0, 1.0)), random(cell + vec2f(1.0, 1.0)), u.x),
    u.y
  );
}

fn paper_grain(px: vec2f) -> f32 {
  let weave = 0.5 + 0.25 * sin(px.x * 1.45) * sin(px.y * 1.45);
  let fibers = brush_noise(px * 0.42) * 0.6 + brush_noise(px * 1.15 + vec2f(19.3, 7.1)) * 0.4;
  return mix(fibers, weave, 0.28);
}

fn rgb_to_hsv(c: vec3f) -> vec3f {
  let k = vec4f(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
  let p = select(vec4f(c.bg, k.wz), vec4f(c.gb, k.xy), c.g >= c.b);
  let q = select(vec4f(p.xyw, c.r), vec4f(c.r, p.yzx), c.r >= p.x);
  let d = q.x - min(q.w, q.y);
  return vec3f(abs(q.z + (q.w - q.y) / (6.0 * d + 1e-10)), d / (q.x + 1e-10), q.x);
}

fn hsv_to_rgb(c: vec3f) -> vec3f {
  let p = abs(fract(c.xxx + vec3f(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0);
  return c.z * mix(vec3f(1.0), clamp(p - 1.0, vec3f(0.0), vec3f(1.0)), c.y);
}

// Open Kubelka-Munk / subtractive-perceptual pigment blending (no proprietary LUT required).
// Blue + Yellow bends naturally through rich green instead of muddy gray.
fn mix_pigments(a: vec3f, b: vec3f, t: f32) -> vec3f {
  let sa = max(a, vec3f(0.002));
  let sb = max(b, vec3f(0.002));
  // Log-space geometric blend mimics subtractive pigment absorption
  let sub_mix = exp(mix(log(sa), log(sb), t));
  let lin_mix = mix(sa, sb, t);
  // Subtle chroma preservation so complementary mixes stay luminous rather than dead
  let blended = mix(lin_mix, sub_mix, 0.55);
  return clamp(blended, vec3f(0.0), vec3f(1.0));
}

fn stroke_profile(seed: vec2f) -> vec4f {
  let choice = random(seed + vec2f(17.3, 53.7));
  let broad = vec4f(1.18, 1.0, 0.85, 0.14);
  let dab = vec4f(0.82, 0.62, 1.0, 0.92);
  let streak = vec4f(0.92, 1.65, 1.55, 0.40);
  var profile = mix(broad, dab, smoothstep(0.38, 0.48, choice));
  profile = mix(profile, streak, smoothstep(0.68, 0.78, choice));
  let detail = hash22(seed + vec2f(91.7, 26.4));
  profile.x *= mix(0.9, 1.12, detail.x);
  profile.y *= mix(0.9, 1.12, detail.y);
  profile.z *= mix(0.9, 1.12, random(seed + vec2f(7.1, 83.2)));
  profile.w = clamp(profile.w + (detail.x - 0.5) * 0.16, 0.0, 1.0);
  return profile;
}

fn procedural_brush(
  brush_uv: vec2f,
  shape_mask: f32,
  pixel: vec2f,
  variation: vec2f,
  grain_strength: f32,
  grain_softness: f32,
  streak_length: f32,
  dry_edge: f32,
  bristle_density: f32,
) -> vec2f {
  let ridges = brush_noise(brush_uv * vec2f(2.5 / max(streak_length, 0.1), bristle_density) + variation * 97.0);
  let cloud = brush_noise(brush_uv * vec2f(3.0, 5.0) + variation * 43.0);
  let tooth = brush_noise(pixel * 0.65);
  let grain = ridges * 0.55 + tooth * 0.25 + cloud * 0.20;
  let threshold = grain_strength * (1.0 - grain) - 0.25;
  let load = mix(0.88, 0.26, smoothstep(0.15, 1.0, brush_uv.x));
  let edge = mix(1.0, dry_edge, smoothstep(0.55, 1.0, abs(brush_uv.y * 2.0 - 1.0)));
  let landing = smoothstep(0.0, 0.06 + variation.x * 0.08, brush_uv.x);
  let coverage = shape_mask * landing * smoothstep(threshold - grain_softness, threshold + grain_softness, load * edge);
  let height = load * (0.25 + 0.75 * ridges) * (0.8 + 0.2 * tooth);
  return vec2f(coverage, height);
}

// ============================================================
// PASS 1: Structure Tensor + Detail-Adaptive Size
// ============================================================
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var source_tex: texture_2d<f32>;

@group(1) @binding(0) var tensor_out: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn compute_tensor(@builtin(global_invocation_id) gid: vec3u) {
  if (gid.x >= params.width || gid.y >= params.height) { return; }
  let coord = vec2i(i32(gid.x), i32(gid.y));
  let limit = vec2i(i32(params.width) - 1, i32(params.height) - 1);

  var sx = vec3f(0.0);
  var sy = vec3f(0.0);
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let c = textureLoad(source_tex, clamp(coord + vec2i(x, y) * 4, vec2i(0), limit), 0).rgb;
      sx += c * f32(x) * select(1.0, 2.0, y == 0);
      sy -= c * f32(y) * select(1.0, 2.0, x == 0);
    }
  }
  let gx = dot(sx, sx);
  let gy = dot(sy, sy);
  let gxy = dot(sx, sy);

  // Fine strokes near high-contrast silhouettes & edges, broad strokes across open sky/water
  let detail = smoothstep(0.04, 0.22, sqrt(gx + gy));
  let size_factor = mix(1.35, 0.56, detail);
  textureStore(tensor_out, coord, vec4f(gx, gy, gxy, size_factor));
}

// ============================================================
// PASS 2: Jittered Grid Stroke Generator
// ============================================================
@group(1) @binding(0) var tensor_in: texture_2d<f32>;
@group(1) @binding(1) var<storage, read_write> strokes_rw: array<vec4f>;

@compute @workgroup_size(64)
fn compute_strokes(@builtin(global_invocation_id) gid: vec3u) {
  let index = gid.x;
  let total = params.stroke_columns * params.stroke_rows;
  if (index >= total) { return; }

  let record = index * 5u;
  strokes_rw[record + 1u] = vec4f(0.0);

  let stroke_cell = vec2f(
    f32(i32(index % params.stroke_columns) - params.stroke_padding),
    f32(i32(index / params.stroke_columns) - params.stroke_padding),
  );
  let dims = vec2f(f32(params.width), f32(params.height));
  let aspect = dims.x / max(dims.y, 1.0);
  let t = f32(params.frame) * 0.731;
  let jitter = hash22(stroke_cell + vec2f(t, t * 1.37));
  let p = (stroke_cell + jitter) / (params.grid_size * vec2f(aspect, 1.0));

  if (params.frame_enabled != 0u) {
    if (abs(p.x - 0.5) > params.frame_half_x || abs(p.y - 0.5) > params.frame_half_y) {
      return;
    }
  } else {
    if (p.x < -0.05 || p.x > 1.05 || p.y < -0.05 || p.y > 1.05) {
      return;
    }
  }

  let limit = vec2i(i32(params.width) - 1, i32(params.height) - 1);
  let sample_coord = clamp(vec2i(vec2f(p.x, 1.0 - p.y) * dims), vec2i(0), limit);
  let base = textureLoad(source_tex, sample_coord, 0).rgb;

  let profile = stroke_profile(stroke_cell + vec2f(f32(params.frame) * 0.11, 0.0));
  let field = textureLoad(tensor_in, sample_coord, 0);
  let stroke_size = params.brush_size * mix(1.0, profile.x, params.brush_variation) * field.a;
  let stroke_length = params.brush_length * mix(1.0, profile.y, params.brush_variation);
  let stroke_thinness = params.brush_thinness * mix(1.0, profile.z, params.brush_variation);
  let stroke_roundness = clamp(params.brush_roundness + params.brush_variation * (profile.w - 0.35), 0.0, 1.0);

  let tensor_dir = vec2f(field.r - field.g, 2.0 * field.b);
  var angle = 0.0;
  if (length(tensor_dir) > 1e-7) {
    angle = 0.5 * atan2(tensor_dir.y, tensor_dir.x) + 1.57079632679;
  }
  // Smooth continuous orientation field for flat regions (double-angle axial blend avoids 180-deg flips)
  let flow_pos = p * vec2f(aspect, 1.0) * params.flow_scale;
  let flow_angle = (brush_noise(flow_pos + vec2f(13.7, 5.1)) - 0.5) * 3.14159265359;
  let energy = max(field.r + field.g, 0.0);
  let coherence = clamp(length(tensor_dir) / max(energy, 1e-7), 0.0, 1.0);
  let confidence = smoothstep(0.02, 0.10, sqrt(energy)) * smoothstep(0.2, 0.8, coherence);
  let diff = flow_angle - angle;
  let axial_delta = 0.5 * atan2(sin(2.0 * diff), cos(2.0 * diff));
  angle += axial_delta * (1.0 - confidence) * params.flow_strength;

  var hsv = rgb_to_hsv(base);
  hsv.x += params.hue_variation * select(
    mix(-0.035, 0.035, random(p + vec2f(1.0, 2.0))),
    mix(-0.015, 0.012, random(p + vec2f(1.0, 2.0))),
    random(p) < 0.75,
  );
  hsv.y = clamp(hsv.y * 1.14, 0.0, 1.0);
  let pigment = clamp(hsv_to_rgb(hsv), vec3f(0.0), vec3f(1.0));

  strokes_rw[record] = vec4f(p, vec2f(2.0 / max(stroke_length, 0.1), 2.8 * stroke_thinness) / max(stroke_size, 0.05));
  strokes_rw[record + 1u] = vec4f(cos(angle), sin(angle), stroke_roundness, 1.0 + params.brush_bend);
  strokes_rw[record + 2u] = vec4f(pigment, params.paint_opacity);
  strokes_rw[record + 3u] = vec4f(hash22(stroke_cell + vec2f(31.7, 9.2)), params.bristle_density, 1.0);
  strokes_rw[record + 4u] = vec4f(params.grain_strength, params.grain_softness, params.streak_length, params.dry_edge);
}

// ============================================================
// PASS 3: Neighbor-Cell Gather & Pigment Accumulation
// ============================================================
@group(1) @binding(0) var<storage, read> strokes_ro: array<vec4f>;
@group(1) @binding(1) var history_tex: texture_2d<f32>;
@group(1) @binding(2) var painting_out: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn compute_painting(@builtin(global_invocation_id) gid: vec3u) {
  if (gid.x >= params.width || gid.y >= params.height) { return; }
  let coord = vec2i(i32(gid.x), i32(gid.y));
  let dims = vec2f(f32(params.width), f32(params.height));
  let screen_uv = (vec2f(coord) + 0.5) / dims;
  let uv = vec2f(screen_uv.x, 1.0 - screen_uv.y);
  let aspect = dims.x / max(dims.y, 1.0);

  let on_frame = params.frame_enabled != 0u
    && (abs(uv.x - 0.5) > params.frame_half_x || abs(uv.y - 0.5) > params.frame_half_y);

  var col = vec3f(params.ground_r, params.ground_g, params.ground_b);
  if (on_frame) {
    col = vec3f(0.985, 0.982, 0.975);
  }
  var paint_height = 0.0;

  if (params.has_history != 0u) {
    let prev = textureLoad(history_tex, coord, 0);
    col = prev.rgb;
    paint_height = prev.a;
  }

  let cell = floor(uv * params.grid_size * vec2f(aspect, 1.0));
  let search_radius = params.stroke_padding - 1;
  let cols = i32(params.stroke_columns);
  let rows = i32(params.stroke_rows);

  for (var dy = -search_radius; dy <= search_radius; dy++) {
    for (var dx = -search_radius; dx <= search_radius; dx++) {
      let cx = i32(cell.x) + dx + params.stroke_padding;
      let cy = i32(cell.y) + dy + params.stroke_padding;
      if (cx < 0 || cx >= cols || cy < 0 || cy >= rows) { continue; }
      let record = (u32(cy) * params.stroke_columns + u32(cx)) * 5u;
      let shape = strokes_ro[record + 1u];
      if (shape.w == 0.0) { continue; }

      let placement = strokes_ro[record];
      let delta = (uv - placement.xy) * vec2f(aspect, 1.0);
      let offset = vec2f(
        shape.x * delta.x + shape.y * delta.y,
        -shape.y * delta.x + shape.x * delta.y,
      ) * placement.zw;
      let shape_offset = offset * vec2f(aspect, 1.0);
      let half_size = vec2f(0.018 * aspect, 0.01) + 0.01;
      var local = shape_offset / half_size;
      if (abs(local.x) >= 1.0 || abs(local.y) >= 1.0) { continue; }

      // Curved parabolic centerline warp
      let bend = shape.w - 1.0;
      let seed = strokes_ro[record + 3u].x;
      let signed_bend = bend * select(-1.0, 1.0, seed > 0.5);
      local.y = (local.y - signed_bend * (1.0 - local.x * local.x)) / max(1.0 - bend, 0.15);

      let radius = shape.z;
      let cap_x = max(abs(local.x) - (1.0 - radius), 0.0);
      let cross_section = 1.0 - radius + sqrt(max(radius * radius - cap_x * cap_x, 0.0));
      if (cross_section <= 0.0001 || abs(local.y) >= cross_section) { continue; }

      let brush_uv = vec2f(local.x, local.y / cross_section) * 0.5 + 0.5;
      let shape_mask = 1.0 - smoothstep(cross_section - 0.018, cross_section, abs(local.y));
      let grain = strokes_ro[record + 4u];
      let paint_info = strokes_ro[record + 2u];
      let stroke_meta = strokes_ro[record + 3u];

      let brush_sample = procedural_brush(
        brush_uv, shape_mask, vec2f(coord), stroke_meta.xy,
        grain.x, grain.y, grain.z, grain.w, stroke_meta.z,
      );
      let coverage = brush_sample.x;
      if (coverage > 0.01 && paint_info.a > 0.0) {
        let amount = coverage * paint_info.a;
        col = mix_pigments(col, paint_info.rgb, amount);
        paint_height = mix(paint_height, brush_sample.y * stroke_meta.w, amount);
      }
    }
  }

  textureStore(painting_out, coord, vec4f(clamp(col, vec3f(0.03), vec3f(0.98)), paint_height));
}

// ============================================================
// PASS 4: Impasto Relief Lighting & Final Presentation
// ============================================================
@group(1) @binding(0) var final_painting: texture_2d<f32>;

struct VsOut {
  @builtin(position) pos: vec4f,
  @location(0) uv: vec2f,
};

@vertex
fn vs_present(@builtin(vertex_index) vid: u32) -> VsOut {
  var out: VsOut;
  let x = select(-1.0, 3.0, vid == 1u);
  let y = select(-1.0, 3.0, vid == 2u);
  out.pos = vec4f(x, y, 0.0, 1.0);
  out.uv = vec2f((x + 1.0) * 0.5, 1.0 - (y + 1.0) * 0.5);
  return out;
}

@fragment
fn fs_present(in: VsOut) -> @location(0) vec4f {
  let limit = vec2i(i32(params.width) - 1, i32(params.height) - 1);
  let coord = clamp(vec2i(in.uv * vec2f(f32(params.width), f32(params.height))), vec2i(0), limit);
  let paint = textureLoad(final_painting, coord, 0);

  let uv_up = vec2f(in.uv.x, 1.0 - in.uv.y);
  let on_frame = params.frame_enabled != 0u
    && (abs(uv_up.x - 0.5) > params.frame_half_x || abs(uv_up.y - 0.5) > params.frame_half_y);
  if (on_frame && paint.a <= 0.005) {
    return vec4f(0.985, 0.982, 0.975, 1.0);
  }

  let paper_amt = select(params.paper_texture, 0.0, on_frame) * mix(1.0, 0.25, clamp(paint.a, 0.0, 1.0));
  var dx = 0.0;
  var dy = 0.0;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      let nc = clamp(coord + vec2i(x, y), vec2i(0), limit);
      let ph = textureLoad(final_painting, nc, 0).a;
      let pg = paper_grain(vec2f(nc));
      let h = ph * params.relief + pg * paper_amt;
      dx += h * f32(x) * select(1.0, 2.0, y == 0);
      dy -= h * f32(y) * select(1.0, 2.0, x == 0);
    }
  }

  let aspect = f32(params.width) / max(f32(params.height), 1.0);
  let normal = normalize(vec3f(-dx, -dy, 1.0));
  let pos = vec3f(in.uv.x * aspect, 1.0 - in.uv.y, 0.0);
  let light_dir = normalize(vec3f(1.1 * aspect, 1.1, params.light_z) - pos);
  let half_dir = normalize(light_dir + vec3f(0.0, 0.0, 1.0));

  let diffuse = 0.56 + max(dot(normal, light_dir), 0.0) * 0.72;
  let specular = pow(max(dot(normal, half_dir), 0.0), 24.0) * 0.14 * clamp(paint.a * 1.5, 0.0, 1.0);
  let lin = pow(max(paint.rgb, vec3f(0.0)), vec3f(2.2));
  let lit = pow(max(lin * diffuse + vec3f(specular), vec3f(0.0)), vec3f(1.0 / 2.2));
  return vec4f(clamp(lit, vec3f(0.0), vec3f(1.0)), 1.0);
}
