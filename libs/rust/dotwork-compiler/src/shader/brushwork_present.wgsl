// Canonical single-source Brushwork present pass (`portable-gpu/v1`).
// Composites the linear `rgba16float` premultiplied brushstroke buffer cleanly over `ground_rgb`.

struct FrameUniforms {
    resolution: vec2<f32>,
    time: f32,
    dt: f32,
};

struct BrushworkParams {
    ground_rgb: vec3<f32>,
    darker: f32,
    smaller: f32,
    dark_from: f32,
    dark_over: f32,
    glow: f32,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> params: BrushworkParams;
@group(0) @binding(2) var strokes_tex: texture_2d<f32>;
@group(0) @binding(3) var strokes_sampler: sampler;

struct PresentOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> PresentOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    var out: PresentOut;
    out.clip_pos = vec4<f32>(positions[vid], 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

@fragment
fn fs_main(in: PresentOut) -> @location(0) vec4<f32> {
    let acc = textureSample(strokes_tex, strokes_sampler, in.uv);
    let out_rgb = clamp(params.ground_rgb * (1.0 - acc.a) + acc.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(out_rgb, 1.0);
}
