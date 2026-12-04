#version 300 es

precision highp float;
precision highp int;

struct FrameUniforms {
    vec2 resolution;
    float backing_scale;
    float mm_per_px;
    float ambient_secs;
    float cue_secs;
    float transition_secs;
    float calm;
};
struct Params {
    vec4 paper;
    vec4 inkPrimary;
    vec4 inkSecondary;
    float screenCell;
    float dotGain;
    float misregister;
    float tooth;
    float contrast;
    float invertSource;
    float useMask;
    float _pad0_;
    vec4 seed;
};
struct VsOut {
    vec4 pos;
    vec2 uv;
};
uniform FrameUniforms_block_0Fragment { FrameUniforms _group_0_binding_0_fs; };

uniform Params_block_1Fragment { Params _group_0_binding_1_fs; };

smooth in vec2 _vs2fs_location0;
layout(location = 0) out vec4 _fs2p_location0;

float rm_noise_hash(vec2 p_in) {
    vec2 p = vec2(0.0);
    p = fract((p_in * vec2(127.1, 311.7)));
    vec2 _e7 = p;
    vec2 _e8 = p;
    vec2 _e9 = p;
    p = (_e7 + vec2(dot(_e8, (_e9 + vec2(19.19)))));
    float _e17 = p.x;
    float _e19 = p.y;
    return fract((_e17 * _e19));
}

float vnoise(vec2 p_1) {
    vec2 i_1 = floor(p_1);
    vec2 f = fract(p_1);
    vec2 u = ((f * f) * (vec2(3.0) - (2.0 * f)));
    float _e10 = rm_noise_hash(i_1);
    float _e15 = rm_noise_hash((i_1 + vec2(1.0, 0.0)));
    float _e20 = rm_noise_hash((i_1 + vec2(0.0, 1.0)));
    float _e25 = rm_noise_hash((i_1 + vec2(1.0, 1.0)));
    return mix(mix(_e10, _e15, u.x), mix(_e20, _e25, u.x), u.y);
}

float fbm(vec2 p_in_1) {
    vec2 p_2 = vec2(0.0);
    float val = 0.0;
    float amp = 0.5;
    int i = 0;
    p_2 = p_in_1;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e27 = i;
            i = (_e27 + 1);
        }
        loop_init = false;
        int _e8 = i;
        if ((_e8 < 4)) {
        } else {
            break;
        }
        {
            float _e11 = val;
            float _e12 = amp;
            vec2 _e13 = p_2;
            float _e14 = vnoise(_e13);
            val = (_e11 + (_e12 * _e14));
            vec2 _e17 = p_2;
            p_2 = ((_e17 * 2.03) + vec2(17.1, 31.7));
            float _e24 = amp;
            amp = (_e24 * 0.5);
        }
    }
    float _e30 = val;
    return _e30;
}

float luma(vec3 rgb) {
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}

vec3 srgb_to_linear(vec3 c) {
    return pow(max(c, vec3(0.0)), vec3(2.2));
}

vec3 linear_to_srgb(vec3 c_1) {
    return pow(max(c_1, vec3(0.0)), vec3(0.45454547));
}

float halftone_dot(vec2 px, float angle_rad, float cell_px, float density, float dot_gain) {
    float ca = cos(angle_rad);
    float sa = sin(angle_rad);
    vec2 rot = vec2(((ca * px.x) - (sa * px.y)), ((sa * px.x) + (ca * px.y)));
    float cell = max(cell_px, 1.0);
    vec2 local = (fract((rot / vec2(cell))) - vec2(0.5));
    float dist = length(local);
    float r = clamp((sqrt(clamp(density, 0.0, 1.0)) * (0.58 + (dot_gain * 0.35))), 0.0, 0.78);
    float aa = (1.2 / cell);
    return (1.0 - smoothstep((r - aa), (r + aa), dist));
}

float rm_paper_hash(vec2 p_in_2) {
    vec2 p_3 = vec2(0.0);
    p_3 = fract((p_in_2 * vec2(0.1031, 0.103)));
    vec2 _e7 = p_3;
    vec2 _e8 = p_3;
    vec2 _e9 = p_3;
    p_3 = (_e7 + vec2(dot(_e8, (_e9.yx + vec2(33.33)))));
    float _e18 = p_3.x;
    float _e20 = p_3.y;
    float _e23 = p_3.x;
    return fract(((_e18 + _e20) * _e23));
}

