/* ============================================================
   NATIVE PAINTERLY PIPELINE CONTROLLER (WebGL2, Worker-safe)

   Owns the scene G-Buffer FBO (Color + Depth/Vel/Coverage),
   pre-baked cold-press paper texture, progressive selective-refresh
   accumulation buffers, and the 4-pass painterly shader stack.
   Lazy-allocated on first painterly frame; zero cost for all
   non-painterly styles.

   It takes from: painterly-shaders.js.
   ============================================================ */

import { FULLSCREEN_VS, TENSOR_FS, STROKE_FS, PAINT_FS, PRESENT_FS } from './painterly-shaders.js';

const BOOTSTRAP_LAYERS = [
  { mult: 0.74, seed: 3.17, opacity: 0.86, edgeStop: 1.65, scaleBoost: 1.24, tapSpread: 0.32 },
  { mult: 1.08, seed: 19.43, opacity: 0.76, edgeStop: 2.80, scaleBoost: 1.06, tapSpread: 0.22 },
  { mult: 1.56, seed: 41.89, opacity: 0.72, edgeStop: 4.20, scaleBoost: 0.96, tapSpread: 0.14 },
];

const MAX_ACCUM_PASSES = 48;
const R2_X = 0.7548776662466927;
const R2_Y = 0.5698402909980532;

function progressiveLayerSpec(step) {
  const cycle = step % 4;
  const progress = Math.min(1, step / MAX_ACCUM_PASSES);
  if (cycle === 0 && progress < 0.45) {
    return { mult: 0.80, seed: 7.31 + step * 1.17, opacity: 0.76, edgeStop: 2.10, scaleBoost: 1.18, tapSpread: 0.28 };
  }
  if (cycle === 1 || (cycle === 0 && progress >= 0.45)) {
    return { mult: 1.12, seed: 19.43 + step * 1.73, opacity: 0.68, edgeStop: 3.20, scaleBoost: 1.04, tapSpread: 0.20 };
  }
  if (cycle === 2) {
    return { mult: 1.48, seed: 37.19 + step * 2.11, opacity: 0.64, edgeStop: 4.20, scaleBoost: 0.94, tapSpread: 0.14 };
  }
  return { mult: 1.76, seed: 61.53 + step * 2.41, opacity: 0.58, edgeStop: 5.00, scaleBoost: 0.86, tapSpread: 0.11 };
}

const LIVE_REFRESH_LAYER = {
  mult: 1.38,
  seed: 29.71,
  opacity: 0.72,
  edgeStop: 4.8,
  scaleBoost: 0.96,
  tapSpread: 0.16,
};

const MAT_COLOR = [0.985, 0.983, 0.978];

