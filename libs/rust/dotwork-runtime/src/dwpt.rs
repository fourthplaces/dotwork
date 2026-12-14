//! Lossless binary painting codec (`.dwpt` v1 — `application/vnd.dotwork.painting`).
//!
//! Pure, zero-I/O, `#![forbid(unsafe_code)]` encoder/decoder shared across Rust runtime, compiler,
//! WASM, Apple Metal, and Android. Byte-for-byte identical to `libs/player/src/dwpt.ts`.
//!
//! ## Wire format (40-byte little-endian header + SoA payload)
//! - `[0..4]`   magic `b"DWPT"`
//! - `[4..6]`   `version: u16 = 1`
//! - `[6..8]`   `header_flags: u16` (per-channel lossless widening flags + `FLAG_HAS_STROKES`)
//! - `[8..12]`  `channel_mask: u32` (present dot channels in fixed order)
//! - `[12..16]` `dot_count: u32`
//! - `[16..20]` `width: f32`
//! - `[20..24]` `height: f32`
//! - `[24..28]` `painted: f32` (`NaN` when absent)
//! - `[28..32]` `palette_len: u32`
//! - `[32..36]` `parts_len: u32`
//! - `[36..40]` `meta_len: u32`
//! - `palette`: `palette_len` entries of `(u8 byte_len, utf8)`
//! - `parts`: `parts_len` entries of `(u16 le byte_len, utf8)`
//! - `meta`: `meta_len` bytes of compact UTF-8 JSON (extra provenance/metadata keys)
//! - dot SoA channels in `channel_mask` bit order (`XY`, `C`, `A`, `P`, `W`, `RL`, `S`, `O`, `Z`, `RA`, `B`)
//! - if `FLAG_HAS_STROKES`: `u32 stroke_count` + 13 `f32[stroke_count]` SoA columns

use serde_json::{Map, Value};

pub const DWPT_MIME_TYPE: &str = "application/vnd.dotwork.painting";
pub const DWPT_FORMAT_TAG: &str = "dwpt/v1";
pub const DWPT_MAGIC: &[u8; 4] = b"DWPT";
pub const DWPT_VERSION: u16 = 1;
pub const DWPT_HEADER_BYTES: usize = 40;
pub const DWPT_STROKE_COLS: usize = 13;

const FLAG_XY_F32: u16 = 1 << 0;
const FLAG_C_U16: u16 = 1 << 1;
const FLAG_A_F32: u16 = 1 << 2;
const FLAG_P_I16: u16 = 1 << 3;
const FLAG_W_F32: u16 = 1 << 4;
const FLAG_RL_F32: u16 = 1 << 5;
const FLAG_S_F32: u16 = 1 << 6;
const FLAG_O_F32: u16 = 1 << 7;
const FLAG_Z_F32: u16 = 1 << 8;
const FLAG_RA_U16: u16 = 1 << 9;
const FLAG_B_I16: u16 = 1 << 10;
const FLAG_HAS_STROKES: u16 = 1 << 11;

const CH_XY: u32 = 1 << 0;
const CH_C: u32 = 1 << 1;
const CH_A: u32 = 1 << 2;
const CH_P: u32 = 1 << 3;
const CH_W: u32 = 1 << 4;
const CH_RL: u32 = 1 << 5;
const CH_S: u32 = 1 << 6;
const CH_O: u32 = 1 << 7;
const CH_Z: u32 = 1 << 8;
const CH_RA: u32 = 1 << 9;
const CH_B: u32 = 1 << 10;

/// Maximum dot count accepted by [`decode_dwpt`] to guard against malformed huge allocations.
const MAX_DOT_COUNT: usize = 4_000_000;
const MAX_STROKE_COUNT: usize = 1_000_000;

/// Decoded `.dwpt` v1 painting with typed SoA channels.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedDwpt {
    pub width: f32,
    pub height: f32,
    pub painted: Option<f32>,
    pub palette: Vec<String>,
    pub parts: Vec<String>,
    pub meta: Map<String, Value>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub c: Option<Vec<u16>>,
    pub a: Option<Vec<f32>>,
    pub p: Option<Vec<i16>>,
    pub w: Option<Vec<f32>>,
    pub rl: Option<Vec<f32>>,
    pub s: Option<Vec<f32>>,
    pub o: Option<Vec<f32>>,
    pub z: Option<Vec<f32>>,
    pub ra: Option<Vec<u16>>,
    pub b: Option<Vec<i16>>,
    pub strokes: Option<Vec<[f32; DWPT_STROKE_COLS]>>,
}

