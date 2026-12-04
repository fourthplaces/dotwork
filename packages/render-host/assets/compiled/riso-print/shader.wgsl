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
    inkPrimary: vec4<f32>,
    inkSecondary: vec4<f32>,
    screenCell: f32,
    dotGain: f32,
    misregister: f32,
    tooth: f32,
    contrast: f32,
    invertSource: f32,
    useMask: f32,
    _pad0_: f32,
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

fn rm_noise_hash(p_in: vec2<f32>) -> f32 {
    var p: vec2<f32>;

    p = fract((p_in * vec2<f32>(127.1f, 311.7f)));
    let _e7 = p;
    let _e8 = p;
    let _e9 = p;
    p = (_e7 + vec2(dot(_e8, (_e9 + vec2(19.19f)))));
    let _e17 = p.x;
    let _e19 = p.y;
    return fract((_e17 * _e19));
}

fn vnoise(p_1: vec2<f32>) -> f32 {
    let i_1 = floor(p_1);
    let f = fract(p_1);
    let u = ((f * f) * (vec2(3f) - (2f * f)));
    let _e10 = rm_noise_hash(i_1);
    let _e15 = rm_noise_hash((i_1 + vec2<f32>(1f, 0f)));
    let _e20 = rm_noise_hash((i_1 + vec2<f32>(0f, 1f)));
    let _e25 = rm_noise_hash((i_1 + vec2<f32>(1f, 1f)));
    return mix(mix(_e10, _e15, u.x), mix(_e20, _e25, u.x), u.y);
}

fn fbm(p_in_1: vec2<f32>) -> f32 {
    var p_2: vec2<f32>;
    var val: f32 = 0f;
    var amp: f32 = 0.5f;
    var i: i32 = 0i;

    p_2 = p_in_1;
    loop {
        let _e8 = i;
        if (_e8 < 4i) {
        } else {
            break;
        }
        {
            let _e11 = val;
            let _e12 = amp;
            let _e13 = p_2;
            let _e14 = vnoise(_e13);
            val = (_e11 + (_e12 * _e14));
            let _e17 = p_2;
            p_2 = ((_e17 * 2.03f) + vec2<f32>(17.1f, 31.7f));
            let _e24 = amp;
            amp = (_e24 * 0.5f);
        }
        continuing {
            let _e27 = i;
            i = (_e27 + 1i);
        }
    }
    let _e30 = val;
    return _e30;
}

fn luma(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126f, 0.7152f, 0.0722f));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3(0f)), vec3(2.2f));
}

fn linear_to_srgb(c_1: vec3<f32>) -> vec3<f32> {
    return pow(max(c_1, vec3(0f)), vec3(0.45454547f));
}

fn halftone_dot(px: vec2<f32>, angle_rad: f32, cell_px: f32, density: f32, dot_gain: f32) -> f32 {
    let ca = cos(angle_rad);
    let sa = sin(angle_rad);
    let rot = vec2<f32>(((ca * px.x) - (sa * px.y)), ((sa * px.x) + (ca * px.y)));
    let cell = max(cell_px, 1f);
    let local = (fract((rot / vec2(cell))) - vec2(0.5f));
    let dist = length(local);
    let r = clamp((sqrt(clamp(density, 0f, 1f)) * (0.58f + (dot_gain * 0.35f))), 0f, 0.78f);
    let aa = (1.2f / cell);
    return (1f - smoothstep((r - aa), (r + aa), dist));
}

fn rm_paper_hash(p_in_2: vec2<f32>) -> f32 {
    var p_3: vec2<f32>;

    p_3 = fract((p_in_2 * vec2<f32>(0.1031f, 0.103f)));
    let _e7 = p_3;
    let _e8 = p_3;
    let _e9 = p_3;
    p_3 = (_e7 + vec2(dot(_e8, (_e9.yx + vec2(33.33f)))));
    let _e18 = p_3.x;
    let _e20 = p_3.y;
    let _e23 = p_3.x;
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
    var tone_a: f32;
    var tone_b: f32;
    var col: vec3<f32>;

    let _e3 = frame.resolution;
    let px_1 = (uv * _e3);
    let _e8 = frame.mm_per_px;
    let _e11 = frame.mm_per_px;
    let mm_scale = select(0.0846667f, _e8, (_e11 > 0f));
    let mm_pos_1 = (px_1 * mm_scale);
    let p_4 = ((uv - vec2(0.5f)) * 2.2f);
    let radial = (1f - smoothstep(0.15f, 0.95f, length(p_4)));
    let _e31 = params.seed;
    let _e38 = frame.ambient_secs;
    let _e44 = fbm((((uv * 3.8f) + (_e31.xy * 7f)) + vec2<f32>((_e38 * 0.05f), 0f)));
    let _e52 = params.contrast;
    tone_a = clamp((((radial * 0.75f) + (_e44 * 0.45f)) * _e52), 0f, 1f);
    let _e69 = params.contrast;
    tone_b = clamp(((((1f - radial) * 0.55f) + ((1f - _e44) * 0.5f)) * _e69), 0f, 1f);
    let _e77 = params.invertSource;
    if (_e77 > 0.5f) {
        let _e80 = tone_a;
        tone_a = (1f - _e80);
        let _e83 = tone_b;
        tone_b = (1f - _e83);
    }
    let _e88 = params.misregister;
    let _e91 = params.misregister;
    let offset_b = vec2<f32>(_e88, (-(_e91) * 0.65f));
    let _e98 = params.screenCell;
    let cell_1 = max(_e98, 2f);
    let _e102 = tone_a;
    let _e105 = params.dotGain;
    let _e106 = halftone_dot(px_1, 0.261799f, cell_1, _e102, _e105);
    let _e109 = tone_b;
    let _e112 = params.dotGain;
    let _e113 = halftone_dot((px_1 + offset_b), 1.308997f, cell_1, _e109, _e112);
    let _e116 = params.tooth;
    let _e119 = params.seed;
    let _e123 = paper_tooth(mm_pos_1, _e116, (_e119.zw * 40f));
    let _e126 = params.paper;
    col = (_e126.xyz * _e123);
    let _e130 = col;
    let _e133 = params.inkPrimary;
    let _e137 = blend_multiply(_e130, _e133.xyz, (_e106 * 0.92f));
    col = _e137;
    let _e138 = col;
    let _e141 = params.inkSecondary;
    let _e145 = blend_multiply(_e138, _e141.xyz, (_e113 * 0.88f));
    col = _e145;
    let _e146 = col;
    return vec4<f32>(_e146, 1f);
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
