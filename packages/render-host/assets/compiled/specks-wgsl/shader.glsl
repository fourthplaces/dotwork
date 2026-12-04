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
    vec4 ink;
    vec4 accent;
    float density;
    float radius;
    float tooth;
    float drift;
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

float hash21_(vec2 p_in) {
    vec2 p = vec2(0.0);
    p = fract((p_in * vec2(123.34, 456.21)));
    vec2 _e7 = p;
    vec2 _e8 = p;
    vec2 _e9 = p;
    p = (_e7 + vec2(dot(_e8, (_e9 + vec2(45.32)))));
    float _e17 = p.x;
    float _e19 = p.y;
    return fract((_e17 * _e19));
}

vec2 hash22_(vec2 p_in_1) {
    vec3 p3_ = vec3(0.0);
    p3_ = fract((vec3(p_in_1.x, p_in_1.y, p_in_1.x) * vec3(0.1031, 0.103, 0.0973)));
    vec3 _e12 = p3_;
    vec3 _e13 = p3_;
    vec3 _e14 = p3_;
    p3_ = (_e12 + vec3(dot(_e13, (_e14.yzx + vec3(33.33)))));
    vec3 _e22 = p3_;
    vec3 _e24 = p3_;
    vec3 _e27 = p3_;
    return fract(((_e22.xx + _e24.yz) * _e27.zy));
}

float rm_paper_hash(vec2 p_in_2) {
    vec2 p_1 = vec2(0.0);
    p_1 = fract((p_in_2 * vec2(0.1031, 0.103)));
    vec2 _e7 = p_1;
    vec2 _e8 = p_1;
    vec2 _e9 = p_1;
    p_1 = (_e7 + vec2(dot(_e8, (_e9.yx + vec2(33.33)))));
    float _e18 = p_1.x;
    float _e20 = p_1.y;
    float _e23 = p_1.x;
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
    vec2 _e3 = _group_0_binding_0_fs.resolution;
    vec2 px = (uv * _e3);
    float _e8 = _group_0_binding_0_fs.mm_per_px;
    float _e11 = _group_0_binding_0_fs.mm_per_px;
    float mm_scale = ((_e11 > 0.0) ? _e8 : 0.0846667);
    vec2 mm_pos_1 = (px * mm_scale);
    float _e18 = _group_0_binding_0_fs.ambient_secs;
    float _e21 = _group_0_binding_1_fs.drift;
    float _e26 = _group_0_binding_0_fs.calm;
    float motion = ((_e26 > 0.5) ? 0.0 : (_e18 * _e21));
    float _e32 = _group_0_binding_1_fs.density;
    vec4 _e41 = _group_0_binding_1_fs.seed;
    vec2 grid_uv = (((uv * _e32) + vec2(0.0, (motion * 0.4))) + (_e41.xy * 13.0));
    vec2 cell = floor(grid_uv);
    vec2 local = fract(grid_uv);
    vec4 _e50 = _group_0_binding_1_fs.seed;
    vec2 _e55 = hash22_((cell + (_e50.zw * 31.0)));
    float _e58 = _group_0_binding_1_fs.radius;
    float _e63 = hash21_((cell + vec2(7.3, 19.1)));
    float speck_r = min((_e58 * (0.45 + (0.85 * _e63))), 0.44);
    float margin = (speck_r + 0.04);
    vec2 center = (vec2(margin) + (_e55 * max(0.0, (1.0 - (2.0 * margin)))));
    float d = length((local - center));
    float _e87 = _group_0_binding_0_fs.resolution.x;
    float _e90 = _group_0_binding_1_fs.density;
    float aa = (1.5 / max((_e87 / max(_e90, 1.0)), 1.0));
    float cov = (1.0 - smoothstep((speck_r - aa), (speck_r + aa), d));
    float _e107 = hash21_((cell + vec2(41.7, 3.1)));
    bool is_accent = (_e107 > 0.78);
    vec4 _e112 = _group_0_binding_1_fs.ink;
    vec4 _e116 = _group_0_binding_1_fs.accent;
    vec3 chosen_ink = (is_accent ? _e116.xyz : _e112.xyz);
    float _e121 = _group_0_binding_1_fs.tooth;
    vec4 _e124 = _group_0_binding_1_fs.seed;
    float _e128 = paper_tooth(mm_pos_1, _e121, (_e124.xy * 50.0));
    vec4 _e131 = _group_0_binding_1_fs.paper;
    vec3 paper_col = (_e131.xyz * _e128);
    vec3 _e136 = blend_multiply(paper_col, chosen_ink, (cov * 0.92));
    return vec4(_e136, 1.0);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec4 _e2 = shade(in_.uv);
    _fs2p_location0 = _e2;
    return;
}

