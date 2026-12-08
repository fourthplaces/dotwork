#!/usr/bin/env node
/**
 * External Jetpack Compose / Material 3 SurfaceRunner speaking Dotwork's universal 12-byte
 * binary WebSocket stream protocol (`0x02` lossless PNG + live `rects` + bidirectional input).
 *
 * Proves zero-Rust-core extensibility: discovered automatically via `engines/compose/runner.json`
 * and supervised/proxied by `dotwork-server/src/surface_runner.rs`. Reads the real Kotlin
 * `@Composable` output from `DOTWORK_COMPILED_JSON` compiled by `paperclip-native::ComposeTargetEngine`.
 */

import crypto from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.argv[2] || 0);
const COMPILED_PATH = process.env.DOTWORK_COMPILED_JSON || '';

// Auto-delegate to the real headless Jetpack Compose Desktop (Skiko/JVM) fat JAR when built & JDK is available.
function tryLaunchSkikoJvmRunner() {
  const libsDir = path.join(__dirname, 'skiko-runner', 'build', 'libs');
  if (!fs.existsSync(libsDir)) return false;
  const jarName = fs
    .readdirSync(libsDir)
    .find((f) => f.startsWith('dotwork-compose-skiko-runner') && f.endsWith('.jar'));
  if (!jarName) return false;
  const probe = spawnSync('java', ['-version'], { stdio: 'ignore' });
  if (probe.status !== 0) return false;

  const jarPath = path.join(libsDir, jarName);
  const child = spawn('java', ['-Djava.awt.headless=true', '-jar', jarPath, String(PORT)], {
    env: process.env,
    stdio: 'inherit',
  });
  const forward = (sig) => {
    try { child.kill(sig); } catch {}
  };
  process.on('SIGINT', () => forward('SIGINT'));
  process.on('SIGTERM', () => forward('SIGTERM'));
  child.on('exit', (code) => process.exit(code ?? 0));
  return true;
}

if (tryLaunchSkikoJvmRunner()) {
  // Delegated to live JVM/Skiko Compose Desktop runner; keep parent alive until child exits.
  await new Promise(() => {});
}

let compiled = { kotlin: '', emittedComponents: ['PulseComposeScreen'], defaultComponent: 'PulseComposeScreen' };
try {
  if (COMPILED_PATH && fs.existsSync(COMPILED_PATH)) {
    compiled = JSON.parse(fs.readFileSync(COMPILED_PATH, 'utf8'));
  }
} catch {
  /* fall back to defaults */
}

// Extract real heading & component metadata from the Paperclip-compiled Kotlin source
const kotlinSrc = String(compiled.kotlin || '');
const components = Array.isArray(compiled.emittedComponents) && compiled.emittedComponents.length > 0
  ? compiled.emittedComponents
  : ['PulseComposeScreen'];

