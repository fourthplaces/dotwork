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
    float outline;
    float posterize;
    float cornerRadius;
    float tooth;
    float useMask;
    float _pad0_;
    float _pad1_;
    float _pad2_;
    vec4 seed;
};
struct VsOut {
    vec4 pos;
    vec2 uv;
};
uniform FrameUniforms_block_0Fragment { FrameUniforms _group_0_binding_0_fs; };

uniform Params_block_1Fragment { Params _group_0_binding_1_fs; };

uniform highp sampler2D _group_0_binding_2_fs;

uniform highp sampler2D _group_0_binding_4_fs;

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

float rm_noise_hash(vec2 p_in_2) {
    vec2 p_1 = vec2(0.0);
    p_1 = fract((p_in_2 * vec2(127.1, 311.7)));
    vec2 _e7 = p_1;
    vec2 _e8 = p_1;
    vec2 _e9 = p_1;
    p_1 = (_e7 + vec2(dot(_e8, (_e9 + vec2(19.19)))));
    float _e17 = p_1.x;
    float _e19 = p_1.y;
    return fract((_e17 * _e19));
}

float vnoise(vec2 p_2) {
    vec2 i_1 = floor(p_2);
    vec2 f = fract(p_2);
    vec2 u = ((f * f) * (vec2(3.0) - (2.0 * f)));
    float _e10 = rm_noise_hash(i_1);
    float _e15 = rm_noise_hash((i_1 + vec2(1.0, 0.0)));
    float _e20 = rm_noise_hash((i_1 + vec2(0.0, 1.0)));
    float _e25 = rm_noise_hash((i_1 + vec2(1.0, 1.0)));
    return mix(mix(_e10, _e15, u.x), mix(_e20, _e25, u.x), u.y);
}

float fbm(vec2 p_in_3) {
    vec2 p_3 = vec2(0.0);
    float val = 0.0;
    float amp = 0.5;
    int i = 0;
    p_3 = p_in_3;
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
            vec2 _e13 = p_3;
            float _e14 = vnoise(_e13);
            val = (_e11 + (_e12 * _e14));
            vec2 _e17 = p_3;
            p_3 = ((_e17 * 2.03) + vec2(17.1, 31.7));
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

float rm_paper_hash(vec2 p_in_4) {
    vec2 p_4 = vec2(0.0);
    p_4 = fract((p_in_4 * vec2(0.1031, 0.103)));
    vec2 _e7 = p_4;
    vec2 _e8 = p_4;
    vec2 _e9 = p_4;
    p_4 = (_e7 + vec2(dot(_e8, (_e9.yx + vec2(33.33)))));
    float _e18 = p_4.x;
    float _e20 = p_4.y;
    float _e23 = p_4.x;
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

float sd_rounded_box(vec2 p_5, vec2 b, float r) {
    vec2 q = ((abs(p_5) - b) + vec2(r, r));
    return ((min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0, 0.0)))) - r);
}

float sample_luma(vec2 uv) {
    vec4 _e8 = texture(_group_0_binding_2_fs, vec2(clamp(uv, vec2(0.0), vec2(1.0))));
    vec3 s = _e8.xyz;
    vec3 _e10 = srgb_to_linear(s);
    float _e11 = luma(_e10);
    return _e11;
}

