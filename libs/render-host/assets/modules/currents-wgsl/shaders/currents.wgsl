// Currents: flow lines on a tilted plane, parted by a chrome ball and stirred into a wake behind it,
// with one hot stream through the middle. Study after the Tame Impala Currents cover (art by Robert
// Beatty).
//
// A dotwork-shader kernel: `frame`, `params` (one field per skin param), `lt_grad` and the entry points
// come from the compiler. `uv` is (0, 0) at the top left; `lt_grad` gives screen derivatives with y
// growing up the picture on every target. Uses lt::hash (hash_12) and lt::noise (noise_value2,
// noise_gradient2, noise_fbm2).

const CURRENTS_PI: f32 = 3.14159265;
const CURRENTS_EYE: vec3<f32> = vec3<f32>(0.0, 1.0, 0.0);

// The camera ray through a point of the picture: tilted down by `tilt`, `fov` wide.
fn curr_ray_through(uv: vec2<f32>) -> vec3<f32> {
    let t = radians(params.tilt);
    let forward = vec3<f32>(0.0, -sin(t), cos(t));
    let up = vec3<f32>(0.0, cos(t), sin(t));
    let k = tan(radians(params.fov) * 0.5);
    let aspect = frame.resolution.x / max(frame.resolution.y, 1.0);
    let s = vec2<f32>((uv.x - 0.5) * 2.0 * aspect, (0.5 - uv.y) * 2.0);
    return normalize(forward + k * (s.x * vec3<f32>(1.0, 0.0, 0.0) + s.y * up));
}

// Where a ray meets the water plane (y = 0), as plane coordinates (x, z).
fn curr_on_plane(origin: vec3<f32>, dir: vec3<f32>) -> vec2<f32> {
    let denom = select(dir.y, -0.0001, abs(dir.y) < 0.0001);
    let hit = origin + dir * (-origin.y / denom);
    return vec2<f32>(hit.x, hit.z);
}

// The stream function at a plane point: x is psi (lines are its level sets), y how far along the flow.
// Potential flow around the ball, a wake folded by noise behind it, bends and islands.
fn curr_stream_at(p: vec2<f32>, ball: vec2<f32>, drift_t: f32) -> vec2<f32> {
    let a = radians(params.flow);
    let f = vec2<f32>(sin(a), -cos(a));
    let n = vec2<f32>(-f.y, f.x);
    let q = p - ball;
    var along = dot(q, f);
    var across = dot(q, n);
    let rb = max(params.pool * params.ballSize, 0.001);
    let behind = smoothstep(-0.12, 0.5, along + 0.12 * abs(across) + params.reach);
    let envelope = behind * (smoothstep(0.9, 1.7, length(q) / rb) * 0.9 + 0.1);

    let w = vec2<f32>(along * 0.62 - drift_t, across) * params.swirl + params.seed.zw * 91.0;
    let warp = vec2<f32>(noise_fbm2(w * 0.8 + vec2<f32>(11.3), 3), noise_fbm2(w * 0.8 - vec2<f32>(7.9), 3));
    let w2 = w + params.fold * 2.2 * warp;
    let push = vec2<f32>(noise_fbm2(w2 + vec2<f32>(3.1), 4), noise_fbm2(w2 - vec2<f32>(5.7), 4));
    let amount = params.wake * params.stir * envelope;
    along += amount * 1.6 * push.x;
    across += amount * 2.2 * push.y;

    let r2 = along * along + across * across;
    var psi = across * (1.0 - rb * rb / max(r2, rb * rb));
    let s0 = params.seed.xy * 37.0;
    psi += params.bend * 0.5 * (noise_gradient2(q * 0.9 + s0) + 0.5 * noise_gradient2(q * 2.1 - s0));
    psi += amount * params.islands * noise_gradient2(w2 * 1.3 + vec2<f32>(9.0));
    return vec2<f32>(psi, dot(q, f));
}