// --- Minimal 5x7 bitmap font for crisp dependency-free PNG Material 3 preview rendering ---
const FONT = {
  A: ['01110','10001','10001','11111','10001','10001','10001'],
  B: ['11110','10001','10001','11110','10001','10001','11110'],
  C: ['01110','10001','10000','10000','10000','10001','01110'],
  D: ['11110','10001','10001','10001','10001','10001','11110'],
  E: ['11111','10000','10000','11110','10000','10000','11111'],
  F: ['11111','10000','10000','11110','10000','10000','10000'],
  G: ['01110','10001','10000','10111','10001','10001','01110'],
  H: ['10001','10001','10001','11111','10001','10001','10001'],
  I: ['01110','00100','00100','00100','00100','00100','01110'],
  J: ['00111','00010','00010','00010','10010','10010','01100'],
  K: ['10001','10010','10100','11000','10100','10010','10001'],
  L: ['10000','10000','10000','10000','10000','10000','11111'],
  M: ['10001','11011','10101','10101','10001','10001','10001'],
  N: ['10001','11001','10101','10011','10001','10001','10001'],
  O: ['01110','10001','10001','10001','10001','10001','01110'],
  P: ['11110','10001','10001','11110','10000','10000','10000'],
  Q: ['01110','10001','10001','10001','10101','10010','01101'],
  R: ['11110','10001','10001','11110','10100','10010','10001'],
  S: ['01111','10000','10000','01110','00001','00001','11110'],
  T: ['11111','00100','00100','00100','00100','00100','00100'],
  U: ['10001','10001','10001','10001','10001','10001','01110'],
  V: ['10001','10001','10001','10001','10001','01010','00100'],
  W: ['10001','10001','10001','10101','10101','11011','10001'],
  X: ['10001','10001','01010','00100','01010','10001','10001'],
  Y: ['10001','10001','01010','00100','00100','00100','00100'],
  Z: ['11111','00001','00010','00100','01000','10000','11111'],
  '0': ['01110','10011','10101','10101','11001','10001','01110'],
  '1': ['00100','01100','00100','00100','00100','00100','01110'],
  '2': ['01110','10001','00001','00110','01000','10000','11111'],
  '3': ['11110','00001','00001','01110','00001','00001','11110'],
  '4': ['00010','00110','01010','10010','11111','00010','00010'],
  '5': ['11111','10000','11110','00001','00001','10001','01110'],
  '6': ['01110','10000','11110','10001','10001','10001','01110'],
  '7': ['11111','00001','00010','00100','01000','01000','01000'],
  '8': ['01110','10001','10001','01110','10001','10001','01110'],
  '9': ['01110','10001','10001','01111','00001','00001','01110'],
  '+': ['00000','00100','00100','11111','00100','00100','00000'],
  '-': ['00000','00000','00000','11111','00000','00000','00000'],
  ':': ['00000','00100','00100','00000','00100','00100','00000'],
  '.': ['00000','00000','00000','00000','00000','00100','00100'],
  '%': ['11001','11010','00100','01000','10110','00110','00000'],
  ' ': ['00000','00000','00000','00000','00000','00000','00000'],
};

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (c & 1 ? 0xedb88320 : 0);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const t = Buffer.from(type, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([t, data])), 0);
  return Buffer.concat([len, t, data, crc]);
}

function fillRoundedRect(buf, W, H, rx, ry, rw, rh, rad, rgba) {
  const x0 = Math.max(0, Math.floor(rx));
  const y0 = Math.max(0, Math.floor(ry));
  const x1 = Math.min(W, Math.ceil(rx + rw));
  const y1 = Math.min(H, Math.ceil(ry + rh));
  const r = Math.min(rad, rw / 2, rh / 2);
  for (let y = y0; y < y1; y++) {
    const row = y * (W * 4 + 1) + 1;
    for (let x = x0; x < x1; x++) {
      let inside = true;
      const dxL = x - (rx + r);
      const dxR = x - (rx + rw - r);
      const dyT = y - (ry + r);
      const dyB = y - (ry + rh - r);
      if (dxL < 0 && dyT < 0 && dxL * dxL + dyT * dyT > r * r) inside = false;
      else if (dxR > 0 && dyT < 0 && dxR * dxR + dyT * dyT > r * r) inside = false;
      else if (dxL < 0 && dyB > 0 && dxL * dxL + dyB * dyB > r * r) inside = false;
      else if (dxR > 0 && dyB > 0 && dxR * dxR + dyB * dyB > r * r) inside = false;
      if (!inside) continue;
      const p = row + x * 4;
      buf[p] = rgba[0];
      buf[p + 1] = rgba[1];
      buf[p + 2] = rgba[2];
      buf[p + 3] = rgba[3];
    }
  }
}

function drawText(buf, W, H, text, x, y, scale, rgba) {
  const up = String(text).toUpperCase();
  let cx = Math.round(x);
  for (let i = 0; i < up.length; i++) {
    const glyph = FONT[up[i]] || FONT[' '];
    for (let gy = 0; gy < 7; gy++) {
      const rowStr = glyph[gy];
      for (let gx = 0; gx < 5; gx++) {
        if (rowStr[gx] !== '1') continue;
        for (let sy = 0; sy < scale; sy++) {
          const py = Math.round(y) + gy * scale + sy;
          if (py < 0 || py >= H) continue;
          const rowOff = py * (W * 4 + 1) + 1;
          for (let sx = 0; sx < scale; sx++) {
            const px = cx + gx * scale + sx;
            if (px < 0 || px >= W) continue;
            const p = rowOff + px * 4;
            buf[p] = rgba[0];
            buf[p + 1] = rgba[1];
            buf[p + 2] = rgba[2];
            buf[p + 3] = rgba[3];
          }
        }
      }
    }
    cx += 6 * scale;
  }
}