float paper_tooth(vec2 mm_pos, float strength, vec2 seed_offset) {
    float _e7 = rm_paper_hash((floor((mm_pos * 18.0)) + seed_offset));
    float fine = (_e7 - 0.5);
    float fiber_a = ((sin((((mm_pos.x * 6.2) + (mm_pos.y * 1.3)) + seed_offset.x)) * 0.5) + 0.5);
    float fiber_b = ((sin((((mm_pos.y * 8.1) - (mm_pos.x * 0.9)) + seed_offset.y)) * 0.5) + 0.5);
    float tooth = ((fine * 0.12) + (((fiber_a * fiber_b) - 0.25) * 0.08));
    return clamp((1.0 + (tooth * strength)), 0.82, 1.12);
}

vec3 blend_multiply(vec3 base_col, vec3 top_col, float coverage) {
    vec3 overprint = (base_col * top_col);
    return mix(base_col, overprint, clamp(coverage, 0.0, 1.0));
}

vec3 blend_screen(vec3 base_col_1, vec3 top_col_1, float coverage_1) {
    vec3 scr = (vec3(1.0) - ((vec3(1.0) - base_col_1) * (vec3(1.0) - top_col_1)));
    return mix(base_col_1, scr, clamp(coverage_1, 0.0, 1.0));
}

vec4 shade(vec2 uv) {
    float tone_a = 0.0;
    float tone_b = 0.0;
    vec3 col = vec3(0.0);
    vec2 _e3 = _group_0_binding_0_fs.resolution;
    vec2 px_1 = (uv * _e3);
    float _e8 = _group_0_binding_0_fs.mm_per_px;
    float _e11 = _group_0_binding_0_fs.mm_per_px;
    float mm_scale = ((_e11 > 0.0) ? _e8 : 0.0846667);
    vec2 mm_pos_1 = (px_1 * mm_scale);
    vec2 p_4 = ((uv - vec2(0.5)) * 2.2);
    float radial = (1.0 - smoothstep(0.15, 0.95, length(p_4)));
    vec4 _e31 = _group_0_binding_1_fs.seed;
    float _e38 = _group_0_binding_0_fs.ambient_secs;
    float _e44 = fbm((((uv * 3.8) + (_e31.xy * 7.0)) + vec2((_e38 * 0.05), 0.0)));
    float _e52 = _group_0_binding_1_fs.contrast;
    tone_a = clamp((((radial * 0.75) + (_e44 * 0.45)) * _e52), 0.0, 1.0);
    float _e69 = _group_0_binding_1_fs.contrast;
    tone_b = clamp(((((1.0 - radial) * 0.55) + ((1.0 - _e44) * 0.5)) * _e69), 0.0, 1.0);
    float _e77 = _group_0_binding_1_fs.invertSource;
    if ((_e77 > 0.5)) {
        float _e80 = tone_a;
        tone_a = (1.0 - _e80);
        float _e83 = tone_b;
        tone_b = (1.0 - _e83);
    }
    float _e88 = _group_0_binding_1_fs.misregister;
    float _e91 = _group_0_binding_1_fs.misregister;
    vec2 offset_b = vec2(_e88, (-(_e91) * 0.65));
    float _e98 = _group_0_binding_1_fs.screenCell;
    float cell_1 = max(_e98, 2.0);
    float _e102 = tone_a;
    float _e105 = _group_0_binding_1_fs.dotGain;
    float _e106 = halftone_dot(px_1, 0.261799, cell_1, _e102, _e105);
    float _e109 = tone_b;
    float _e112 = _group_0_binding_1_fs.dotGain;
    float _e113 = halftone_dot((px_1 + offset_b), 1.308997, cell_1, _e109, _e112);
    float _e116 = _group_0_binding_1_fs.tooth;
    vec4 _e119 = _group_0_binding_1_fs.seed;
    float _e123 = paper_tooth(mm_pos_1, _e116, (_e119.zw * 40.0));
    vec4 _e126 = _group_0_binding_1_fs.paper;
    col = (_e126.xyz * _e123);
    vec3 _e130 = col;
    vec4 _e133 = _group_0_binding_1_fs.inkPrimary;
    vec3 _e137 = blend_multiply(_e130, _e133.xyz, (_e106 * 0.92));
    col = _e137;
    vec3 _e138 = col;
    vec4 _e141 = _group_0_binding_1_fs.inkSecondary;
    vec3 _e145 = blend_multiply(_e138, _e141.xyz, (_e113 * 0.88));
    col = _e145;
    vec3 _e146 = col;
    return vec4(_e146, 1.0);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec4 _e2 = shade(in_.uv);
    _fs2p_location0 = _e2;
    return;
}

