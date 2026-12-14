/* ============================================================
   HYBRID MULTIPLANE BACKPLATES (WebGL2, Worker-safe)

   Renders textured painted planes (sky, distant mountains, hills)
   directly into the active scene FBO before foreground 3D particle
   ribbons, synchronized to the same cosine parallax clock and
   writing analytical depth + velocity into the scene G-Buffer.

   It takes from: page.js.
   ============================================================ */

import { PAGE, EYE } from './page.js';

const BACKPLATE_VS = `#version 300 es
  precision highp float;
  uniform vec2 uCenter;
  uniform vec2 uHalfSize;
  uniform vec2 uUvOffset;
  out vec2 vUv;
  void main() {
    vec2 corners[4] = vec2[4](
      vec2(-1.0, -1.0),
      vec2( 1.0, -1.0),
      vec2(-1.0,  1.0),
      vec2( 1.0,  1.0)
    );
    vec2 c = corners[gl_VertexID];
    gl_Position = vec4(uCenter + c * uHalfSize, 0.0, 1.0);
    vUv = vec2(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) + uUvOffset;
  }`;

const BACKPLATE_FS = `#version 300 es
  precision highp float;
  uniform sampler2D uTex;
  uniform float uOpacity;
  uniform float uDim;
  uniform float uVivid;
  uniform vec3 uGround;
  uniform vec3 uGbuf;
  uniform vec3 uSway;
  uniform float uTime;
  uniform float uWrap;
  in vec2 vUv;
  layout(location = 0) out vec4 outColor;
  layout(location = 1) out vec4 outData;
  void main() {
    vec2 uv = vUv;
    float swayAmp = uSway.x;
    if (swayAmp > 0.0001) {
      float anchorY = max(uSway.z, 0.05);
      // 0.0 at/below ground anchor (roots/boots stay planted), smoothly rising toward canopy/top
      float bend = pow(clamp((anchorY - uv.y) / anchorY, 0.0, 1.0), 1.65);
      float freq = max(uSway.y, 0.1);
      float primary = sin(uTime * freq + uv.y * 2.2);
      float rustle = sin(uTime * freq * 1.9 + uv.x * 5.2 + uv.y * 3.6);
      float dx = bend * swayAmp * (primary * 0.68 + rustle * 0.32);
      float dy = bend * swayAmp * 0.18 * cos(uTime * freq * 0.85 + uv.x * 2.5);
      uv.x -= dx;
      uv.y -= dy;
      if (uWrap < 0.5 && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) {
        discard;
      }
    }
    vec4 tex = texture(uTex, uv);
    float a = tex.a * uOpacity;
    if (a < 0.004) discard;
    float lum = dot(tex.rgb, vec3(0.299, 0.587, 0.114));
    vec3 rgb = mix(vec3(lum), tex.rgb, uVivid);
    rgb = mix(uGround, clamp(rgb, 0.0, 1.0), uDim);
    outColor = vec4(rgb, a);
    outData = vec4(uGbuf, a);
  }`;