// The hot stream's colour, far to near.
fn curr_hot_color(along: f32) -> vec3<f32> {
    let c = mix(params.hot1.xyz, params.hot2.xyz, smoothstep(-0.55, -0.02, along));
    return mix(c, params.hot3.xyz, smoothstep(0.08, 0.42, along));
}

// The plane's colour: embossed lines across psi, lit from the upper left. `g` is psi's screen
// gradient direction (y up), `aa` the line spacing in pixels' worth of psi, `aa_psi` psi per pixel.
fn curr_plane_color(pa: vec2<f32>, aa: f32, g: vec2<f32>, aa_psi: f32, depth: f32) -> vec3<f32> {
    let psi = pa.x;
    let c = psi * params.lines;
    let f = fract(c);
    let u = clamp(f / max(params.duty, 0.01), 0.0, 1.0);
    var mask = smoothstep(0.0, max(aa, 0.0001), f) - smoothstep(params.duty, params.duty + max(aa, 0.0001), f);
    mask = mix(mask, params.duty, smoothstep(0.45, 1.1, aa));

    let light = normalize(vec2<f32>(-0.55, 0.83));
    let facing = cos(CURRENTS_PI * u) * dot(-g, light);
    let sharp = 1.0 - smoothstep(0.3, 0.9, aa);
    let body = mix(params.far.xyz, params.ink.xyz, smoothstep(3.1, 1.7, depth));
    let tone = 0.62 + 0.38 * params.relief * facing * sharp;
    var line = mix(params.deep.xyz * 0.6, body * 0.93, smoothstep(0.02, 0.56, tone));
    let rim_light = smoothstep(0.74, 0.96, tone) * sin(CURRENTS_PI * u);
    line = mix(line, mix(body, vec3<f32>(1.0, 0.95, 1.0), 0.45), params.gloss * 1.4 * rim_light);
    line *= 0.88 + 0.12 * sin(CURRENTS_PI * u);
    var col = mix(params.gap.xyz, line, mask);

    let st = params.stream;
    let band = 1.0 - smoothstep(st - aa_psi, st + aa_psi, abs(psi));
    let rim = smoothstep(st * 0.55, max(st, 0.00001), abs(psi));
    let hot = curr_hot_color(pa.y) * (1.0 - 0.28 * rim);
    let edge = smoothstep(st, st + 2.0 * aa_psi, abs(psi))
        * (1.0 - smoothstep(st + 2.0 * aa_psi, st + 5.0 * aa_psi, abs(psi)));
    let has_stream = step(0.0001, st);
    col = mix(col, params.gap.xyz, edge * 0.8 * has_stream);
    col = mix(col, hot, band * has_stream);
    return col;
}