export function createPainterlyPipeline(gl, { makeShader, getPaperTex }) {
  let state = null;

  const linkFullscreen = (fsSrc, uniforms) => {
    const program = gl.createProgram();
    const vs = makeShader(gl.VERTEX_SHADER, FULLSCREEN_VS);
    const fs = makeShader(gl.FRAGMENT_SHADER, fsSrc);
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(program));
    }
    return {
      program,
      u: Object.fromEntries(uniforms.map((name) => [name, gl.getUniformLocation(program, name)])),
    };
  };

  const allocTex2D = (tex, internalFmt, fmt, type, w, h, filter) => {
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, internalFmt, w, h, 0, fmt, type, null);
  };

  const ensure = (w, h, brushScale) => {
    if (!state) {
      const floatOk = Boolean(gl.getExtension('EXT_color_buffer_float'));
      if (!floatOk) {
        state = { supported: false };
        return false;
      }
      state = {
        supported: true,
        corners: gl.createVertexArray(),
        tensorProg: linkFullscreen(TENSOR_FS, [
          'sourceTex', 'gbufTex', 'prevSourceTex', 'prevTensorTex', 'paintRes', 'depthBrush', 'flowOrient', 'hasPrevSource',
        ]),
        strokeProg: linkFullscreen(STROKE_FS, [
          'sourceTex', 'tensorTex', 'paintRes', 'frameHalf', 'passOffset',
          'gridSize', 'layerSeed', 'bend', 'framed', 'scaleBoost', 'tapSpread',
          'layerOpacity', 'colorJitter', 'padding',
        ]),
        paintProg: linkFullscreen(PAINT_FS, [
          'strokeTex0', 'strokeTex1', 'strokeTex2',
          'baseTex', 'metaTex', 'sourceTex', 'prevFrameTex', 'motionTex', 'paperTex',
          'paintRes', 'frameHalf', 'ground', 'matColor',
          'gridSize', 'framed', 'layerSeed', 'edgeStop', 'pigmentMix', 'motionThreshold', 'maxPasses',
          'cols', 'rows', 'padding', 'passMode', 'doTemporal',
        ]),
        presentProg: linkFullscreen(PRESENT_FS, [
          'paintTex', 'metaTex', 'sourceTex', 'motionTex', 'paperTex',
          'screenRes', 'paintRes', 'frameHalf', 'matColor',
          'relief', 'paper', 'painterly', 'framed', 'lightX', 'lightY', 'lightHeight', 'outlines',
        ]),
        sourceFbo: gl.createFramebuffer(),
        sourceTex: gl.createTexture(),
        sourceGbufTex: gl.createTexture(),
        smallFbo: [gl.createFramebuffer(), gl.createFramebuffer()],
        smallTex: [gl.createTexture(), gl.createTexture()],
        smallGbufTex: gl.createTexture(),
        curSrc: 0,
        hasPrevSrc: false,
        tensorFbo: [gl.createFramebuffer(), gl.createFramebuffer()],
        tensorTex: [gl.createTexture(), gl.createTexture()],
        curTensor: 0,
        motionTex: gl.createTexture(),
        strokeFbo: gl.createFramebuffer(),
        strokeTex: [gl.createTexture(), gl.createTexture(), gl.createTexture()],
        workFbo: [gl.createFramebuffer(), gl.createFramebuffer()],
        workPaintTex: [gl.createTexture(), gl.createTexture()],
        workMetaTex: [gl.createTexture(), gl.createTexture()],
        histFbo: [gl.createFramebuffer(), gl.createFramebuffer()],
        histPaintTex: [gl.createTexture(), gl.createTexture()],
        histMetaTex: [gl.createTexture(), gl.createTexture()],
        curHist: 0,
        hasHistory: false,
        accumStep: 0,
        w: 0,
        h: 0,
        pw: 0,
        ph: 0,
        maxCols: 0,
        maxRows: 0,
        baseGrid: 26,
        padding: 3,
      };
    }
    if (!state.supported) return false;
    const p = state;
    const maxDim = 1152;
    const scale = Math.min(1, maxDim / Math.max(w, h, 1));
    const pw = Math.max(64, Math.round(w * scale));
    const ph = Math.max(64, Math.round(h * scale));
    const baseGrid = Math.max(12, Math.min(44, Math.round(26 / Math.max(0.4, brushScale || 1))));
    const aspect = pw / Math.max(ph, 1);
    const fineGrid = Math.ceil(baseGrid * 1.82);
    const maxCols = Math.ceil(fineGrid * aspect) + p.padding * 2;
    const maxRows = fineGrid + p.padding * 2;

    if (p.w !== w || p.h !== h) {
      allocTex2D(p.sourceTex, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, w, h, gl.LINEAR);
      allocTex2D(p.sourceGbufTex, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, w, h, gl.NEAREST);
      gl.bindFramebuffer(gl.FRAMEBUFFER, p.sourceFbo);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, p.sourceTex, 0);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, p.sourceGbufTex, 0);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      p.w = w;
      p.h = h;
      p.hasHistory = false;
      p.hasPrevSrc = false;
      p.accumStep = 0;
    }

    if (p.pw !== pw || p.ph !== ph) {
      allocTex2D(p.smallGbufTex, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, pw, ph, gl.NEAREST);
      for (let i = 0; i < 2; i++) {
        allocTex2D(p.smallTex[i], gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, pw, ph, gl.LINEAR);
        gl.bindFramebuffer(gl.FRAMEBUFFER, p.smallFbo[i]);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, p.smallTex[i], 0);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, p.smallGbufTex, 0);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);

        allocTex2D(p.workPaintTex[i], gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, pw, ph, gl.NEAREST);
        allocTex2D(p.workMetaTex[i], gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, pw, ph, gl.NEAREST);
        gl.bindFramebuffer(gl.FRAMEBUFFER, p.workFbo[i]);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, p.workPaintTex[i], 0);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, p.workMetaTex[i], 0);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);

        allocTex2D(p.histPaintTex[i], gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, pw, ph, gl.LINEAR);
        allocTex2D(p.histMetaTex[i], gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, pw, ph, gl.LINEAR);
        gl.bindFramebuffer(gl.FRAMEBUFFER, p.histFbo[i]);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, p.histPaintTex[i], 0);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, p.histMetaTex[i], 0);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      }

      allocTex2D(p.motionTex, gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, pw, ph, gl.LINEAR);
      for (let i = 0; i < 2; i++) {
        allocTex2D(p.tensorTex[i], gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, pw, ph, gl.NEAREST);
        gl.bindFramebuffer(gl.FRAMEBUFFER, p.tensorFbo[i]);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, p.tensorTex[i], 0);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT1, gl.TEXTURE_2D, p.motionTex, 0);
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      }

      if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
        p.supported = false;
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        return false;
      }
      p.pw = pw;
      p.ph = ph;
      p.hasHistory = false;
      p.hasPrevSrc = false;
      p.accumStep = 0;
    }

    if (p.maxCols < maxCols || p.maxRows < maxRows || p.baseGrid !== baseGrid) {
      if (p.maxCols < maxCols || p.maxRows < maxRows) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, p.strokeFbo);
        for (let i = 0; i < 3; i++) {
          allocTex2D(p.strokeTex[i], gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, maxCols, maxRows, gl.NEAREST);
          gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0 + i, gl.TEXTURE_2D, p.strokeTex[i], 0);
        }
        gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1, gl.COLOR_ATTACHMENT2]);
        p.maxCols = maxCols;
        p.maxRows = maxRows;
      }
      p.baseGrid = baseGrid;
      p.hasHistory = false;
      p.accumStep = 0;
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return true;
  };

  const beginScene = (w, h, unit, style, ground, fresh) => {
    if (!ensure(w, h, style.brushScale)) return null;
    const p = state;
    if (fresh) {
      p.hasHistory = false;
      p.hasPrevSrc = false;
      p.accumStep = 0;
    }
    const directSmall = style.painterly >= 0.995;
    let drawW = w;
    let drawH = h;
    let drawUnit = unit;
    if (directSmall) {
      drawW = p.pw;
      drawH = p.ph;
      drawUnit = unit * (drawW / Math.max(w, 1));
      gl.bindFramebuffer(gl.FRAMEBUFFER, p.smallFbo[p.curSrc]);
    } else {
      gl.bindFramebuffer(gl.FRAMEBUFFER, p.sourceFbo);
    }
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    gl.viewport(0, 0, drawW, drawH);
    gl.clearBufferfv(gl.COLOR, 0, [ground[0], ground[1], ground[2], 1]);
    gl.clearBufferfv(gl.COLOR, 1, [1.0, 0.5, 0.5, 0.0]);
    return { drawW, drawH, drawUnit, directSmall, needsTrailCoat: false };
  };

  const runStrokeAndPaint = (layer, opts) => {
    const p = state;
    const { pw, ph, baseGrid, padding } = p;
    const aspect = pw / Math.max(ph, 1);
    const gridSize = Math.max(10, Math.round(baseGrid * layer.mult));
    const cols = Math.ceil(gridSize * aspect) + padding * 2;
    const rows = gridSize + padding * 2;
    const {
      curSrcTex,
      inPaintTex,
      inMetaTex,
      outFbo,
      prevFrameTex,
      ground,
      style,
      passMode,
      doTemporal,
      passOffsetX,
      passOffsetY,
      frameHalfX,
      frameHalfY,
      colorJitter,
      maxPasses,
    } = opts;

    gl.bindFramebuffer(gl.FRAMEBUFFER, p.strokeFbo);
    gl.viewport(0, 0, cols, rows);
    gl.useProgram(p.strokeProg.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, curSrcTex);
    gl.uniform1i(p.strokeProg.u.sourceTex, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, p.tensorTex[p.curTensor]);
    gl.uniform1i(p.strokeProg.u.tensorTex, 1);
    gl.uniform2f(p.strokeProg.u.paintRes, pw, ph);
    gl.uniform2f(p.strokeProg.u.frameHalf, frameHalfX, frameHalfY);
    gl.uniform2f(p.strokeProg.u.passOffset, passOffsetX, passOffsetY);
    gl.uniform1f(p.strokeProg.u.gridSize, gridSize);
    gl.uniform1f(p.strokeProg.u.layerSeed, layer.seed);
    gl.uniform1f(p.strokeProg.u.bend, style.bend);
    gl.uniform1f(p.strokeProg.u.framed, style.framed);
    gl.uniform1f(p.strokeProg.u.scaleBoost, layer.scaleBoost);
    gl.uniform1f(p.strokeProg.u.tapSpread, layer.tapSpread);
    gl.uniform1f(p.strokeProg.u.layerOpacity, layer.opacity);
    gl.uniform1f(p.strokeProg.u.colorJitter, colorJitter);
    gl.uniform1i(p.strokeProg.u.padding, padding);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    gl.bindFramebuffer(gl.FRAMEBUFFER, outFbo);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    gl.viewport(0, 0, pw, ph);
    gl.useProgram(p.paintProg.program);
    for (let i = 0; i < 3; i++) {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, p.strokeTex[i]);
    }
    gl.uniform1i(p.paintProg.u.strokeTex0, 0);
    gl.uniform1i(p.paintProg.u.strokeTex1, 1);
    gl.uniform1i(p.paintProg.u.strokeTex2, 2);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, inPaintTex);
    gl.uniform1i(p.paintProg.u.baseTex, 3);
    gl.activeTexture(gl.TEXTURE4);
    gl.bindTexture(gl.TEXTURE_2D, inMetaTex);
    gl.uniform1i(p.paintProg.u.metaTex, 4);
    gl.activeTexture(gl.TEXTURE5);
    gl.bindTexture(gl.TEXTURE_2D, curSrcTex);
    gl.uniform1i(p.paintProg.u.sourceTex, 5);
    gl.activeTexture(gl.TEXTURE6);
    gl.bindTexture(gl.TEXTURE_2D, prevFrameTex);
    gl.uniform1i(p.paintProg.u.prevFrameTex, 6);
    gl.activeTexture(gl.TEXTURE7);
    gl.bindTexture(gl.TEXTURE_2D, p.motionTex);
    gl.uniform1i(p.paintProg.u.motionTex, 7);
    gl.activeTexture(gl.TEXTURE8);
    gl.bindTexture(gl.TEXTURE_2D, getPaperTex());
    gl.uniform1i(p.paintProg.u.paperTex, 8);

    gl.uniform2f(p.paintProg.u.paintRes, pw, ph);
    gl.uniform2f(p.paintProg.u.frameHalf, frameHalfX, frameHalfY);
    gl.uniform3f(p.paintProg.u.ground, ground[0], ground[1], ground[2]);
    gl.uniform3f(p.paintProg.u.matColor, MAT_COLOR[0], MAT_COLOR[1], MAT_COLOR[2]);
    gl.uniform1f(p.paintProg.u.gridSize, gridSize);
    gl.uniform1f(p.paintProg.u.framed, style.framed);
    gl.uniform1f(p.paintProg.u.layerSeed, layer.seed);
    gl.uniform1f(p.paintProg.u.edgeStop, layer.edgeStop);
    gl.uniform1f(p.paintProg.u.pigmentMix, style.pigmentMix ?? 0.85);
    gl.uniform1f(p.paintProg.u.motionThreshold, 0.042);
    gl.uniform1f(p.paintProg.u.maxPasses, maxPasses);
    gl.uniform1i(p.paintProg.u.cols, cols);
    gl.uniform1i(p.paintProg.u.rows, rows);
    gl.uniform1i(p.paintProg.u.padding, padding);
    gl.uniform1i(p.paintProg.u.passMode, passMode);
    gl.uniform1i(p.paintProg.u.doTemporal, doTemporal);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  const present = (ground, style, directSmall) => {
    const p = state;
    if (!p || !p.supported) return;
    const { w, h, pw, ph } = p;
    const frameHalfX = 0.415;
    const frameHalfY = 0.382;
    const curSrc = p.curSrc;
    const prevSrc = 1 - curSrc;
    const curSrcTex = p.smallTex[curSrc];
    const prevSrcTex = p.smallTex[prevSrc];

    gl.disable(gl.BLEND);

    if (!directSmall) {
      gl.bindFramebuffer(gl.READ_FRAMEBUFFER, p.sourceFbo);
      gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, p.smallFbo[curSrc]);
      gl.readBuffer(gl.COLOR_ATTACHMENT0);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0]);
      gl.blitFramebuffer(0, 0, w, h, 0, 0, pw, ph, gl.COLOR_BUFFER_BIT, gl.LINEAR);

      gl.readBuffer(gl.COLOR_ATTACHMENT1);
      gl.drawBuffers([gl.NONE, gl.COLOR_ATTACHMENT1]);
      gl.blitFramebuffer(0, 0, w, h, 0, 0, pw, ph, gl.COLOR_BUFFER_BIT, gl.NEAREST);

      gl.readBuffer(gl.COLOR_ATTACHMENT0);
      gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
      gl.bindFramebuffer(gl.READ_FRAMEBUFFER, null);
    }

    gl.bindVertexArray(p.corners);

    const nextTensor = 1 - p.curTensor;
    gl.bindFramebuffer(gl.FRAMEBUFFER, p.tensorFbo[nextTensor]);
    gl.drawBuffers([gl.COLOR_ATTACHMENT0, gl.COLOR_ATTACHMENT1]);
    gl.viewport(0, 0, pw, ph);
    gl.useProgram(p.tensorProg.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, curSrcTex);
    gl.uniform1i(p.tensorProg.u.sourceTex, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, p.smallGbufTex);
    gl.uniform1i(p.tensorProg.u.gbufTex, 1);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, prevSrcTex);
    gl.uniform1i(p.tensorProg.u.prevSourceTex, 2);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, p.tensorTex[p.curTensor]);
    gl.uniform1i(p.tensorProg.u.prevTensorTex, 3);
    gl.uniform2f(p.tensorProg.u.paintRes, pw, ph);
    gl.uniform1f(p.tensorProg.u.depthBrush, style.depthBrush ?? 0);
    gl.uniform1f(p.tensorProg.u.flowOrient, style.flowOrient ?? 0);
    gl.uniform1i(p.tensorProg.u.hasPrevSource, p.hasPrevSrc ? 1 : 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    p.curTensor = nextTensor;

    const progressive = (style.accumulate ?? 0) > 0.5;
    const maxPasses = progressive ? MAX_ACCUM_PASSES : 3;
    const colorJitter = progressive ? 1.38 : 0.95;
    const nextHist = 1 - p.curHist;

    if (!progressive || !p.hasHistory) {
      for (let li = 0; li < BOOTSTRAP_LAYERS.length; li++) {
        const isLast = li === BOOTSTRAP_LAYERS.length - 1;
        const outFbo = isLast ? p.histFbo[nextHist] : p.workFbo[li % 2];
        const inPaintTex = li > 0 ? p.workPaintTex[(li - 1) % 2] : p.histPaintTex[p.curHist];
        const inMetaTex = li > 0 ? p.workMetaTex[(li - 1) % 2] : p.histMetaTex[p.curHist];
        runStrokeAndPaint(BOOTSTRAP_LAYERS[li], {
          curSrcTex,
          inPaintTex,
          inMetaTex,
          outFbo,
          prevFrameTex: p.histPaintTex[p.curHist],
          ground,
          style,
          passMode: li === 0 ? 0 : 1,
          doTemporal: !progressive && isLast && p.hasHistory ? 1 : 0,
          passOffsetX: 0,
          passOffsetY: 0,
          frameHalfX,
          frameHalfY,
          colorJitter,
          maxPasses,
        });
      }
      p.curHist = nextHist;
      p.hasHistory = true;
      p.accumStep = 3;
    } else {
      runStrokeAndPaint(LIVE_REFRESH_LAYER, {
        curSrcTex,
        inPaintTex: p.histPaintTex[p.curHist],
        inMetaTex: p.histMetaTex[p.curHist],
        outFbo: p.workFbo[0],
        prevFrameTex: p.histPaintTex[p.curHist],
        ground,
        style,
        passMode: 2,
        doTemporal: 0,
        passOffsetX: 0,
        passOffsetY: 0,
        frameHalfX,
        frameHalfY,
        colorJitter: 0.95,
        maxPasses,
      });

      const step = p.accumStep;
      const layer = progressiveLayerSpec(step);
      runStrokeAndPaint(layer, {
        curSrcTex,
        inPaintTex: p.workPaintTex[0],
        inMetaTex: p.workMetaTex[0],
        outFbo: p.histFbo[nextHist],
        prevFrameTex: p.workPaintTex[0],
        ground,
        style,
        passMode: 3,
        doTemporal: 0,
        passOffsetX: (step * R2_X) % 1,
        passOffsetY: (step * R2_Y) % 1,
        frameHalfX,
        frameHalfY,
        colorJitter,
        maxPasses,
      });

      p.curHist = nextHist;
      p.accumStep = (step + 1) % 4096;
    }

    p.curSrc = prevSrc;
    p.hasPrevSrc = true;

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.useProgram(p.presentProg.program);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, p.histPaintTex[p.curHist]);
    gl.uniform1i(p.presentProg.u.paintTex, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, p.histMetaTex[p.curHist]);
    gl.uniform1i(p.presentProg.u.metaTex, 1);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, p.sourceTex);
    gl.uniform1i(p.presentProg.u.sourceTex, 2);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, p.motionTex);
    gl.uniform1i(p.presentProg.u.motionTex, 3);
    gl.activeTexture(gl.TEXTURE4);
    gl.bindTexture(gl.TEXTURE_2D, getPaperTex());
    gl.uniform1i(p.presentProg.u.paperTex, 4);

    gl.uniform2f(p.presentProg.u.screenRes, w, h);
    gl.uniform2f(p.presentProg.u.paintRes, pw, ph);
    gl.uniform2f(p.presentProg.u.frameHalf, frameHalfX, frameHalfY);
    gl.uniform3f(p.presentProg.u.matColor, MAT_COLOR[0], MAT_COLOR[1], MAT_COLOR[2]);
    gl.uniform1f(p.presentProg.u.relief, style.relief);
    gl.uniform1f(p.presentProg.u.paper, style.paper);
    gl.uniform1f(p.presentProg.u.painterly, style.painterly);
    gl.uniform1f(p.presentProg.u.framed, style.framed);
    gl.uniform1f(p.presentProg.u.lightX, style.lightX ?? 1.2);
    gl.uniform1f(p.presentProg.u.lightY, style.lightY ?? 1.2);
    gl.uniform1f(p.presentProg.u.lightHeight, style.lightHeight ?? 0.5);
    gl.uniform1f(p.presentProg.u.outlines, style.outlines ?? 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
  };

  const reset = () => {
    if (!state || !state.supported) return;
    state.hasHistory = false;
    state.hasPrevSrc = false;
    state.accumStep = 0;
  };

  const dispose = () => {
    if (!state) return;
    if (state.supported) {
      const p = state;
      gl.deleteProgram(p.tensorProg.program);
      gl.deleteProgram(p.strokeProg.program);
      gl.deleteProgram(p.paintProg.program);
      gl.deleteProgram(p.presentProg.program);
      gl.deleteVertexArray(p.corners);
      gl.deleteFramebuffer(p.sourceFbo);
      gl.deleteTexture(p.sourceTex);
      gl.deleteTexture(p.sourceGbufTex);
      gl.deleteTexture(p.smallGbufTex);
      gl.deleteTexture(p.motionTex);
      gl.deleteFramebuffer(p.strokeFbo);
      for (let i = 0; i < 2; i++) {
        gl.deleteFramebuffer(p.smallFbo[i]);
        gl.deleteTexture(p.smallTex[i]);
        gl.deleteFramebuffer(p.tensorFbo[i]);
        gl.deleteTexture(p.tensorTex[i]);
        gl.deleteFramebuffer(p.workFbo[i]);
        gl.deleteTexture(p.workPaintTex[i]);
        gl.deleteTexture(p.workMetaTex[i]);
        gl.deleteFramebuffer(p.histFbo[i]);
        gl.deleteTexture(p.histPaintTex[i]);
        gl.deleteTexture(p.histMetaTex[i]);
      }
      for (let i = 0; i < 3; i++) {
        gl.deleteTexture(p.strokeTex[i]);
      }
    }
    state = null;
  };

  return {
    gbufMode: 1,
    writeBackplateAux: true,
    beginScene,
    present,
    reset,
    dispose,
  };
}