export function createBackplatePass(gl, { makeShader }) {
  let prog = null;
  let vao = null;
  let list = [];
  let stateMap = null;

  const ensureProg = () => {
    if (prog) return prog;
    const program = gl.createProgram();
    const vs = makeShader(gl.VERTEX_SHADER, BACKPLATE_VS);
    const fs = makeShader(gl.FRAGMENT_SHADER, BACKPLATE_FS);
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(program));
    }
    vao = gl.createVertexArray();
    prog = {
      program,
      uCenter: gl.getUniformLocation(program, 'uCenter'),
      uHalfSize: gl.getUniformLocation(program, 'uHalfSize'),
      uUvOffset: gl.getUniformLocation(program, 'uUvOffset'),
      uTex: gl.getUniformLocation(program, 'uTex'),
      uOpacity: gl.getUniformLocation(program, 'uOpacity'),
      uDim: gl.getUniformLocation(program, 'uDim'),
      uVivid: gl.getUniformLocation(program, 'uVivid'),
      uGround: gl.getUniformLocation(program, 'uGround'),
      uGbuf: gl.getUniformLocation(program, 'uGbuf'),
      uSway: gl.getUniformLocation(program, 'uSway'),
      uTime: gl.getUniformLocation(program, 'uTime'),
      uWrap: gl.getUniformLocation(program, 'uWrap'),
    };
    return prog;
  };

  const clear = () => {
    for (const bp of list) {
      if (bp.tex) gl.deleteTexture(bp.tex);
    }
    list = [];
  };

  const set = (items) => {
    clear();
    if (!Array.isArray(items) || items.length === 0) return;
    const sorted = [...items].sort((a, b) => (b.depth ?? 0) - (a.depth ?? 0));
    for (const item of sorted) {
      if (!item || !item.pixels || !(item.width > 0) || !(item.height > 0)) continue;
      const tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA,
        item.width,
        item.height,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        item.pixels
      );
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, item.wrap ? gl.REPEAT : gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      list.push({
        id: String(item.id || 'backplate'),
        tex,
        width: item.width,
        height: item.height,
        depth: typeof item.depth === 'number' ? item.depth : 0.4,
        size: typeof item.size === 'number' ? item.size : 1.12,
        parallax: Array.isArray(item.parallax) && item.parallax.length >= 2 ? item.parallax : [0, 0],
        parallaxDuration:
          typeof item.parallaxDuration === 'number' && item.parallaxDuration > 0 ? item.parallaxDuration : 15,
        drift: Array.isArray(item.drift) && item.drift.length >= 2 ? item.drift : [0, 0],
        sway:
          Array.isArray(item.sway) && item.sway.length >= 3
            ? [Number(item.sway[0]) || 0, Number(item.sway[1]) || 1.4, Number(item.sway[2]) || 0.9]
            : [0, 0, 1.0],
        pulse:
          Array.isArray(item.pulse) && item.pulse.length >= 3
            ? [Number(item.pulse[0]) || 0, Number(item.pulse[1]) || 1, Math.max(0.2, Number(item.pulse[2]) || 6)]
            : null,
        wrap: Boolean(item.wrap),
        opacity: typeof item.opacity === 'number' ? item.opacity : 1,
        visible: item.visible !== false,
      });
    }
  };

  const setState = (next) => {
    stateMap = next && typeof next === 'object' ? next : null;
  };

  const hasAny = () => list.length > 0;

  const draw = ({ drawW, drawH, drawUnit, ground, vivid, clockSeconds, activeSurface }) => {
    if (list.length === 0) return;
    const bpProg = ensureProg();
    const maskAux = Boolean(activeSurface && !activeSurface.writeBackplateAux);
    if (maskAux) gl.drawBuffers([gl.COLOR_ATTACHMENT0]);

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(bpProg.program);
    gl.bindVertexArray(vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1i(bpProg.uTex, 0);
    gl.uniform3f(bpProg.uGround, ground[0], ground[1], ground[2]);
    gl.uniform1f(bpProg.uVivid, Math.max(0.2, Math.min(2.0, vivid)));

    const halfWpx = Math.max(1, drawW * 0.5);
    const halfHpx = Math.max(1, drawH * 0.5);
    for (const bp of list) {
      const ov = stateMap && stateMap[bp.id];
      const vis = ov && typeof ov.visible === 'boolean' ? ov.visible : bp.visible;
      if (!vis) continue;
      const dim = ov && typeof ov.dim === 'number' ? ov.dim : 1;
      let op = ov && typeof ov.opacity === 'number' ? ov.opacity : bp.opacity;
      if (bp.pulse) {
        const [pMin, pMax, pPeriod] = bp.pulse;
        // Smooth cozy lamp dwell: stays clearly ON and clearly OFF with a warm transition
        const wave = Math.sin((Math.PI * 2 * clockSeconds) / pPeriod);
        const shaped = Math.max(0, Math.min(1, wave * 1.45 + 0.5));
        const smooth = shaped * shaped * (3 - 2 * shaped);
        op *= pMin + (pMax - pMin) * smooth;
      }
      if (op <= 0.004) continue;

      // Match rgbaImageToPainting fit (1280x960 canvas) + perspective compensation so distant planes align 1:1
      const fitScale = Math.min((1280 * 0.94) / bp.width, (960 * 0.88) / bp.height);
      const fracW = (bp.width * fitScale) / 1280;
      const fracH = (bp.height * fitScale) / 1280;
      const zWorld = bp.depth * PAGE.wide;
      const persp = EYE / Math.max(0.4, EYE + zWorld);
      const compScale = bp.depth > 0 ? (EYE + zWorld) / EYE : 1;
      const baseSize =
        ov && typeof ov.size === 'number' && Number.isFinite(ov.size) && ov.size > 0 ? ov.size : bp.size;
      const effSize = baseSize * compScale;
      const halfPageW = PAGE.wide * effSize * fracW * 0.5;
      const halfPageH = PAGE.wide * effSize * fracH * 0.5;

      const share = -Math.cos((Math.PI * clockSeconds) / bp.parallaxDuration) * 0.5;
      const cxPage = bp.parallax[0] * share * PAGE.wide * persp;
      const cyPage = bp.parallax[1] * share * PAGE.wide * persp;

      const ndcCx = (cxPage * drawUnit) / halfWpx;
      const ndcCy = -(cyPage * drawUnit) / halfHpx;
      const ndcHw = (halfPageW * persp * drawUnit) / halfWpx;
      const ndcHh = (halfPageH * persp * drawUnit) / halfHpx;

      const uvX = -(bp.drift[0] * clockSeconds) % 1;
      const uvY = -(bp.drift[1] * clockSeconds) % 1;

      const normDepth = Math.max(0, Math.min(1, (bp.depth + 0.2) / 1.4));
      const dShare =
        Math.sin((Math.PI * clockSeconds) / bp.parallaxDuration) * 0.5 * (Math.PI / bp.parallaxDuration);
      const vx = Math.max(-1, Math.min(1, bp.parallax[0] * dShare * 4.0 + bp.drift[0] * 6.0));
      const vy = Math.max(-1, Math.min(1, -(bp.parallax[1] * dShare * 4.0) - bp.drift[1] * 6.0));

      gl.bindTexture(gl.TEXTURE_2D, bp.tex);
      gl.uniform2f(bpProg.uCenter, ndcCx, ndcCy);
      gl.uniform2f(bpProg.uHalfSize, ndcHw, ndcHh);
      gl.uniform2f(bpProg.uUvOffset, uvX, uvY);
      gl.uniform1f(bpProg.uOpacity, op);
      gl.uniform1f(bpProg.uDim, dim);
      gl.uniform3f(bpProg.uGbuf, normDepth, vx * 0.5 + 0.5, vy * 0.5 + 0.5);
      gl.uniform3f(bpProg.uSway, bp.sway[0], bp.sway[1], bp.sway[2]);
      gl.uniform1f(bpProg.uTime, clockSeconds);
      gl.uniform1f(bpProg.uWrap, bp.wrap ? 1.0 : 0.0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    gl.bindVertexArray(null);
    if (maskAux) gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
  };

  const dispose = () => {
    clear();
    if (prog) {
      gl.deleteProgram(prog.program);
      prog = null;
    }
    if (vao) {
      gl.deleteVertexArray(vao);
      vao = null;
    }
    stateMap = null;
  };

  return { set, setState, hasAny, draw, dispose };
}
