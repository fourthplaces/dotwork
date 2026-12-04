/* ============================================================
   IMPASTO SURFACE PASS (lazy WebGL2, Worker-safe)

   Screen-space impasto relief lighting + cold-press paper tooth
   post-pass implementing the shared SurfacePass contract:
     { gbufMode, writeBackplateAux, beginScene, present, reset, dispose }

   Lazy-compiled on first frame when style.relief > 0 or style.paper > 0.
   Zero GPU allocation or shader compilation for non-impasto styles.
   Shares the pre-baked cold-press paper texture provided by painter.js.

   It takes from: nothing.
   ============================================================ */

const FULLSCREEN_VS = `#version 300 es
  void main() {
    gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0);
  }`;

const IMPASTO_FS = `#version 300 es
  precision highp float;
  uniform sampler2D colorTex, heightTex, paperTex;
  uniform vec2 res;
  uniform float relief, paper, lightX, lightY, lightHeight;
  out vec4 outColor;

  float samplePaper(vec2 px) {
    return texture(paperTex, px / 300.0).r;
  }

  void main() {
    ivec2 coord = ivec2(gl_FragCoord.xy);
    ivec2 limit = ivec2(res) - 1;
    vec3 col = texelFetch(colorTex, clamp(coord, ivec2(0), limit), 0).rgb;
    float centerH = texelFetch(heightTex, clamp(coord, ivec2(0), limit), 0).r;
    /* Thicker paint damps paper tooth without completely erasing it */
    float paperAmt = paper * mix(1.0, 0.26, clamp(centerH, 0.0, 1.0));
    float dx = 0.0, dy = 0.0;
    for (int y = -1; y <= 1; y++) {
      for (int x = -1; x <= 1; x++) {
        ivec2 nc = clamp(coord + ivec2(x, y), ivec2(0), limit);
        float ph = texelFetch(heightTex, nc, 0).r;
        float g = samplePaper(vec2(nc));
        float h = ph * relief * 2.8 + g * paperAmt * 1.45;
        dx += h * float(x) * (y == 0 ? 2.0 : 1.0);
        dy += h * float(y) * (x == 0 ? 2.0 : 1.0);
      }
    }
    float aspect = res.x / max(res.y, 1.0);
    vec2 uv = gl_FragCoord.xy / max(res, vec2(1.0));
    vec3 normal = normalize(vec3(-dx, -dy, 1.0));
    vec3 pos = vec3(uv.x * aspect, uv.y, 0.0);
    vec3 lightPos = vec3(lightX * aspect, lightY, max(lightHeight, 0.15) * 2.2);
    vec3 lightDir = normalize(lightPos - pos);
    vec3 halfDir = normalize(lightDir + vec3(0.0, 0.0, 1.0));
    float diffuse = 0.64 + max(dot(normal, lightDir), 0.0) * 0.58;
    float specular = pow(max(dot(normal, halfDir), 0.0), 22.0) * 0.16 * clamp(centerH * relief * 2.0, 0.0, 1.0);
    vec3 lin = pow(max(col, vec3(0.0)), vec3(2.2));
    float paperTint = 1.0 - (1.0 - samplePaper(gl_FragCoord.xy)) * paperAmt * 0.10;
    vec3 litCol = pow(max(lin * diffuse * paperTint + vec3(specular), vec3(0.0)), vec3(1.0 / 2.2));
    outColor = vec4(clamp(litCol, 0.0, 1.0), 1.0);
  }`;

export function createImpastoPass(gl, { makeShader, getPaperTex }) {
  let state = null;

  const ensure = (w, h) => {
    if (!state) {
      const program = gl.createProgram();
      const vs = makeShader(gl.VERTEX_SHADER, FULLSCREEN_VS);
      const fs = makeShader(gl.FRAGMENT_SHADER, IMPASTO_FS);
      gl.attachShader(program, vs);
      gl.attachShader(program, fs);
      gl.linkProgram(program);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        throw new Error(gl.getProgramInfoLog(program));
      }
      state = {
        program,
        u: {
          colorTex: gl.getUniformLocation(program, 'colorTex'),
          heightTex: gl.getUniformLocation(program, 'heightTex'),
          paperTex: gl.getUniformLocation(program, 'paperTex'),
          res: gl.getUniformLocation(program, 'res'),
          relief: gl.getUniformLocation(program, 'relief'),
          paper: gl.getUniformLocation(program, 'paper'),
          lightX: gl.getUniformLocation(program, 'lightX'),
          lightY: gl.getUniformLocation(program, 'lightY'),
          lightHeight: gl.getUniformLocation(program, 'lightHeight'),
        },
        corners: gl.createVertexArray(),
        fbo: gl.createFramebuffer(),
        cTex: gl.createTexture(),
        hTex: gl.createTexture(),
        w: 0,
        h: 0,
      };
    }
    if (state.w !== w || state.h !== h) {
      const initTex = (tex) => {
        gl.bindTexture(gl.TEXTURE_2D, tex);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      };
      initTex(state.cTex);
      initTex(state.hTex);
      gl.bindFramebuffer(gl.FRAMEBUFFER, state.fbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, state.cTex, 0);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, state.hTex, 0);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      state.w = w;
      state.h = h;
    }
    return state;
  };

  const beginScene = (w, h, unit, style, ground, fresh, hasBackplates) => {
    const s = ensure(w, h);
    gl.bindFramebuffer(gl.FRAMEBUFFER, s.fbo);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    gl.viewport(0, 0, w, h);
    const preserveTrail = !hasBackplates && style.trail > 0 && !fresh;
    if (!preserveTrail) {
      gl.clearBufferfv(gl.COLOR, 0, [ground[0], ground[1], ground[2], 1]);
      gl.clearBufferfv(gl.COLOR, 1, [0, 0, 0, 0]);
    }
    return { drawW: w, drawH: h, drawUnit: unit, directSmall: false, needsTrailCoat: preserveTrail };
  };

  const present = (_ground, style) => {
    if (!state) return;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.disable(gl.BLEND);
    gl.useProgram(state.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, state.cTex);
    gl.uniform1i(state.u.colorTex, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, state.hTex);
    gl.uniform1i(state.u.heightTex, 1);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, getPaperTex());
    gl.uniform1i(state.u.paperTex, 2);
    gl.uniform2f(state.u.res, state.w, state.h);
    gl.uniform1f(state.u.relief, style.relief);
    gl.uniform1f(state.u.paper, style.paper);
    gl.uniform1f(state.u.lightX, style.lightX ?? 1.2);
    gl.uniform1f(state.u.lightY, style.lightY ?? 1.2);
    gl.uniform1f(state.u.lightHeight, style.lightHeight ?? 0.5);
    gl.bindVertexArray(state.corners);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
  };

  const reset = () => {};

  const dispose = () => {
    if (!state) return;
    gl.deleteProgram(state.program);
    gl.deleteVertexArray(state.corners);
    gl.deleteFramebuffer(state.fbo);
    gl.deleteTexture(state.cTex);
    gl.deleteTexture(state.hTex);
    state = null;
  };

  return {
    gbufMode: 0,
    writeBackplateAux: false,
    beginScene,
    present,
    reset,
    dispose,
  };
}
