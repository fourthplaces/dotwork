/* ============================================================
   COLD-PRESS PAPER TEXTURE GENERATOR (zero-DOM, Worker-safe)

   Synthesizes a deterministic, mathematically seamless cold-press
   watercolor / linen paper heightmap once at pipeline init.
   Replaces repetitive per-pixel sin() weave with organic cotton
   deckle dimples, interlocking cellulose fibers, and fine tooth
   that catches raking brush light and drybrush bristles.

   It takes from: nothing.
   ============================================================ */

function hash2D(ix, iy, seed) {
  let h = (ix * 374761393 + iy * 668265263 + seed * 1442695041) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  h = h ^ (h >>> 16);
  return (h >>> 0) / 4294967295;
}

function tileNoise(u, v, periodX, periodY, seed) {
  const x = u * periodX;
  const y = v * periodY;
  const x0 = Math.floor(x);
  const y0 = Math.floor(y);
  const fx = x - x0;
  const fy = y - y0;
  const ux = fx * fx * (3 - 2 * fx);
  const uy = fy * fy * (3 - 2 * fy);
  const ix0 = ((x0 % periodX) + periodX) % periodX;
  const iy0 = ((y0 % periodY) + periodY) % periodY;
  const ix1 = (ix0 + 1) % periodX;
  const iy1 = (iy0 + 1) % periodY;

  const a = hash2D(ix0, iy0, seed);
  const b = hash2D(ix1, iy0, seed);
  const c = hash2D(ix0, iy1, seed);
  const d = hash2D(ix1, iy1, seed);
  return (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uy;
}

/**
 * Generates a tileable cold-press cotton/watercolor paper heightmap.
 * Pure typed-array output so it runs identically on Main Thread and OffscreenCanvas Workers.
 */
export function generateColdPressPaper(size = 256) {
  const n = Math.max(64, Math.min(512, size | 0));
  const raw = new Float32Array(n * n);
  let minV = Infinity;
  let maxV = -Infinity;

  for (let y = 0; y < n; y++) {
    const v = y / n;
    for (let x = 0; x < n; x++) {
      const u = x / n;

      // 1. Broad cold-press cotton dimples (organic gentle undulation)
      const dimple1 = tileNoise(u, v, 16, 16, 11);
      const dimple2 = tileNoise(u, v, 32, 32, 23);
      const ridge = 1.0 - Math.abs(tileNoise(u, v, 24, 24, 37) * 2.0 - 1.0);

      // 2. Fine cold-press pebble tooth
      const tooth1 = tileNoise(u, v, 64, 64, 53);
      const tooth2 = tileNoise(u, v, 128, 128, 71);

      // 3. Interlocking anisotropic cellulose fibers
      const fiberH = tileNoise(u, v, 18, 96, 89);
      const fiberV = tileNoise(u, v, 96, 18, 107);
      const fibers = 0.5 * (fiberH + fiberV);

      // 4. Subtle phase-warped felt weave impression
      const warp = (dimple1 - 0.5) * 0.04;
      const weave = 0.5 + 0.5 * Math.cos((u + warp) * Math.PI * 2 * 48) * Math.cos((v - warp) * Math.PI * 2 * 48);

      const h =
        dimple1 * 0.22 +
        dimple2 * 0.20 +
        ridge * 0.14 +
        tooth1 * 0.18 +
        tooth2 * 0.10 +
        fibers * 0.11 +
        weave * 0.05;

      const idx = y * n + x;
      raw[idx] = h;
      if (h < minV) minV = h;
      if (h > maxV) maxV = h;
    }
  }

  const data = new Uint8Array(n * n);
  const invSpan = 1 / Math.max(maxV - minV, 1e-5);
  for (let i = 0; i < raw.length; i++) {
    const t = Math.max(0, Math.min(1, (raw[i] - minV) * invSpan));
    const shaped = t * t * (3 - 2 * t) * 0.35 + t * 0.65;
    data[i] = Math.round(shaped * 255);
  }
  return { width: n, height: n, data };
}

/**
 * Uploads the procedural cold-press paper texture into a repeating mipmapped R8 WebGL2 texture.
 */
export function createPaperTexture(gl, size = 256) {
  const { width, height, data } = generateColdPressPaper(size);
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, width, height, 0, gl.RED, gl.UNSIGNED_BYTE, data);
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
  gl.bindTexture(gl.TEXTURE_2D, null);
  return { tex, width, height };
}