/// Returns `true` if `val` is a `dwpt/v1` painting reference (`{ "format": "dwpt/v1", "asset": "..." }`).
pub fn dwpt_ref_asset(val: &Value) -> Option<&str> {
    let obj = val.as_object()?;
    if obj.get("format").and_then(Value::as_str) != Some(DWPT_FORMAT_TAG) {
        return None;
    }
    obj.get("asset").and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Builds a compact `dwpt/v1` reference object suitable for `skin.book.paintings[key]`.
pub fn make_dwpt_ref(
    asset_key: &str,
    width: f32,
    height: f32,
    painted: Option<f32>,
    dots: usize,
    palette: &[String],
    parts: &[String],
) -> Value {
    let mut map = Map::new();
    map.insert("format".to_string(), Value::String(DWPT_FORMAT_TAG.to_string()));
    map.insert("asset".to_string(), Value::String(asset_key.to_string()));
    map.insert("width".to_string(), Value::from(f64::from(width)));
    map.insert("height".to_string(), Value::from(f64::from(height)));
    if let Some(p) = painted {
        if p.is_finite() {
            map.insert("painted".to_string(), Value::from(f64::from(p)));
        }
    }
    map.insert("dots".to_string(), Value::from(dots as u64));
    map.insert(
        "palette".to_string(),
        Value::Array(palette.iter().map(|s| Value::String(s.clone())).collect()),
    );
    if !parts.is_empty() {
        map.insert(
            "parts".to_string(),
            Value::Array(parts.iter().map(|s| Value::String(s.clone())).collect()),
        );
    }
    Value::Object(map)
}

/// Encodes an inline Brushwork painting JSON object into lossless `.dwpt` v1 bytes.
pub fn encode_painting_json_to_dwpt(painting: &Map<String, Value>) -> Result<Vec<u8>, String> {
    let xs_arr = painting
        .get("x")
        .and_then(Value::as_array)
        .ok_or_else(|| "Painting is missing `x` array.".to_string())?;
    let ys_arr = painting
        .get("y")
        .and_then(Value::as_array)
        .ok_or_else(|| "Painting is missing `y` array.".to_string())?;
    if xs_arr.len() != ys_arr.len() {
        return Err(format!(
            "Painting `x` ({}) and `y` ({}) lengths do not match.",
            xs_arr.len(),
            ys_arr.len()
        ));
    }
    let n = xs_arr.len();
    if n > MAX_DOT_COUNT {
        return Err(format!("Painting dot count {n} exceeds limit {MAX_DOT_COUNT}."));
    }

    let width = painting
        .get("width")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(640.0) as f32;
    let height = painting
        .get("height")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(480.0) as f32;
    let painted = painting
        .get("painted")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v as f32);

    let palette: Vec<String> = painting
        .get("palette")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let parts: Vec<String> = painting
        .get("parts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let mut extra = Map::new();
    for (k, v) in painting {
        if !matches!(
            k.as_str(),
            "width"
                | "height"
                | "painted"
                | "palette"
                | "parts"
                | "x"
                | "y"
                | "c"
                | "a"
                | "p"
                | "w"
                | "rl"
                | "s"
                | "o"
                | "z"
                | "ra"
                | "b"
                | "strokes"
        ) {
            extra.insert(k.clone(), v.clone());
        }
    }
    let meta_bytes = if extra.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&extra).map_err(|e| format!("Failed to serialize painting meta: {e}"))?
    };

    let xs = extract_f64_channel(xs_arr, n, 0.0);
    let ys = extract_f64_channel(ys_arr, n, 0.0);
    let cs = painting.get("c").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));
    let a_ch = painting.get("a").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));
    let p_ch = painting.get("p").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_p_channel(a, n));
    let w_ch = painting.get("w").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));
    let rl_ch = painting.get("rl").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));
    let s_ch = painting.get("s").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 1.0));
    let o_ch = painting.get("o").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 1.0));
    let z_ch = painting.get("z").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));
    let ra_ch = painting.get("ra").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));
    let b_ch = painting.get("b").and_then(Value::as_array).filter(|a| !a.is_empty()).map(|a| extract_f64_channel(a, n, 0.0));

    let strokes: Option<Vec<[f32; DWPT_STROKE_COLS]>> = match painting.get("strokes") {
        Some(Value::Array(items)) if !items.is_empty() => {
            if items[0].is_array() {
                if items.len() > MAX_STROKE_COUNT {
                    return Err(format!("Painting stroke count {} exceeds limit.", items.len()));
                }
                let mut out = Vec::with_capacity(items.len());
                for row in items {
                    let Some(arr) = row.as_array() else {
                        return Err("Painting `strokes` entry must be an array of 13 numbers.".to_string());
                    };
                    if arr.len() < DWPT_STROKE_COLS {
                        return Err(format!(
                            "Painting `strokes` entry has {} elements, expected {DWPT_STROKE_COLS}.",
                            arr.len()
                        ));
                    }
                    let mut cols = [0.0_f32; DWPT_STROKE_COLS];
                    for col in 0..DWPT_STROKE_COLS {
                        cols[col] = arr[col].as_f64().unwrap_or(0.0) as f32;
                    }
                    out.push(cols);
                }
                Some(out)
            } else {
                if items.len() % DWPT_STROKE_COLS != 0 {
                    return Err(format!(
                        "Painting flat `strokes` length {} is not a multiple of {DWPT_STROKE_COLS}.",
                        items.len()
                    ));
                }
                let count = items.len() / DWPT_STROKE_COLS;
                if count > MAX_STROKE_COUNT {
                    return Err(format!("Painting stroke count {count} exceeds limit."));
                }
                let mut out = Vec::with_capacity(count);
                for chunk in items.chunks_exact(DWPT_STROKE_COLS) {
                    let mut cols = [0.0_f32; DWPT_STROKE_COLS];
                    for col in 0..DWPT_STROKE_COLS {
                        cols[col] = chunk[col].as_f64().unwrap_or(0.0) as f32;
                    }
                    out.push(cols);
                }
                Some(out)
            }
        }
        _ => None,
    };

    let mut flags: u16 = 0;
    let mut mask: u32 = CH_XY;

    let xy_f32 = !(all_int_in_range(&xs, 0.0, 65535.0) && all_int_in_range(&ys, 0.0, 65535.0));
    if xy_f32 {
        flags |= FLAG_XY_F32;
    }

    let mut c_u16 = false;
    if let Some(ref v) = cs {
        mask |= CH_C;
        if !all_int_in_range(v, 0.0, 255.0) {
            c_u16 = true;
            flags |= FLAG_C_U16;
        }
    }

    let mut a_f32 = false;
    if let Some(ref v) = a_ch {
        mask |= CH_A;
        if !all_int_in_range(v, 0.0, 255.0) {
            a_f32 = true;
            flags |= FLAG_A_F32;
        }
    }

    let mut p_i16 = false;
    if let Some(ref v) = p_ch {
        mask |= CH_P;
        if v.iter().any(|&x| x < i16::from(i8::MIN) || x > i16::from(i8::MAX)) {
            p_i16 = true;
            flags |= FLAG_P_I16;
        }
    }

    let mut w_f32 = false;
    if let Some(ref v) = w_ch {
        mask |= CH_W;
        if !all_int_in_range(v, 0.0, 255.0) {
            w_f32 = true;
            flags |= FLAG_W_F32;
        }
    }

    let mut rl_f32 = false;
    if let Some(ref v) = rl_ch {
        mask |= CH_RL;
        if !all_int_in_range(v, 0.0, 255.0) {
            rl_f32 = true;
            flags |= FLAG_RL_F32;
        }
    }

    let mut s_f32 = false;
    if let Some(ref v) = s_ch {
        mask |= CH_S;
        if !all_q4_12_lossless(v) {
            s_f32 = true;
            flags |= FLAG_S_F32;
        }
    }

    let mut o_f32 = false;
    if let Some(ref v) = o_ch {
        mask |= CH_O;
        if !all_u16_unit_lossless(v) {
            o_f32 = true;
            flags |= FLAG_O_F32;
        }
    }

    let mut z_f32 = false;
    if let Some(ref v) = z_ch {
        mask |= CH_Z;
        if !all_int_in_range(v, -32768.0, 32767.0) {
            z_f32 = true;
            flags |= FLAG_Z_F32;
        }
    }

    let mut ra_u16 = false;
    if let Some(ref v) = ra_ch {
        mask |= CH_RA;
        if !all_int_in_range(v, 0.0, 255.0) {
            ra_u16 = true;
            flags |= FLAG_RA_U16;
        }
    }

    let mut b_i16 = false;
    if let Some(ref v) = b_ch {
        mask |= CH_B;
        if !all_int_in_range(v, -128.0, 127.0) {
            b_i16 = true;
            flags |= FLAG_B_I16;
        }
    }

    if strokes.is_some() {
        flags |= FLAG_HAS_STROKES;
    }

    // Reserve approximate output capacity.
    let mut out = Vec::with_capacity(DWPT_HEADER_BYTES + meta_bytes.len() + n * 12);
    out.extend_from_slice(DWPT_MAGIC);
    out.extend_from_slice(&DWPT_VERSION.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&mask.to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&painted.unwrap_or(f32::NAN).to_le_bytes());
    out.extend_from_slice(&(palette.len() as u32).to_le_bytes());
    out.extend_from_slice(&(parts.len() as u32).to_le_bytes());
    out.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());

    for entry in &palette {
        let bytes = entry.as_bytes();
        if bytes.len() > usize::from(u8::MAX) {
            return Err("DWPT palette string exceeds 255 UTF-8 bytes.".to_string());
        }
        out.push(bytes.len() as u8);
        out.extend_from_slice(bytes);
    }

    for entry in &parts {
        let bytes = entry.as_bytes();
        if bytes.len() > usize::from(u16::MAX) {
            return Err("DWPT part string exceeds 65535 UTF-8 bytes.".to_string());
        }
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(bytes);
    }

    out.extend_from_slice(&meta_bytes);

    // XY
    if xy_f32 {
        for &v in &xs {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
        for &v in &ys {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
    } else {
        for &v in &xs {
            out.extend_from_slice(&(v.round() as u16).to_le_bytes());
        }
        for &v in &ys {
            out.extend_from_slice(&(v.round() as u16).to_le_bytes());
        }
    }

    // C
    if let Some(ref v) = cs {
        if c_u16 {
            for &x in v {
                out.extend_from_slice(&(x.round().clamp(0.0, 65535.0) as u16).to_le_bytes());
            }
        } else {
            for &x in v {
                out.push(x.round().clamp(0.0, 255.0) as u8);
            }
        }
    }

    // A
    if let Some(ref v) = a_ch {
        if a_f32 {
            for &x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        } else {
            for &x in v {
                out.push(x.round().clamp(0.0, 255.0) as u8);
            }
        }
    }

    // P
    if let Some(ref v) = p_ch {
        if p_i16 {
            for &x in v {
                out.extend_from_slice(&x.to_le_bytes());
            }
        } else {
            for &x in v {
                out.push((x as i8) as u8);
            }
        }
    }

    // W
    if let Some(ref v) = w_ch {
        if w_f32 {
            for &x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        } else {
            for &x in v {
                out.push(x.round().clamp(0.0, 255.0) as u8);
            }
        }
    }

    // RL
    if let Some(ref v) = rl_ch {
        if rl_f32 {
            for &x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        } else {
            for &x in v {
                out.push(x.round().clamp(0.0, 255.0) as u8);
            }
        }
    }

    // S
    if let Some(ref v) = s_ch {
        if s_f32 {
            for &x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        } else {
            for &x in v {
                let q = (x * 4096.0).round().clamp(0.0, 65535.0) as u16;
                out.extend_from_slice(&q.to_le_bytes());
            }
        }
    }

    // O
    if let Some(ref v) = o_ch {
        if o_f32 {
            for &x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        } else {
            for &x in v {
                let q = (x * 65535.0).round().clamp(0.0, 65535.0) as u16;
                out.extend_from_slice(&q.to_le_bytes());
            }
        }
    }

    // Z
    if let Some(ref v) = z_ch {
        if z_f32 {
            for &x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        } else {
            for &x in v {
                out.extend_from_slice(&(x.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
            }
        }
    }

    // RA
    if let Some(ref v) = ra_ch {
        if ra_u16 {
            for &x in v {
                out.extend_from_slice(&(x.round().clamp(0.0, 65535.0) as u16).to_le_bytes());
            }
        } else {
            for &x in v {
                out.push(x.round().clamp(0.0, 255.0) as u8);
            }
        }
    }

    // B
    if let Some(ref v) = b_ch {
        if b_i16 {
            for &x in v {
                out.extend_from_slice(&(x.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
            }
        } else {
            for &x in v {
                out.push((x.round().clamp(-128.0, 127.0) as i8) as u8);
            }
        }
    }

    // Strokes (13 f32 SoA columns)
    if let Some(ref rows) = strokes {
        out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
        for col in 0..DWPT_STROKE_COLS {
            for row in rows {
                out.extend_from_slice(&row[col].to_le_bytes());
            }
        }
    }

    Ok(out)
}

/// Validates `.dwpt` v1 header, UTF-8 tables, and exact payload bounds without copying dot arrays.
pub fn validate_dwpt(bytes: &[u8]) -> Result<(), String> {
    let _ = decode_dwpt(bytes)?;
    Ok(())
}

/// Decodes `.dwpt` v1 binary bytes into typed SoA channels.
pub fn decode_dwpt(bytes: &[u8]) -> Result<DecodedDwpt, String> {
    if bytes.len() < DWPT_HEADER_BYTES {
        return Err("DWPT chunk is shorter than 40-byte header.".to_string());
    }
    if &bytes[0..4] != DWPT_MAGIC {
        return Err("DWPT chunk has invalid magic header.".to_string());
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != DWPT_VERSION {
        return Err(format!("Unsupported DWPT version {version}."));
    }
    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    let mask = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let dot_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    if dot_count > MAX_DOT_COUNT {
        return Err(format!("DWPT dot count {dot_count} exceeds safety limit {MAX_DOT_COUNT}."));
    }
    let width = f32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = f32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    let painted_raw = f32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
    let painted = painted_raw.is_finite().then_some(painted_raw);
    let palette_len = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as usize;
    let parts_len = u32::from_le_bytes([bytes[32], bytes[33], bytes[34], bytes[35]]) as usize;
    let meta_len = u32::from_le_bytes([bytes[36], bytes[37], bytes[38], bytes[39]]) as usize;

    let mut pos = DWPT_HEADER_BYTES;
    let read_slice = |p: &mut usize, len: usize| -> Result<&[u8], String> {
        let end = p
            .checked_add(len)
            .ok_or_else(|| "DWPT offset overflow.".to_string())?;
        if end > bytes.len() {
            return Err("DWPT chunk is truncated.".to_string());
        }
        let slice = &bytes[*p..end];
        *p = end;
        Ok(slice)
    };

    let mut palette = Vec::with_capacity(palette_len.min(1024));
    for _ in 0..palette_len {
        let len = usize::from(read_slice(&mut pos, 1)?[0]);
        let s = std::str::from_utf8(read_slice(&mut pos, len)?)
            .map_err(|e| format!("DWPT palette entry is not valid UTF-8: {e}"))?;
        palette.push(s.to_string());
    }

    let mut parts = Vec::with_capacity(parts_len.min(1024));
    for _ in 0..parts_len {
        let lb = read_slice(&mut pos, 2)?;
        let len = usize::from(u16::from_le_bytes([lb[0], lb[1]]));
        let s = std::str::from_utf8(read_slice(&mut pos, len)?)
            .map_err(|e| format!("DWPT part entry is not valid UTF-8: {e}"))?;
        parts.push(s.to_string());
    }

    let meta = if meta_len > 0 {
        let raw = read_slice(&mut pos, meta_len)?;
        let val: Value = serde_json::from_slice(raw)
            .map_err(|e| format!("DWPT meta section is not valid JSON: {e}"))?;
        val.as_object().cloned().unwrap_or_default()
    } else {
        Map::new()
    };

    let read_u8_as_f32 = |p: &mut usize| -> Result<Vec<f32>, String> {
        let s = read_slice(p, dot_count)?;
        Ok(s.iter().map(|&b| f32::from(b)).collect())
    };
    let read_u16_as_f32 = |p: &mut usize| -> Result<Vec<f32>, String> {
        let s = read_slice(p, dot_count.checked_mul(2).ok_or("DWPT size overflow")?)?;
        let mut out = Vec::with_capacity(dot_count);
        for chunk in s.chunks_exact(2) {
            out.push(f32::from(u16::from_le_bytes([chunk[0], chunk[1]])));
        }
        Ok(out)
    };
    let read_i16_as_f32 = |p: &mut usize| -> Result<Vec<f32>, String> {
        let s = read_slice(p, dot_count.checked_mul(2).ok_or("DWPT size overflow")?)?;
        let mut out = Vec::with_capacity(dot_count);
        for chunk in s.chunks_exact(2) {
            out.push(f32::from(i16::from_le_bytes([chunk[0], chunk[1]])));
        }
        Ok(out)
    };
    let read_f32 = |p: &mut usize| -> Result<Vec<f32>, String> {
        let s = read_slice(p, dot_count.checked_mul(4).ok_or("DWPT size overflow")?)?;
        let mut out = Vec::with_capacity(dot_count);
        for chunk in s.chunks_exact(4) {
            out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        Ok(out)
    };
    let read_u8_as_u16 = |p: &mut usize| -> Result<Vec<u16>, String> {
        let s = read_slice(p, dot_count)?;
        Ok(s.iter().map(|&b| u16::from(b)).collect())
    };
    let read_u16 = |p: &mut usize| -> Result<Vec<u16>, String> {
        let s = read_slice(p, dot_count.checked_mul(2).ok_or("DWPT size overflow")?)?;
        let mut out = Vec::with_capacity(dot_count);
        for chunk in s.chunks_exact(2) {
            out.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        Ok(out)
    };
    let read_i8_as_i16 = |p: &mut usize| -> Result<Vec<i16>, String> {
        let s = read_slice(p, dot_count)?;
        Ok(s.iter().map(|&b| i16::from(b as i8)).collect())
    };
    let read_i16 = |p: &mut usize| -> Result<Vec<i16>, String> {
        let s = read_slice(p, dot_count.checked_mul(2).ok_or("DWPT size overflow")?)?;
        let mut out = Vec::with_capacity(dot_count);
        for chunk in s.chunks_exact(2) {
            out.push(i16::from_le_bytes([chunk[0], chunk[1]]));
        }
        Ok(out)
    };

    let (x, y) = if (mask & CH_XY) != 0 {
        if (flags & FLAG_XY_F32) != 0 {
            (read_f32(&mut pos)?, read_f32(&mut pos)?)
        } else {
            (read_u16_as_f32(&mut pos)?, read_u16_as_f32(&mut pos)?)
        }
    } else {
        (Vec::new(), Vec::new())
    };

    let c = if (mask & CH_C) != 0 {
        Some(if (flags & FLAG_C_U16) != 0 {
            read_u16(&mut pos)?
        } else {
            read_u8_as_u16(&mut pos)?
        })
    } else {
        None
    };

    let a = if (mask & CH_A) != 0 {
        Some(if (flags & FLAG_A_F32) != 0 {
            read_f32(&mut pos)?
        } else {
            read_u8_as_f32(&mut pos)?
        })
    } else {
        None
    };

    let p = if (mask & CH_P) != 0 {
        Some(if (flags & FLAG_P_I16) != 0 {
            read_i16(&mut pos)?
        } else {
            read_i8_as_i16(&mut pos)?
        })
    } else {
        None
    };

    let w = if (mask & CH_W) != 0 {
        Some(if (flags & FLAG_W_F32) != 0 {
            read_f32(&mut pos)?
        } else {
            read_u8_as_f32(&mut pos)?
        })
    } else {
        None
    };

    let rl = if (mask & CH_RL) != 0 {
        Some(if (flags & FLAG_RL_F32) != 0 {
            read_f32(&mut pos)?
        } else {
            read_u8_as_f32(&mut pos)?
        })
    } else {
        None
    };

    let s = if (mask & CH_S) != 0 {
        Some(if (flags & FLAG_S_F32) != 0 {
            read_f32(&mut pos)?
        } else {
            read_u16(&mut pos)?
                .into_iter()
                .map(|q| f32::from(q) / 4096.0)
                .collect()
        })
    } else {
        None
    };

    let o = if (mask & CH_O) != 0 {
        Some(if (flags & FLAG_O_F32) != 0 {
            read_f32(&mut pos)?
        } else {
            read_u16(&mut pos)?
                .into_iter()
                .map(|q| f32::from(q) / 65535.0)
                .collect()
        })
    } else {
        None
    };

    let z = if (mask & CH_Z) != 0 {
        Some(if (flags & FLAG_Z_F32) != 0 {
            read_f32(&mut pos)?
        } else {
            read_i16_as_f32(&mut pos)?
        })
    } else {
        None
    };

    let ra = if (mask & CH_RA) != 0 {
        Some(if (flags & FLAG_RA_U16) != 0 {
            read_u16(&mut pos)?
        } else {
            read_u8_as_u16(&mut pos)?
        })
    } else {
        None
    };

    let b = if (mask & CH_B) != 0 {
        Some(if (flags & FLAG_B_I16) != 0 {
            read_i16(&mut pos)?
        } else {
            read_i8_as_i16(&mut pos)?
        })
    } else {
        None
    };

    let strokes = if (flags & FLAG_HAS_STROKES) != 0 {
        let sb = read_slice(&mut pos, 4)?;
        let stroke_count = u32::from_le_bytes([sb[0], sb[1], sb[2], sb[3]]) as usize;
        if stroke_count > MAX_STROKE_COUNT {
            return Err(format!("DWPT stroke count {stroke_count} exceeds limit."));
        }
        let col_bytes = stroke_count
            .checked_mul(4)
            .ok_or_else(|| "DWPT stroke size overflow.".to_string())?;
        let mut rows = vec![[0.0_f32; DWPT_STROKE_COLS]; stroke_count];
        for col in 0..DWPT_STROKE_COLS {
            let slice = read_slice(&mut pos, col_bytes)?;
            for (row_idx, chunk) in slice.chunks_exact(4).enumerate() {
                rows[row_idx][col] = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            }
        }
        Some(rows)
    } else {
        None
    };

    if pos != bytes.len() {
        return Err(format!(
            "DWPT chunk has {} unexpected trailing byte(s).",
            bytes.len() - pos
        ));
    }

    Ok(DecodedDwpt {
        width,
        height,
        painted,
        palette,
        parts,
        meta,
        x,
        y,
        c,
        a,
        p,
        w,
        rl,
        s,
        o,
        z,
        ra,
        b,
        strokes,
    })
}

fn extract_f64_channel(arr: &[Value], n: usize, default: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let v = arr
            .get(i)
            .and_then(Value::as_f64)
            .filter(|x| x.is_finite())
            .unwrap_or(default);
        out.push(v);
    }
    out
}

fn extract_p_channel(arr: &[Value], n: usize) -> Vec<i16> {
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = arr
            .get(i)
            .and_then(|v| {
                v.as_i64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.fract() == 0.0 && f.abs() <= 32_767.0)
                        .map(|f| f as i64)
                })
            })
            .and_then(|v| i16::try_from(v).ok())
            .unwrap_or(-1);
        out.push(p);
    }
    out
}

fn all_int_in_range(values: &[f64], min: f64, max: f64) -> bool {
    values
        .iter()
        .all(|&v| v.is_finite() && v.fract() == 0.0 && v >= min && v <= max)
}

fn all_q4_12_lossless(values: &[f64]) -> bool {
    values.iter().all(|&v| {
        if !v.is_finite() || v < 0.0 || v > 15.999 {
            return false;
        }
        let q = (v * 4096.0).round().clamp(0.0, 65535.0) as u16;
        ((f32::from(q) / 4096.0) - (v as f32)).abs() <= 1e-4
    })
}

fn all_u16_unit_lossless(values: &[f64]) -> bool {
    values.iter().all(|&v| {
        if !v.is_finite() || v < 0.0 || v > 1.0 {
            return false;
        }
        let q = (v * 65535.0).round().clamp(0.0, 65535.0) as u16;
        ((f32::from(q) / 65535.0) - (v as f32)).abs() <= 2e-5
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dwpt_round_trips_compact_and_wide_channels_losslessly() {
        let painting = json!({
            "width": 640,
            "height": 480,
            "painted": 1200,
            "palette": ["#112233", "#eeddcc"],
            "parts": ["hull", "sail"],
            "source": "assets/boat.png",
            "x": [10, 200, 639],
            "y": [15, 240, 479],
            "c": [0, 1, 0],
            "a": [0, 90, 255],
            "p": [-1, 0, 1],
            "w": [40, 120, 200],
            "rl": [4, 18, 28],
            "s": [1.0, 2.5, 8.0],
            "o": [0.0, 0.5, 1.0],
            "z": [-100, 0, 420],
            "ra": [0, 128, 255],
            "b": [-5, 0, 7],
            "strokes": [
                0.125, -0.25, 0.5, 0.75, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.5
            ]
        });
        let obj = painting.as_object().unwrap();
        let bytes = encode_painting_json_to_dwpt(obj).expect("encode dwpt");
        let decoded = decode_dwpt(&bytes).expect("decode dwpt");

        assert_eq!(decoded.width, 640.0);
        assert_eq!(decoded.height, 480.0);
        assert_eq!(decoded.painted, Some(1200.0));
        assert_eq!(decoded.palette, vec!["#112233", "#eeddcc"]);
        assert_eq!(decoded.parts, vec!["hull", "sail"]);
        assert_eq!(decoded.meta.get("source").and_then(Value::as_str), Some("assets/boat.png"));
        assert_eq!(decoded.x, vec![10.0, 200.0, 639.0]);
        assert_eq!(decoded.y, vec![15.0, 240.0, 479.0]);
        assert_eq!(decoded.a, Some(vec![0.0, 90.0, 255.0]));
        assert_eq!(decoded.p, Some(vec![-1, 0, 1]));
        assert_eq!(decoded.s, Some(vec![1.0, 2.5, 8.0]));
        assert_eq!(decoded.z, Some(vec![-100.0, 0.0, 420.0]));
        assert_eq!(decoded.ra, Some(vec![0, 128, 255]));
        assert_eq!(decoded.b, Some(vec![-5, 0, 7]));

        let strokes = decoded.strokes.expect("strokes present");
        assert_eq!(strokes.len(), 1);
        let expected: [f32; 13] = [0.125, -0.25, 0.5, 0.75, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.5];
        for i in 0..13 {
            assert_eq!(strokes[0][i].to_bits(), expected[i].to_bits());
        }
    }

    #[test]
    fn dwpt_auto_widens_fractional_and_high_range_channels() {
        let painting = json!({
            "width": 100.5,
            "height": 200.25,
            "palette": ["#ffffff"],
            "x": [12.345, 99.875],
            "y": [-3.5, 199.125],
            "c": [0, 300],
            "p": [-1, 200],
            "s": [1.0, 16.0]
        });
        let bytes = encode_painting_json_to_dwpt(painting.as_object().unwrap()).unwrap();
        let decoded = decode_dwpt(&bytes).unwrap();
        assert_eq!(decoded.x[0].to_bits(), (12.345_f32).to_bits());
        assert_eq!(decoded.y[0].to_bits(), (-3.5_f32).to_bits());
        assert_eq!(decoded.c, Some(vec![0, 300]));
        assert_eq!(decoded.p, Some(vec![-1, 200]));
        assert_eq!(decoded.s, Some(vec![1.0, 16.0]));
    }

    #[test]
    fn dwpt_rejects_truncated_and_bad_magic() {
        assert!(decode_dwpt(b"NOPE").is_err());
        let painting = json!({"width": 10, "height": 10, "x": [1, 2], "y": [3, 4]});
        let mut bytes = encode_painting_json_to_dwpt(painting.as_object().unwrap()).unwrap();
        bytes.pop();
        assert!(decode_dwpt(&bytes).is_err());
    }
}
