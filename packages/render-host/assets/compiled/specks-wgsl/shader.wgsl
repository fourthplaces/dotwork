struct FrameUniforms {
    resolution: vec2<f32>,
    backing_scale: f32,
    mm_per_px: f32,
    ambient_secs: f32,
    cue_secs: f32,
    transition_secs: f32,
    calm: f32,
}

struct Params {
    paper: vec4<f32>,
    ink: vec4<f32>,
    accent: vec4<f32>,
    density: f32,
    radius: f32,
    tooth: f32,
    drift: f32,
    seed: vec4<f32>,
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(0) @binding(0) 
var<uniform> frame: FrameUniforms;
@group(0) @binding(1) 
var<uniform> params: Params;

fn hash21_(p_in: vec2<f32>) -> f32 {
    var p: vec2<f32>;

    p = fract((p_in * vec2<f32>(123.34f, 456.21f)));
    let _e7 = p;
    let _e8 = p;
    let _e9 = p;
    p = (_e7 + vec2(dot(_e8, (_e9 + vec2(45.32f)))));
    let _e17 = p.x;
    let _e19 = p.y;
    return fract((_e17 * _e19));
}

fn hash22_(p_in_1: vec2<f32>) -> vec2<f32> {
    var p3_: vec3<f32>;

    p3_ = fract((vec3<f32>(p_in_1.x, p_in_1.y, p_in_1.x) * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e12 = p3_;
    let _e13 = p3_;
    let _e14 = p3_;
    p3_ = (_e12 + vec3(dot(_e13, (_e14.yzx + vec3(33.33f)))));
    let _e22 = p3_;
    let _e24 = p3_;
    let _e27 = p3_;
    return fract(((_e22.xx + _e24.yz) * _e27.zy));
}

fn rm_paper_hash(p_in_2: vec2<f32>) -> f32 {
    var p_1: vec2<f32>;

    p_1 = fract((p_in_2 * vec2<f32>(0.1031f, 0.103f)));
    let _e7 = p_1;
    let _e8 = p_1;
    let _e9 = p_1;
    p_1 = (_e7 + vec2(dot(_e8, (_e9.yx + vec2(33.33f)))));
    let _e18 = p_1.x;
    let _e20 = p_1.y;
    let _e23 = p_1.x;
    return fract(((_e18 + _e20) * _e23));
}

fn paper_tooth(mm_pos: vec2<f32>, strength: f32, seed_offset: vec2<f32>) -> f32 {
    let _e7 = rm_paper_hash((floor((mm_pos * 18f)) + seed_offset));
    let fine = (_e7 - 0.5f);
    let fiber_a = ((sin((((mm_pos.x * 6.2f) + (mm_pos.y * 1.3f)) + seed_offset.x)) * 0.5f) + 0.5f);
    let fiber_b = ((sin((((mm_pos.y * 8.1f) - (mm_pos.x * 0.9f)) + seed_offset.y)) * 0.5f) + 0.5f);
    let tooth = ((fine * 0.12f) + (((fiber_a * fiber_b) - 0.25f) * 0.08f));
    return clamp((1f + (tooth * strength)), 0.82f, 1.12f);
}

fn blend_multiply(base_col: vec3<f32>, top_col: vec3<f32>, coverage: f32) -> vec3<f32> {
    let overprint = (base_col * top_col);
    return mix(base_col, overprint, clamp(coverage, 0f, 1f));
}

fn blend_screen(base_col_1: vec3<f32>, top_col_1: vec3<f32>, coverage_1: f32) -> vec3<f32> {
    let scr = (vec3(1f) - ((vec3(1f) - base_col_1) * (vec3(1f) - top_col_1)));
    return mix(base_col_1, scr, clamp(coverage_1, 0f, 1f));
}

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let _e3 = frame.resolution;
    let px = (uv * _e3);
    let _e8 = frame.mm_per_px;
    let _e11 = frame.mm_per_px;
    let mm_scale = select(0.0846667f, _e8, (_e11 > 0f));
    let mm_pos_1 = (px * mm_scale);
    let _e18 = frame.ambient_secs;
    let _e21 = params.drift;
    let _e26 = frame.calm;
    let motion = select((_e18 * _e21), 0f, (_e26 > 0.5f));
    let _e32 = params.density;
    let _e41 = params.seed;
    let grid_uv = (((uv * _e32) + vec2<f32>(0f, (motion * 0.4f))) + (_e41.xy * 13f));
    let cell = floor(grid_uv);
    let local = fract(grid_uv);
    let _e50 = params.seed;
    let _e55 = hash22_((cell + (_e50.zw * 31f)));
    let _e58 = params.radius;
    let _e63 = hash21_((cell + vec2<f32>(7.3f, 19.1f)));
    let speck_r = min((_e58 * (0.45f + (0.85f * _e63))), 0.44f);
    let margin = (speck_r + 0.04f);
    let center = (vec2(margin) + (_e55 * max(0f, (1f - (2f * margin)))));
    let d = length((local - center));
    let _e87 = frame.resolution.x;
    let _e90 = params.density;
    let aa = (1.5f / max((_e87 / max(_e90, 1f)), 1f));
    let cov = (1f - smoothstep((speck_r - aa), (speck_r + aa), d));
    let _e107 = hash21_((cell + vec2<f32>(41.7f, 3.1f)));
    let is_accent = (_e107 > 0.78f);
    let _e112 = params.ink;
    let _e116 = params.accent;
    let chosen_ink = select(_e112.xyz, _e116.xyz, is_accent);
    let _e121 = params.tooth;
    let _e124 = params.seed;
    let _e128 = paper_tooth(mm_pos_1, _e121, (_e124.xy * 50f));
    let _e131 = params.paper;
    let paper_col = (_e131.xyz * _e128);
    let _e136 = blend_multiply(paper_col, chosen_ink, (cov * 0.92f));
    return vec4<f32>(_e136, 1f);
}

@vertex 
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;

    let x = ((f32((i32(vid) & 1i)) * 4f) - 1f);
    let y = ((f32(((i32(vid) >> 1u) & 1i)) * 4f) - 1f);
    out.pos = vec4<f32>(x, y, 0f, 1f);
    out.uv = vec2<f32>(((x * 0.5f) + 0.5f), (0.5f - (y * 0.5f)));
    let _e34 = out;
    return _e34;
}

@fragment 
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let _e2 = shade(in.uv);
    return _e2;
}