fn shade(uv: vec2<f32>) -> vec4<f32> {
    let px = uv * frame.resolution;
    let drift_t = frame.ambient_secs * params.speed * (1.0 - frame.calm);
    let ray = curr_ray_through(uv);
    let ball = curr_on_plane(CURRENTS_EYE, curr_ray_through(vec2<f32>(params.ballX, params.ballY)));
    let center = vec3<f32>(ball.x, params.ballSize, ball.y);
    let ground = curr_on_plane(CURRENTS_EYE, ray);
    let depth = length(vec3<f32>(ground.x, 0.0, ground.y) - CURRENTS_EYE);

    let pa = curr_stream_at(ground, ball, drift_t);
    let grad = lt_grad(pa.x);
    let aa_psi = max(length(grad), 0.000001);
    let g = grad / aa_psi;
    var col = curr_plane_color(pa, aa_psi * params.lines, g, aa_psi, depth);

    // The ball's shadow, the dusk in the top right corner, and the far tint.
    let sun = normalize(vec3<f32>(-0.45, 0.8, 0.42));
    let to_center = center - vec3<f32>(ground.x, 0.0, ground.y);
    let tc = max(dot(to_center, sun), 0.0);
    let miss = length(to_center - sun * tc);
    col *= mix(0.45, 1.0, smoothstep(params.ballSize * 0.5, params.ballSize * 1.15, miss));
    let corner = length((uv - vec2<f32>(1.02, -0.04)) * vec2<f32>(0.85, 1.25));
    let night = smoothstep(0.78, 0.12, corner);
    col *= mix(1.0, 0.04, params.dusk * night);
    col = mix(col, col * params.far.xyz * 1.6, 0.35 * params.dusk * smoothstep(1.4, 2.8, depth));

    // The chrome ball: the plane reflected below its horizon, the sky above, lamps and a fresnel rim.
    let oc = CURRENTS_EYE - center;
    let b = dot(oc, ray);
    let disc = b * b - (dot(oc, oc) - params.ballSize * params.ballSize);
    let fw_disc = max(fwidth(disc), 0.000001);
    if (disc > 0.0) {
        let t = -b - sqrt(disc);
        let hit = CURRENTS_EYE + ray * t;
        let n = (hit - center) / max(params.ballSize, 0.001);
        let r = reflect(ray, n);
        var env = vec3<f32>(0.0);
        if (r.y < -0.02) {
            let seen = curr_on_plane(hit, r);
            // The reflected plane has no screen gradient: a fixed one, up and to the right.
            let mirrored = curr_plane_color(curr_stream_at(seen, ball, drift_t), 0.42, vec2<f32>(0.7, -0.7), 0.004, 1.2);
            let lum = dot(mirrored, vec3<f32>(0.3, 0.55, 0.15));
            let away = smoothstep(2.0, 9.0, length(seen - ball) / max(params.ballSize, 0.001));
            env = mix(mix(vec3<f32>(lum), mirrored, 0.5) * 0.5, params.chrome.xyz * 0.62, away);
        } else {
            let h = smoothstep(-0.02, 0.95, r.y);
            env = params.chrome.xyz * mix(0.12, 0.95, pow(max(h, 0.0), 0.8));
            env *= 0.8 + 0.2 * smoothstep(-0.3, 0.6, r.x);
        }
        let lamp_at = normalize(vec3<f32>(-0.42, 0.84, -0.34));
        let halo = smoothstep(0.55, 0.98, dot(r, lamp_at));
        let lamp_a = smoothstep(0.93, 0.99, dot(r, lamp_at));
        let lamp_b = smoothstep(0.965, 0.995, dot(r, normalize(vec3<f32>(0.16, 0.93, -0.33))));
        env += vec3<f32>(1.0) * (0.42 * halo * halo + 0.6 * lamp_a + 0.55 * lamp_b);

        let tl = radians(params.tilt);
        let cam_up = vec3<f32>(0.0, cos(tl), sin(tl));
        let nv = vec2<f32>(n.x, dot(n, cam_up));
        let lam = dot(nv, normalize(vec2<f32>(-0.38, 0.92)));
        var paint = params.chrome.xyz * mix(0.02, 1.0, smoothstep(-0.7, 0.55, lam));
        paint += params.chrome.xyz * 0.35 * smoothstep(0.8, 0.99, length(nv))
            * smoothstep(0.2, 0.9, dot(nv, normalize(vec2<f32>(0.75, -0.66))));
        env = mix(env, paint + vec3<f32>(1.0) * (0.22 * halo * halo + 0.6 * lamp_a + 0.55 * lamp_b), 0.6);
        let fres = pow(1.0 - max(dot(n, -ray), 0.0), 3.0);
        env = mix(env, params.chrome.xyz * 0.75, fres * 0.55);
        env *= 1.0 + (hash_12(px + params.seed.xy * 500.0) - 0.5) * 0.22;
        let cover = smoothstep(0.0, 2.0 * fw_disc, disc);
        col = mix(col, env, cover);
    }

    // Grain: fine hash, mottling and a coarser stipple.
    let gr = hash_12(px + vec2<f32>(17.0) + params.seed.zw * 300.0) - 0.5;
    let mottled = noise_value2(px * 0.35 + params.seed.xy * 50.0) - 0.5;
    let stipple = hash_12(floor(px * 0.75) + params.seed.xy * 211.0) - 0.5;
    col *= 1.0 + params.grain * (0.22 * gr + 0.16 * mottled + 0.3 * stipple);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
