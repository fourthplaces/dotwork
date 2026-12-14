// Pure TypeScript lossless decoder for `.dwpt` v1 (40-byte LE header + SoA binary painting chunks).
// Mirrors `libs/rust/dotwork-runtime/src/dwpt.rs` byte-for-byte.

export const DWPT_MIME_TYPE = 'application/vnd.dotwork.painting';

const FLAG_XY_F32 = 1 << 0;
const FLAG_C_U16 = 1 << 1;
const FLAG_A_F32 = 1 << 2;
const FLAG_P_I16 = 1 << 3;
const FLAG_W_F32 = 1 << 4;
const FLAG_RL_F32 = 1 << 5;
const FLAG_S_F32 = 1 << 6;
const FLAG_O_F32 = 1 << 7;
const FLAG_Z_F32 = 1 << 8;
const FLAG_RA_U16 = 1 << 9;
const FLAG_B_I16 = 1 << 10;
const FLAG_HAS_STROKES = 1 << 11;

const CH_XY = 1 << 0;
const CH_C = 1 << 1;
const CH_A = 1 << 2;
const CH_P = 1 << 3;
const CH_W = 1 << 4;
const CH_RL = 1 << 5;
const CH_S = 1 << 6;
const CH_O = 1 << 7;
const CH_Z = 1 << 8;
const CH_RA = 1 << 9;
const CH_B = 1 << 10;

export function isDwptRef(entry: unknown): entry is { format: 'dwpt/v1'; asset: string } {
  return (
    Boolean(entry) &&
    typeof entry === 'object' &&
    (entry as { format?: unknown }).format === 'dwpt/v1' &&
    typeof (entry as { asset?: unknown }).asset === 'string'
  );
}