vec4 shade(vec2 uv_1) {
    vec3 badge_col = vec3(0.0);
    vec2 _e3 = _group_0_binding_0_fs.resolution;
    vec2 px = (uv_1 * _e3);
    vec2 _e10 = _group_0_binding_0_fs.resolution;
    vec2 texel = (vec2(1.0, 1.0) / max(_e10, vec2(1.0, 1.0)));
    vec2 p_norm = (uv_1 - vec2(0.5, 0.5));
    float _e25 = _group_0_binding_1_fs.cornerRadius;
    float _e29 = sd_rounded_box(p_norm, vec2(0.44, 0.44), clamp(_e25, 0.0, 0.43));
    float aa = (max(texel.x, texel.y) * 1.5);
    float in_badge = (1.0 - smoothstep(-(aa), aa, _e29));
    float border_ring = ((1.0 - smoothstep(-(aa), aa, (abs((_e29 + 0.006)) - 0.006))) * in_badge);
    vec2 inner_uv = clamp(((uv_1 - vec2(0.08, 0.08)) / vec2(0.84)), vec2(0.0), vec2(1.0));
    vec4 _e63 = texture(_group_0_binding_2_fs, vec2(inner_uv));
    vec3 src = _e63.xyz;
    vec4 _e67 = texture(_group_0_binding_4_fs, vec2(inner_uv));
    float mask_raw = _e67.x;
    float _e75 = _group_0_binding_1_fs.useMask;
    float fg = ((_e75 > 0.5) ? smoothstep(0.15, 0.85, mask_raw) : 1.0);
    float _e81 = _group_0_binding_1_fs.outline;
    vec2 step_uv = (texel * (1.2 + (_e81 * 0.9)));
    float _e93 = sample_luma((inner_uv + vec2(-(step_uv.x), -(step_uv.y))));
    float _e99 = sample_luma((inner_uv + vec2(0.0, -(step_uv.y))));
    float _e105 = sample_luma((inner_uv + vec2(step_uv.x, -(step_uv.y))));
    float _e111 = sample_luma((inner_uv + vec2(-(step_uv.x), 0.0)));
    float _e116 = sample_luma((inner_uv + vec2(step_uv.x, 0.0)));
    float _e122 = sample_luma((inner_uv + vec2(-(step_uv.x), step_uv.y)));
    float _e127 = sample_luma((inner_uv + vec2(0.0, step_uv.y)));
    float _e132 = sample_luma((inner_uv + vec2(step_uv.x, step_uv.y)));
    float gx = (((((-(_e93) - (2.0 * _e111)) - _e122) + _e105) + (2.0 * _e116)) + _e132);
    float gy = (((((-(_e93) - (2.0 * _e99)) - _e105) + _e122) + (2.0 * _e127)) + _e132);
    float _e159 = _group_0_binding_1_fs.outline;
    float edge = (smoothstep(0.18, 0.62, (length(vec2(gx, gy)) * _e159)) * fg);
    vec3 _e163 = srgb_to_linear(src);
    float _e164 = luma(_e163);
    float _e168 = _group_0_binding_1_fs.posterize;
    float steps = max(2.0, floor((_e168 + 0.5)));
    float q_tone = (floor((clamp((1.0 - _e164), 0.0, 0.999) * steps)) / (steps - 1.0));
    float sat = (max(src.x, max(src.y, src.z)) - min(src.x, min(src.y, src.z)));
    float warm = clamp((((src.x - src.z) * 0.9) + 0.35), 0.0, 1.0);
    float accent_mix = (smoothstep(0.22, 0.65, (sat * (0.45 + warm))) * fg);
    vec4 _e215 = _group_0_binding_1_fs.seed;
    float _e220 = vnoise(((px * 0.14) + (_e215.xy * 211.0)));
    float _e227 = _group_0_binding_1_fs.tooth;
    float grain = (((_e220 - 0.5) * 0.06) * _e227);
    vec4 _e231 = _group_0_binding_1_fs.paper;
    vec3 ground = clamp((_e231.xyz + vec3(grain)), vec3(0.0), vec3(1.0));
    vec4 _e242 = _group_0_binding_1_fs.ink;
    vec4 _e246 = _group_0_binding_1_fs.accent;
    vec3 fill_col = mix(_e242.xyz, _e246.xyz, accent_mix);
    badge_col = mix(ground, fill_col, clamp(((q_tone * 0.85) * fg), 0.0, 1.0));
    vec3 _e257 = badge_col;
    vec4 _e260 = _group_0_binding_1_fs.ink;
    badge_col = mix(_e257, _e260.xyz, clamp((edge * 0.92), 0.0, 1.0));
    vec3 _e268 = badge_col;
    vec4 _e271 = _group_0_binding_1_fs.ink;
    badge_col = mix(_e268, _e271.xyz, (border_ring * 0.82));
    vec4 _e278 = _group_0_binding_1_fs.paper;
    vec3 outer = mix(_e278.xyz, vec3(0.88, 0.86, 0.82), 0.35);
    vec3 _e286 = badge_col;
    vec3 final_col = mix(outer, _e286, in_badge);
    return vec4(clamp(final_col, vec3(0.0), vec3(1.0)), 1.0);
}

void main() {
    VsOut in_ = VsOut(gl_FragCoord, _vs2fs_location0);
    vec4 _e2 = shade(in_.uv);
    _fs2p_location0 = _e2;
    return;
}