function renderComposeFrame(state) {
  const W = state.width;
  const H = state.height;
  const dark = state.colorScheme !== 'light';
  const bg = dark ? [13, 17, 23, 255] : [245, 247, 252, 255];
  const card = dark ? [22, 27, 38, 255] : [255, 255, 255, 255];
  const cardAlt = dark ? [31, 39, 56, 255] : [233, 238, 249, 255];
  const teal = [79, 209, 197, 255];
  const indigo = [129, 140, 248, 255];
  const amber = [251, 191, 36, 255];
  const fg = dark ? [248, 250, 252, 255] : [15, 23, 42, 255];
  const muted = dark ? [148, 163, 184, 255] : [100, 116, 139, 255];

  const raw = Buffer.alloc((W * 4 + 1) * H);
  for (let y = 0; y < H; y++) {
    const row = y * (W * 4 + 1);
    raw[row] = 0;
    for (let x = 0; x < W; x++) {
      const p = row + 1 + x * 4;
      raw[p] = bg[0]; raw[p + 1] = bg[1]; raw[p + 2] = bg[2]; raw[p + 3] = 255;
    }
  }

  const pad = 20;
  const contentW = W - pad * 2;
  const rects = {};

  // Material 3 Android status bar + camera punch-hole
  drawText(raw, W, H, '12:30', pad, 16, 2, fg);
  fillRoundedRect(raw, W, H, W / 2 - 8, 14, 16, 16, 8, [0, 0, 0, 255]);
  drawText(raw, W, H, '5G 100%', W - pad - 84, 16, 2, fg);

  // Header
  drawText(raw, W, H, 'JETPACK COMPOSE EXTERNAL RUNNER', pad, 52, 1, teal);
  drawText(raw, W, H, state.component.slice(0, 22), pad, 70, 2, fg);
  rects['compose-header'] = { x: pad, y: 48, width: contentW, height: 42 };

  // Hero Material 3 Readiness Card (click to boost steps!)
  const heroBox = { x: pad, y: 108, width: contentW, height: 112 };
  rects['compose-hero'] = heroBox;
  fillRoundedRect(raw, W, H, heroBox.x, heroBox.y, heroBox.width, heroBox.height, 22, cardAlt);
  drawText(raw, W, H, 'MATERIAL 3 READINESS', heroBox.x + 18, heroBox.y + 18, 1, indigo);
  drawText(raw, W, H, `${state.steps} STEPS`, heroBox.x + 18, heroBox.y + 38, 3, fg);
  const pct = Math.min(1, state.steps / 12000);
  fillRoundedRect(raw, W, H, heroBox.x + 18, heroBox.y + 78, heroBox.width - 36, 10, 5, bg);
  fillRoundedRect(raw, W, H, heroBox.x + 18, heroBox.y + 78, Math.max(12, Math.round((heroBox.width - 36) * pct)), 10, 5, teal);

  // Interactive Material 3 Action Pills
  const boostBtn = { x: pad, y: 236, width: Math.floor((contentW - 12) / 2), height: 46 };
  const tabBtn = { x: pad + boostBtn.width + 12, y: 236, width: contentW - boostBtn.width - 12, height: 46 };
  rects['compose-boost-btn'] = boostBtn;
  rects['compose-mode-btn'] = tabBtn;
  fillRoundedRect(raw, W, H, boostBtn.x, boostBtn.y, boostBtn.width, boostBtn.height, 23, teal);
  drawText(raw, W, H, '+500 STEPS', boostBtn.x + 22, boostBtn.y + 16, 2, [10, 14, 20, 255]);
  fillRoundedRect(raw, W, H, tabBtn.x, tabBtn.y, tabBtn.width, tabBtn.height, 23, state.activeTab === 0 ? indigo : amber);
  drawText(raw, W, H, state.activeTab === 0 ? 'VIEW KOTLIN' : 'VIEW CARDS', tabBtn.x + 16, tabBtn.y + 16, 2, [10, 14, 20, 255]);

  if (state.activeTab === 0) {
    // Activity rows
    const rows = [
      { id: 'compose-row-0', title: 'MORNING TRAIL RUN 5.4 KM', kcal: '364 KCAL', col: teal },
      { id: 'compose-row-1', title: 'EVENING COMMUTE RIDE', kcal: '290 KCAL', col: indigo },
      { id: 'compose-row-2', title: 'MOBILITY AND RECOVERY', kcal: '92 KCAL', col: amber },
    ];
    let ry = 302;
    for (const r of rows) {
      const box = { x: pad, y: ry, width: contentW, height: 74 };
      rects[r.id] = box;
      fillRoundedRect(raw, W, H, box.x, box.y, box.width, box.height, 18, card);
      fillRoundedRect(raw, W, H, box.x + 14, box.y + 17, 40, 40, 12, r.col);
      drawText(raw, W, H, r.title.slice(0, 24), box.x + 66, box.y + 20, 1, fg);
      drawText(raw, W, H, r.kcal, box.x + 66, box.y + 42, 2, r.col);
      ry += 86;
    }
  } else {
    // Live compiled Kotlin @Composable preview card
    const codeBox = { x: pad, y: 302, width: contentW, height: 270 };
    rects['compose-kotlin-card'] = codeBox;
    fillRoundedRect(raw, W, H, codeBox.x, codeBox.y, codeBox.width, codeBox.height, 18, card);
    drawText(raw, W, H, 'COMPILED KOTLIN SOURCE', codeBox.x + 16, codeBox.y + 16, 1, amber);
    const lines = kotlinSrc.split('\n').filter((l) => l.trim()).slice(0, 12);
    let cy = codeBox.y + 38;
    for (const line of lines) {
      drawText(raw, W, H, line.trim().slice(0, 44), codeBox.x + 16, cy, 1, muted);
      cy += 18;
    }
  }

  // Material 3 Navigation Bar
  const navY = H - 76;
  const navBox = { x: pad, y: navY, width: contentW, height: 56 };
  rects['compose-navbar'] = navBox;
  fillRoundedRect(raw, W, H, navBox.x, navBox.y, navBox.width, navBox.height, 28, card);
  drawText(raw, W, H, `TAPS: ${state.taps}   COMPONENTS: ${components.length}`, navBox.x + 22, navBox.y + 22, 1, muted);

  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(W, 0);
  ihdr.writeUInt32BE(H, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const idat = zlib.deflateSync(raw, { level: 1 });
  const png = Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', idat),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
  return { png, rects };
}

function wsFrame(opcode, payloadBuf) {
  const len = payloadBuf.length;
  let hdr;
  if (len < 126) hdr = Buffer.from([0x80 | opcode, len]);
  else if (len < 65536) {
    hdr = Buffer.alloc(4);
    hdr[0] = 0x80 | opcode;
    hdr[1] = 126;
    hdr.writeUInt16BE(len, 2);
  } else {
    hdr = Buffer.alloc(10);
    hdr[0] = 0x80 | opcode;
    hdr[1] = 127;
    hdr.writeBigUInt64BE(BigInt(len), 2);
  }
  return Buffer.concat([hdr, payloadBuf]);
}

function packLosslessPng(w, h, seq, pngBuf) {
  const hdr = Buffer.alloc(12);
  hdr[0] = 0x02;
  hdr.writeUInt16LE(w, 4);
  hdr.writeUInt16LE(h, 6);
  hdr.writeUInt32LE(seq >>> 0, 8);
  return Buffer.concat([hdr, pngBuf]);
}

const server = http.createServer((_req, res) => {
  res.writeHead(200);
  res.end('ok');
});

server.on('upgrade', (req, socket) => {
  const key = req.headers['sec-websocket-key'];
  const accept = crypto
    .createHash('sha1')
    .update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11')
    .digest('base64');
  socket.write(
    'HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n' +
      `Sec-WebSocket-Accept: ${accept}\r\n\r\n`
  );

  const state = {
    width: 412,
    height: 915,
    colorScheme: 'dark',
    component: compiled.defaultComponent || components[0],
    steps: 8420,
    taps: 0,
    activeTab: 0,
    seq: 0,
    rects: {},
  };

  const sendJson = (obj) => socket.write(wsFrame(0x1, Buffer.from(JSON.stringify(obj), 'utf8')));
  const push = () => {
    const t0 = performance.now();
    const { png, rects } = renderComposeFrame(state);
    const ms = Math.round((performance.now() - t0) * 100) / 100;
    state.rects = rects;
    state.seq += 1;
    sendJson({
      type: 'hello',
      target: 'compose',
      renderer: 'node-fallback',
      capabilities: { h264: false, losslessSettle: true, input: true, rects: true },
      components,
      component: state.component,
      width: state.width,
      height: state.height,
      pixelWidth: state.width,
      pixelHeight: state.height,
      scale: 1,
      colorScheme: state.colorScheme,
    });
    socket.write(wsFrame(0x2, packLosslessPng(state.width, state.height, state.seq, png)));
    sendJson({ type: 'rects', width: state.width, height: state.height, scale: 1, rects });
    sendJson({
      type: 'clientState',
      state: { activeTab: String(state.activeTab), steps: String(state.steps) },
    });
    sendJson({ type: 'stats', idle: true, framesEncoded: state.seq, avgCaptureMs: ms });
  };

  push();

  let buf = Buffer.alloc(0);
  socket.on('data', (chunk) => {
    buf = Buffer.concat([buf, chunk]);
    while (buf.length >= 2) {
      const opcode = buf[0] & 0x0f;
      const masked = (buf[1] & 0x80) !== 0;
      let len = buf[1] & 0x7f;
      let off = 2;
      if (len === 126) {
        if (buf.length < 4) return;
        len = buf.readUInt16BE(2);
        off = 4;
      } else if (len === 127) {
        if (buf.length < 10) return;
        len = Number(buf.readBigUInt64BE(2));
        off = 10;
      }
      const maskLen = masked ? 4 : 0;
      if (buf.length < off + maskLen + len) return;
      const mask = masked ? buf.subarray(off, off + 4) : null;
      const payload = Buffer.from(buf.subarray(off + maskLen, off + maskLen + len));
      buf = buf.subarray(off + maskLen + len);
      if (mask) for (let i = 0; i < payload.length; i++) payload[i] ^= mask[i & 3];
      if (opcode === 0x8) { socket.end(); return; }
      if (opcode === 0x1) {
        try {
          const msg = JSON.parse(payload.toString('utf8'));
          if (msg.type === 'resize') {
            state.width = Math.max(240, Math.min(1200, Math.round(Number(msg.width) || 412)));
            state.height = Math.max(320, Math.min(1400, Math.round(Number(msg.height) || 915)));
            push();
          } else if (msg.type === 'colorScheme') {
            state.colorScheme = msg.value === 'light' ? 'light' : 'dark';
            push();
          } else if (msg.type === 'component' && typeof msg.name === 'string') {
            state.component = msg.name;
            push();
          } else if (msg.type === 'restoreState' && msg.state && typeof msg.state === 'object') {
            if (typeof msg.state.activeTab === 'string') {
              const tab = Number(msg.state.activeTab);
              if (Number.isFinite(tab)) state.activeTab = tab;
            }
            if (typeof msg.state.steps === 'string') {
              const st = Number(msg.state.steps);
              if (Number.isFinite(st)) state.steps = st;
            }
            push();
          } else if (msg.type === 'pointer' && (msg.action === 'down' || msg.action === 'click')) {
            const x = Number(msg.x) || 0;
            const y = Number(msg.y) || 0;
            state.taps += 1;
            const hit = (b) => b && x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height;
            if (hit(state.rects['compose-boost-btn']) || hit(state.rects['compose-hero'])) {
              state.steps += 500;
            } else if (hit(state.rects['compose-mode-btn'])) {
              state.activeTab = state.activeTab === 0 ? 1 : 0;
            }
            push();
          }
        } catch {}
      }
    }
  });
});

server.listen(PORT, '127.0.0.1', () => {
  const addr = server.address();
  console.log(`READY port=${addr.port}`);
});