/** Decode a `.dwpt` v1 binary chunk directly into a Brushwork painting object backed by TypedArrays. */
export function decodeDwptPainting(bytes: Uint8Array): Record<string, unknown> {
  if (bytes.length < 40) throw new Error('DWPT chunk is shorter than 40-byte header.');
  if (bytes[0] !== 0x44 || bytes[1] !== 0x57 || bytes[2] !== 0x50 || bytes[3] !== 0x54) {
    throw new Error('DWPT chunk has invalid magic header.');
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const version = view.getUint16(4, true);
  if (version !== 1) throw new Error(`Unsupported DWPT version ${version}.`);

  const flags = view.getUint16(6, true);
  const mask = view.getUint32(8, true);
  const dotCount = view.getUint32(12, true);
  const width = view.getFloat32(16, true);
  const height = view.getFloat32(20, true);
  const painted = view.getFloat32(24, true);
  const paletteLen = view.getUint32(28, true);
  const partsLen = view.getUint32(32, true);
  const metaLen = view.getUint32(36, true);

  let pos = 40;
  const utf8 = new TextDecoder('utf-8', { fatal: true });
  const ensure = (need: number) => {
    if (pos + need > bytes.length) throw new Error('DWPT chunk is truncated.');
  };

  const palette: string[] = [];
  for (let i = 0; i < paletteLen; i++) {
    ensure(1);
    const n = bytes[pos++]!;
    ensure(n);
    palette.push(utf8.decode(bytes.subarray(pos, pos + n)));
    pos += n;
  }

  const parts: string[] = [];
  for (let i = 0; i < partsLen; i++) {
    ensure(2);
    const n = view.getUint16(pos, true);
    pos += 2;
    ensure(n);
    parts.push(utf8.decode(bytes.subarray(pos, pos + n)));
    pos += n;
  }

  let extra: Record<string, unknown> = {};
  if (metaLen > 0) {
    ensure(metaLen);
    const parsed = JSON.parse(utf8.decode(bytes.subarray(pos, pos + metaLen)));
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      extra = parsed as Record<string, unknown>;
    }
    pos += metaLen;
  }

  const readU8 = () => {
    ensure(dotCount);
    const out = new Uint8Array(dotCount);
    out.set(bytes.subarray(pos, pos + dotCount));
    pos += dotCount;
    return out;
  };
  const readI8 = () => {
    ensure(dotCount);
    const out = new Int8Array(dotCount);
    for (let i = 0; i < dotCount; i++) out[i] = view.getInt8(pos + i);
    pos += dotCount;
    return out;
  };
  const readU16 = () => {
    ensure(dotCount * 2);
    const out = new Uint16Array(dotCount);
    for (let i = 0; i < dotCount; i++) out[i] = view.getUint16(pos + i * 2, true);
    pos += dotCount * 2;
    return out;
  };
  const readI16 = () => {
    ensure(dotCount * 2);
    const out = new Int16Array(dotCount);
    for (let i = 0; i < dotCount; i++) out[i] = view.getInt16(pos + i * 2, true);
    pos += dotCount * 2;
    return out;
  };
  const readF32 = () => {
    ensure(dotCount * 4);
    const out = new Float32Array(dotCount);
    for (let i = 0; i < dotCount; i++) out[i] = view.getFloat32(pos + i * 4, true);
    pos += dotCount * 4;
    return out;
  };

  const out: Record<string, unknown> = {
    ...extra,
    width,
    height,
    ...(Number.isFinite(painted) ? { painted } : {}),
    palette,
    ...(parts.length > 0 ? { parts } : {}),
  };

  if (mask & CH_XY) {
    out.x = flags & FLAG_XY_F32 ? readF32() : readU16();
    out.y = flags & FLAG_XY_F32 ? readF32() : readU16();
  }
  if (mask & CH_C) out.c = flags & FLAG_C_U16 ? readU16() : readU8();
  if (mask & CH_A) out.a = flags & FLAG_A_F32 ? readF32() : readU8();
  if (mask & CH_P) out.p = flags & FLAG_P_I16 ? readI16() : readI8();
  if (mask & CH_W) out.w = flags & FLAG_W_F32 ? readF32() : readU8();
  if (mask & CH_RL) out.rl = flags & FLAG_RL_F32 ? readF32() : readU8();
  if (mask & CH_S) {
    if (flags & FLAG_S_F32) {
      out.s = readF32();
    } else {
      const q = readU16();
      const s = new Float32Array(dotCount);
      for (let i = 0; i < dotCount; i++) s[i] = q[i]! / 4096;
      out.s = s;
    }
  }
  if (mask & CH_O) {
    if (flags & FLAG_O_F32) {
      out.o = readF32();
    } else {
      const q = readU16();
      const o = new Float32Array(dotCount);
      for (let i = 0; i < dotCount; i++) o[i] = q[i]! / 65535;
      out.o = o;
    }
  }
  if (mask & CH_Z) out.z = flags & FLAG_Z_F32 ? readF32() : readI16();
  if (mask & CH_RA) out.ra = flags & FLAG_RA_U16 ? readU16() : readU8();
  if (mask & CH_B) out.b = flags & FLAG_B_I16 ? readI16() : readI8();

  if (flags & FLAG_HAS_STROKES) {
    ensure(4);
    const strokeCount = view.getUint32(pos, true);
    pos += 4;
    ensure(strokeCount * 13 * 4);
    const cols: Float32Array[] = [];
    for (let col = 0; col < 13; col++) {
      const arr = new Float32Array(strokeCount);
      for (let i = 0; i < strokeCount; i++) arr[i] = view.getFloat32(pos + i * 4, true);
      pos += strokeCount * 4;
      cols.push(arr);
    }
    const strokes = new Float32Array(strokeCount * 13);
    for (let i = 0; i < strokeCount; i++) {
      const base = i * 13;
      for (let col = 0; col < 13; col++) strokes[base + col] = cols[col]![i]!;
    }
    out.strokes = strokes;
  }

  return out;
}
