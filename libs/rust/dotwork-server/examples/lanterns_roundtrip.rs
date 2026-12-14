//! Lanterns acceptance round trip: a saved Lanterns extraction becomes an editable Brushwork
//! project through the real authoring path, plays in the real runtime, and takes an isolated edit.
//!
//! ```text
//! RUSTC_WRAPPER='' cargo run -p dotwork-server --example lanterns_roundtrip -- <input_dir> <output_dir>
//! ```
//!
//! Inputs: `forest.png` (healed background), `cores.png` and `halos.png` (full-frame RGBA light
//! layers, same size) and `scene.json` (`{ "entities": [{ "id", "x", "y", "r", "z", "reach" }] }`
//! in frame pixels; `z` > 0, smaller is closer). `output_dir` must be empty or absent.
//!
//! Path: paintings (the forest through `ingest::image_to_brushwork_painting`; one painting per
//! light from its own core and halo pixels) + `brushwork.pc` (one shared `Lantern` component, one
//! named instance per light, `Effect` drift) -> `Lanterns.dotproj` -> `SessionStore` open ->
//! `.dotwork` export -> `PackedBundle` -> `BrushworkEngine`. Then one light is resized through
//! `brushwork.entity.transform`, saved, reopened and exported again. Offline; any failed check is
//! fatal. Writes `Lanterns.dotproj`, `Lanterns-edited.dotproj`, `brushwork.pc`, `Lanterns.dotwork`
//! and `Lanterns-edited.dotwork`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use dotwork_compiler::export::{PackedBundle, ReadLimits};
use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES as STRIDE};
use dotwork_runtime::schema::RuntimeClass;
use dotwork_server::ingest::image_to_brushwork_painting;
use dotwork_server::{
    AutoVisionProvider, DotprojArchive, LlmDesignerProvider, OpenSessionInput, PcEntrypoint, SessionStore,
};
use image::RgbaImage;
use serde_json::{json, Map, Value};

const MIN_LIGHTS: usize = 28;
const SCENE: &str = "Lanterns";
/// Asked of the public ingest; it returns at most one dot per cell of its own sampling grid.
const FOREST_DOT_BUDGET: usize = 48_000;
const FOREST_BRUSH: f64 = 0.55;
const LANTERN_BRUSH: f64 = 0.3;
const CORE_DOT_SCALE: f64 = 0.75;
const HALO_DOT_SCALE: f64 = 1.25;
/// Halos are soft: one dot per `HALO_CELL`² source pixels. Cores keep one dot per pixel.
const HALO_CELL: u32 = 2;
const CORE_MIN_ALPHA: u8 = 2;
const EDIT_SCALE: f64 = 1.4;
const MOTION_T: f64 = 3.3;
const REGISTRATION_TOLERANCE_PX: f64 = 0.05;

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn decode(bytes: &[u8], what: &str) -> Result<RgbaImage, String> {
    Ok(image::load_from_memory(bytes).map_err(|e| format!("decode {what}: {e}"))?.to_rgba8())
}

fn round_to(v: f64, places: i32) -> f64 {
    let p = 10f64.powi(places);
    (v * p).round() / p
}

/// A `.pc` number: at most 6 decimals, no trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".to_string() } else { s.to_string() }
}

/// Deterministic `[0, 1)` from a light's id (FNV-1a, splitmix64 finalizer).
fn hash01(id: &str, salt: u64) -> f64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in id.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    let mut z = h ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

struct Light {
    id: String,
    /// `.pc` instance name: the id itself when it is a plain identifier.
    name: String,
    x: f64,
    y: f64,
    z: f64,
    reach: f64,
}

fn pc_name(id: &str) -> String {
    let clean: String =
        id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if clean == id && !id.starts_with(|c: char| c.is_ascii_digit()) { clean } else { format!("l_{clean}") }
}

/// Lights sorted by id, so nothing downstream depends on their order in `scene.json`.
fn parse_lights(scene: &Value) -> Result<Vec<Light>, String> {
    let list = scene.get("entities").and_then(Value::as_array).ok_or("scene.json has no `entities` array")?;
    let mut lights = Vec::with_capacity(list.len());
    let mut names = HashSet::new();
    for (i, e) in list.iter().enumerate() {
        let id = e
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains(['"', '\\']) && !s.chars().any(char::is_control))
            .ok_or_else(|| format!("entities[{i}]: `id` must be a plain non-empty string"))?;
        let n = |k: &str| {
            e.get(k)
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("light `{id}`: `{k}` must be a finite number"))
        };
        let (x, y, z, reach) = (n("x")?, n("y")?, n("z")?, n("reach")?);
        if reach <= 0.0 || z <= 0.0 {
            return Err(format!("light `{id}`: `reach` and `z` must be positive"));
        }
        let name = pc_name(id);
        if name == "forest" || !names.insert(name.clone()) {
            return Err(format!("light `{id}`: instance name `{name}` is not unique"));
        }
        lights.push(Light { id: id.to_string(), name, x, y, z, reach });
    }
    if lights.len() < MIN_LIGHTS {
        return Err(format!("scene.json has {} lights, expected at least {MIN_LIGHTS}", lights.len()));
    }
    lights.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(lights)
}

struct Dot {
    at: [f64; 2],
    rgb: [u8; 3],
    o: f64,
    s: f64,
}

/// One light's painting, placed so its dots land on their own frame pixels.
struct LightArt {
    key: String,
    at: [f64; 2],
    size: f64,
    /// Each dot's frame position, in painting order (halo first, core on top).
    frame: Vec<[f64; 2]>,
    painting: Value,
    core: usize,
    halo: usize,
}

#[derive(Default)]
struct Coverage {
    core_px: usize,
    halo_px: usize,
    stray_core_px: usize,
    stray_halo_px: usize,
}

/// Roughly how many neighbouring dabs cover a point on a `cell`-px grid (a soft dab counts about
/// half its disc), from the runtime's dot radius for a small hold: `unit / 260 * 0.65 * (0.85 +
/// 1.15 * brush)` per `brushwork.rs`, in frame pixels.
fn overlap(frame_w: u32, scale: f64, cell: f64) -> f64 {
    let radius = f64::from(frame_w) / 260.0 * 0.65 * (0.85 + 1.15 * LANTERN_BRUSH) * scale;
    (0.5 * PI * radius * radius / (cell * cell)).max(1.0)
}

/// Per-dab opacity whose `k`-fold overlap composites back to the layer's own alpha `a`.
fn dab_alpha(a: f64, k: f64) -> f64 {
    1.0 - (1.0 - a.clamp(0.0, 1.0)).powf(1.0 / k)
}

/// Every non-transparent core and halo pixel goes to the nearest light whose reach covers its
/// centre (ties: the smaller id), so no pixel is painted twice.
fn paint_lights(lights: &[Light], cores: &RgbaImage, halos: &RgbaImage) -> Result<(Vec<LightArt>, Coverage), String> {
    let (w, h) = cores.dimensions();
    let idx = |x: u32, y: u32| (y * w + x) as usize;
    let mut owner = vec![usize::MAX; (w * h) as usize];
    let mut best = vec![f64::INFINITY; (w * h) as usize];
    for (li, l) in lights.iter().enumerate() {
        let span = |c: f64, len: u32| {
            ((c - l.reach).floor().max(0.0) as u32, (c + l.reach).ceil().clamp(0.0, f64::from(len)) as u32)
        };
        let ((x0, x1), (y0, y1)) = (span(l.x, w), span(l.y, h));
        for y in y0..y1 {
            for x in x0..x1 {
                let d = (f64::from(x) + 0.5 - l.x).hypot(f64::from(y) + 0.5 - l.y);
                let i = idx(x, y);
                if d <= l.reach && d < best[i] {
                    best[i] = d;
                    owner[i] = li;
                }
            }
        }
    }

    let (k_core, k_halo) = (overlap(w, CORE_DOT_SCALE, 1.0), overlap(w, HALO_DOT_SCALE, f64::from(HALO_CELL)));
    let mut cov = Coverage::default();
    let mut cores_of: Vec<Vec<Dot>> = lights.iter().map(|_| Vec::new()).collect();
    // Per light, per halo cell: alpha sum, alpha-weighted r, g, b and centre x, y.
    let mut cells: Vec<BTreeMap<(u32, u32), [f64; 6]>> = lights.iter().map(|_| BTreeMap::new()).collect();
    for y in 0..h {
        for x in 0..w {
            let (c, hp) = (cores.get_pixel(x, y).0, halos.get_pixel(x, y).0);
            let o = owner[idx(x, y)];
            if o == usize::MAX {
                cov.stray_core_px += usize::from(c[3] > 0);
                cov.stray_halo_px += usize::from(hp[3] > 0);
                continue;
            }
            let centre = [f64::from(x) + 0.5, f64::from(y) + 0.5];
            cov.core_px += usize::from(c[3] > 0);
            if c[3] >= CORE_MIN_ALPHA {
                let o_dot = dab_alpha(f64::from(c[3]) / 255.0, k_core);
                cores_of[o].push(Dot { at: centre, rgb: [c[0], c[1], c[2]], o: o_dot, s: CORE_DOT_SCALE });
            }
            if hp[3] > 0 {
                cov.halo_px += 1;
                let a = f64::from(hp[3]);
                let add = [a, a * f64::from(hp[0]), a * f64::from(hp[1]), a * f64::from(hp[2]), a * centre[0], a * centre[1]];
                let cell = cells[o].entry((y / HALO_CELL, x / HALO_CELL)).or_insert([0.0; 6]);
                for (sum, v) in cell.iter_mut().zip(add) {
                    *sum += v;
                }
            }
        }
    }

    let (fw, fh) = (f64::from(w), f64::from(h));
    let cell_alpha = f64::from(HALO_CELL * HALO_CELL) * 255.0;
    let channel = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    let mut out = Vec::with_capacity(lights.len());
    for (li, l) in lights.iter().enumerate() {
        if cores_of[li].is_empty() {
            return Err(format!("light `{}` has no core pixels within its reach", l.id));
        }
        let halo: Vec<Dot> = cells[li]
            .values()
            .map(|&[a, r, g, b, x, y]| Dot {
                at: [x / a, y / a],
                rgb: [channel(r / a), channel(g / a), channel(b / a)],
                o: dab_alpha(a / cell_alpha, k_halo),
                s: HALO_DOT_SCALE,
            })
            .collect();
        let (halo_n, core_n) = (halo.len(), cores_of[li].len());
        let dots: Vec<Dot> = halo.into_iter().chain(std::mem::take(&mut cores_of[li])).collect();

        let half = l.reach.ceil() + 1.0;
        let origin = [l.x - half, l.y - half];
        let (mut palette, mut index) = (Vec::new(), HashMap::new());
        let (mut xs, mut ys, mut cs, mut os, mut ss) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for d in &dots {
            let c = *index.entry(d.rgb).or_insert_with(|| {
                palette.push(format!("#{:02x}{:02x}{:02x}", d.rgb[0], d.rgb[1], d.rgb[2]));
                palette.len() - 1
            });
            xs.push(round_to(d.at[0] - origin[0], 3));
            ys.push(round_to(d.at[1] - origin[1], 3));
            cs.push(c);
            os.push(round_to(d.o, 3));
            ss.push(d.s);
        }
        let key = format!("lantern_{}", l.name);
        let painting = json!({
            "picture": key, "width": 2.0 * half, "height": 2.0 * half, "palette": palette,
            "x": xs, "y": ys, "c": cs, "o": os, "s": ss, "rl": vec![2; dots.len()],
        });
        // Painting units are its own width; page units are the frame width, centred.
        out.push(LightArt {
            key,
            at: [l.x / fw - 0.5, (l.y - fh / 2.0) / fw],
            size: 2.0 * half / fw,
            frame: dots.iter().map(|d| d.at).collect(),
            painting,
            core: core_n,
            halo: halo_n,
        });
    }
    Ok((out, cov))
}

/// Two slow returning moves per light, seeded by its id (never its place in a list): a mostly
/// vertical bob and a wider wander on unrelated clocks. `[move.x, move.y, duration]`, page units.
fn drift(id: &str) -> [[f64; 3]; 2] {
    let u = |salt| hash01(id, salt);
    let bob = (0.0045 + 0.0035 * u(1), PI / 2.0 + (u(2) - 0.5) * 0.9, 6.5 + 4.0 * u(3));
    let wander = (0.0025 + 0.0025 * u(4), TAU * u(5), 11.0 + 7.0 * u(6));
    [bob, wander].map(|(a, t, d)| [a * t.cos(), a * t.sin(), round_to(d, 2)])
}

fn brushwork_pc(lights: &[Light], art: &[LightArt], forest_depth: f64) -> String {
    let mut pc = format!(
        r#"target dotwork/brushwork

/**
 * The healed forest, painted by the Brushwork image ingest from forest.png.
 */
public component Forest {{
    render Entity(label: "Forest") {{
        style {{
            painting: "forest"
            brush: {FOREST_BRUSH}
        }}
    }}
}}

/**
 * One lantern. `art` names that light's own painting: its extracted core and halo pixels.
 */
public component Lantern {{
    prop art = "lantern"

    render Entity(label: "Lantern") {{
        style {{
            painting: var(art)
            brush: {LANTERN_BRUSH}
        }}
    }}
}}

public component LanternsStudy {{
    render Book(title: "Lanterns") {{
        Scene night(name: "{SCENE}") {{
            Forest forest(at: [0, 0], size: 1, depth: {}) {{
                Effect(move: [0.0012, 0.0005], duration: 31, returns: true)
            }}
"#,
        num(forest_depth)
    );
    for (l, a) in lights.iter().zip(art) {
        pc.push_str(&format!(
            "            Lantern {}(id: \"{}\", art: \"{}\", at: [{}, {}], size: {}, depth: {}) {{\n",
            l.name, l.id, a.key, num(a.at[0]), num(a.at[1]), num(a.size), num(l.z)
        ));
        for [mx, my, d] in drift(&l.id) {
            pc.push_str(&format!(
                "                Effect(move: [{}, {}], duration: {}, returns: true)\n",
                num(mx), num(my), num(d)
            ));
        }
        pc.push_str("            }\n");
    }
    pc.push_str("        }\n    }\n}\n");
    pc
}

fn project(pc: &str, paintings: &BTreeMap<String, Value>) -> Result<DotprojArchive, String> {
    let mut p = DotprojArchive::new("lanterns", "Lanterns");
    p.manifest.engine = Some("brushwork".to_string());
    p.manifest.pc_entries.push(PcEntrypoint {
        id: "brushwork".to_string(),
        path: "brushwork.pc".to_string(),
        target: "dotwork/brushwork".to_string(),
        label: "Lanterns".to_string(),
        active: true,
    });
    p.pc_files.insert("brushwork.pc".to_string(), pc.to_string());
    for (key, painting) in paintings {
        let bytes = serde_json::to_vec(painting).map_err(|e| e.to_string())?;
        p.assets.insert(format!("paintings/{key}.json"), bytes);
    }
    Ok(p)
}

fn check_private(pc: &str, project: &DotprojArchive, dirs: &[&Path]) -> Result<(), String> {
    let manifest = serde_json::to_string(&project.manifest).map_err(|e| e.to_string())?;
    let mut needles = vec!["/Users/".to_string(), "/home/".to_string()];
    for dir in dirs {
        needles.push(dir.canonicalize().map_err(|e| e.to_string())?.display().to_string());
    }
    if needles.iter().any(|n| pc.contains(n.as_str()) || manifest.contains(n.as_str())) {
        return Err("project text names a local directory".to_string());
    }
    Ok(())
}

fn open(project: Vec<u8>) -> Result<(Arc<SessionStore>, String), String> {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
    let (sid, _, _) =
        store.open_session(OpenSessionInput { dotproj_bytes: Some(project), ..Default::default() })?;
    Ok((store, sid))
}

struct Export {
    bytes: Vec<u8>,
    packed: PackedBundle,
    book: Value,
}

/// `SessionStore` export, reopened by the canonical reader.
fn export(store: &SessionStore, sid: &str, label: &str) -> Result<Export, String> {
    let out = store.export_dotwork(sid, None, None).map_err(|e| format!("{label} export: {e}"))?;
    let packed = PackedBundle::from_bytes(&out.bytes, None, ReadLimits::default())
        .map_err(|e| format!("{label}: canonical reader refused the .dotwork: {e:?}"))?;
    if packed.bundle.runtime_class != RuntimeClass::Brushwork {
        return Err(format!("{label}: runtime class is {:?}", packed.bundle.runtime_class));
    }
    if !packed.bundle.unknown.get("portableGpu").is_some_and(|g| !g.is_null()) {
        return Err(format!("{label}: no portableGpu payload"));
    }
    let caps = packed.bundle.required_capabilities().map_err(|e| format!("{label}: capabilities: {e:?}"))?;
    if !caps.capabilities.iter().any(|c| c.as_str() == "brushwork-gpu") {
        return Err(format!("{label}: missing brushwork-gpu capability"));
    }
    let book = packed.bundle.skin.book.clone().ok_or_else(|| format!("{label}: no skin.book"))?;
    Ok(Export { bytes: out.bytes, packed, book })
}

fn holds_of(book: &Value) -> Result<&Map<String, Value>, String> {
    match book["scenes"].as_array().map(Vec::as_slice) {
        Some([scene]) => scene["holds"].as_object().ok_or_else(|| "the scene has no holds".to_string()),
        _ => Err("expected exactly one scene".to_string()),
    }
}

fn without_effects(book: &Value) -> Value {
    let mut book = book.clone();
    for scene in book["scenes"].as_array_mut().into_iter().flatten() {
        for hold in scene["holds"].as_object_mut().into_iter().flat_map(|h| h.values_mut()) {
            if let Some(h) = hold.as_object_mut() {
                h.remove("effects");
            }
        }
    }
    book
}

fn engine(book: &Value, packed: &PackedBundle, max: usize) -> Result<BrushworkEngine, String> {
    BrushworkEngine::from_book_with_assets(book, |k: &str| packed.assets.get(k).map(Vec::as_slice), max)
}

/// The instance bytes `id` drew in the latest step.
fn instances<'a>(eng: &'a BrushworkEngine, id: &str) -> Result<&'a [u8], String> {
    let idx = eng.entity_index_of(id).ok_or_else(|| format!("`{id}` is not a runtime instance"))? as u32;
    let r = eng
        .entity_ranges()
        .iter()
        .find(|r| r.entity_index == idx)
        .ok_or_else(|| format!("`{id}` drew nothing"))?;
    let first = r.first as usize * STRIDE;
    Ok(&eng.instance_bytes()[first..first + r.count as usize * STRIDE])
}

fn heads(bytes: &[u8]) -> Vec<[f64; 2]> {
    let f = |c: &[u8], o: usize| f64::from(f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]));
    bytes.chunks_exact(STRIDE).map(|c| [f(c, 8), f(c, 12)]).collect()
}

fn snapshot(eng: &mut BrushworkEngine, t: f64, (vw, vh): (f64, f64), ids: &[&str]) -> Result<Vec<Vec<[f64; 2]>>, String> {
    eng.step(t, 1.0 / 60.0, vw, vh, None, Some(0.0), false);
    ids.iter().map(|id| instances(eng, id).map(heads)).collect()
}

/// The write-back re-serializes the whole file (its own indent), so both sides go through the
/// canonical formatter (parse -> serialize). The edited file must then equal the authored one
/// with exactly the edited call site's `size` replaced: components, forest, every sibling call
/// site and every `Effect` body are identical.
fn check_isolated_pc(before: &str, after: &str, edit_id: &str, new_size: f64) -> Result<(), String> {
    let fmt = |src: &str, which: &str| {
        paperclip::format_source(src, "brushwork.pc").map_err(|e| format!("{which} brushwork.pc: {e}"))
    };
    let (before, after) = (fmt(before, "authored")?, fmt(after, "edited")?);
    let tag = format!("(id: \"{edit_id}\"");
    let mut expected: Vec<String> = before.lines().map(str::to_string).collect();
    let mut sites = expected.iter_mut().filter(|l| l.contains(&tag));
    let (Some(site), None) = (sites.next(), sites.next()) else {
        return Err(format!("expected exactly one `{edit_id}` call site in the formatted source"));
    };
    let start = site.rfind(", size: ").ok_or_else(|| format!("`{edit_id}` call site has no size"))? + 8;
    let end = start + site[start..].find([',', ')']).ok_or("unterminated size argument")?;
    let resized = format!("{}{}{}", &site[..start], paperclip::serialize::format_number(new_size), &site[end..]);
    if resized == *site {
        return Err(format!("the resize of `{edit_id}` is a no-op"));
    }
    *site = resized;
    let after: Vec<&str> = after.lines().collect();
    if after.len() != expected.len() {
        return Err(format!("formatted brushwork.pc has {} lines after the edit, expected {}", after.len(), expected.len()));
    }
    match after.iter().zip(&expected).position(|(a, e)| *a != e.as_str()) {
        Some(i) => Err(format!("brushwork.pc line {}: `{}`, expected `{}`", i + 1, after[i].trim(), expected[i].trim())),
        None => Ok(()),
    }
}

/// The edited book is the original with only the edited hold's `size` changed, to `after`.
fn compare_books(a: &Value, b: &Value, edit_id: &str, after: f64) -> Result<(), String> {
    let got = holds_of(b)?.get(edit_id).and_then(|h| h.get("size")).cloned().unwrap_or(Value::Null);
    if !got.as_f64().is_some_and(|s| (s - after).abs() <= 1e-6) {
        return Err(format!("edited hold `{edit_id}` size is {got}, expected {after}"));
    }
    let mut expected = a.clone();
    expected
        .pointer_mut("/scenes/0/holds")
        .and_then(|h| h.get_mut(edit_id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("no `{edit_id}` hold in the original book"))?
        .insert("size".to_string(), got);
    if expected == *b {
        return Ok(());
    }
    let (he, hb) = (holds_of(&expected)?, holds_of(b)?);
    if let Some(id) = he.keys().chain(hb.keys()).find(|id| he.get(*id) != hb.get(*id)) {
        let show = |h: &Map<String, Value>| h.get(id.as_str()).cloned().unwrap_or(Value::Null);
        return Err(format!("book hold `{id}`: {} -> {}", show(he), show(hb)));
    }
    let keys = a.as_object().into_iter().chain(b.as_object()).flat_map(|o| o.keys());
    let changed: BTreeSet<&String> = keys.filter(|k| expected.get(k.as_str()) != b.get(k.as_str())).collect();
    Err(format!("the edit changed book keys {changed:?}"))
}

fn prepare_output(input: &Path, output: &Path) -> Result<(), String> {
    if output.exists() {
        let mut entries = fs::read_dir(output).map_err(|e| format!("read {}: {e}", output.display()))?;
        if entries.next().is_some() {
            return Err(format!("{} is not empty", output.display()));
        }
    } else {
        fs::create_dir_all(output).map_err(|e| format!("create {}: {e}", output.display()))?;
    }
    let canon = |p: &Path| p.canonicalize().map_err(|e| format!("{}: {e}", p.display()));
    if canon(input)? == canon(output)? {
        return Err("output_dir must differ from input_dir".to_string());
    }
    Ok(())
}

fn run(input: &Path, output: &Path) -> Result<(), String> {
    prepare_output(input, output)?;
    let forest_png = read(&input.join("forest.png"))?;
    let (w, h) = decode(&forest_png, "forest.png")?.dimensions();
    let cores = decode(&read(&input.join("cores.png"))?, "cores.png")?;
    let halos = decode(&read(&input.join("halos.png"))?, "halos.png")?;
    if cores.dimensions() != (w, h) || halos.dimensions() != (w, h) {
        return Err(format!("cores.png and halos.png must match forest.png ({w}x{h})"));
    }
    let scene: Value = serde_json::from_slice(&read(&input.join("scene.json"))?)
        .map_err(|e| format!("parse scene.json: {e}"))?;
    let lights = parse_lights(&scene)?;

    // Paintings: the forest through the existing ingest, each light from its own pixels.
    let forest = image_to_brushwork_painting(&forest_png, "forest", FOREST_DOT_BUDGET)?;
    let forest_dots = forest["x"].as_array().map_or(0, Vec::len);
    let (art, cov) = paint_lights(&lights, &cores, &halos)?;
    let forest_depth = lights.iter().map(|l| l.z).fold(0.0, f64::max) + 0.05;
    let pc = brushwork_pc(&lights, &art, forest_depth);
    let mut paintings = BTreeMap::from([("forest".to_string(), forest.clone())]);
    paintings.extend(art.iter().map(|a| (a.key.clone(), a.painting.clone())));
    let max_instances = forest_dots + art.iter().map(|a| a.frame.len()).sum::<usize>() + 4096;

    // The editable project, checked to read back, then opened from its bytes on disk.
    let proj = project(&pc, &paintings)?;
    check_private(&pc, &proj, &[input, output])?;
    let proj_path = output.join("Lanterns.dotproj");
    proj.write_file(&proj_path)?;
    write(&output.join("brushwork.pc"), pc.as_bytes())?;
    let proj_bytes = read(&proj_path)?;
    let back = DotprojArchive::from_bytes(&proj_bytes)?;
    if back.manifest != proj.manifest || back.pc_files != proj.pc_files || back.assets != proj.assets {
        return Err("Lanterns.dotproj did not read back".to_string());
    }
    let (store, sid) = open(proj_bytes)?;
    let original = export(&store, &sid, "original")?;
    write(&output.join("Lanterns.dotwork"), &original.bytes)?;

    let holds = holds_of(&original.book)?;
    for (l, a) in lights.iter().zip(&art) {
        let size = holds.get(&l.id).and_then(|h| h["size"].as_f64());
        if !size.is_some_and(|s| (s - a.size).abs() <= 1e-6) {
            return Err(format!("exported hold `{}` size is {size:?}, authored {}", l.id, a.size));
        }
    }
    if original.book["backplates"].as_array().is_some_and(|b| !b.is_empty()) {
        return Err("the book carries backplate images, which would draw a second copy".to_string());
    }

    // Registration: with effects held still, every light dot lands on its own frame pixel and the
    // forest on its ingest frame, through one page transform.
    let view = (f64::from(w), f64::from(h));
    let unit = view.0.min(view.1 * 4.0 / 3.0);
    let page = |p: [f64; 2]| [view.0 / 2.0 + (p[0] / view.0 - 0.5) * unit, view.1 / 2.0 + (p[1] - view.1 / 2.0) / view.0 * unit];
    let ids: Vec<&str> = std::iter::once("forest").chain(lights.iter().map(|l| l.id.as_str())).collect();
    let mut still = engine(&without_effects(&original.book), &original.packed, max_instances)?;
    let rest = snapshot(&mut still, 0.0, view, &ids)?;
    let (pw, ph) = (forest["width"].as_f64().unwrap_or(1.0), forest["height"].as_f64().unwrap_or(1.0));
    let forest_frame: Vec<[f64; 2]> = forest["x"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(forest["y"].as_array().into_iter().flatten())
        .map(|(x, y)| [x.as_f64().unwrap_or(0.0) / pw * view.0, y.as_f64().unwrap_or(0.0) / ph * view.1])
        .collect();
    let mut reg_err = 0.0_f64;
    for (k, expected) in std::iter::once(&forest_frame).chain(art.iter().map(|a| &a.frame)).enumerate() {
        if rest[k].len() != expected.len() {
            return Err(format!("`{}` drew {} of {} dots", ids[k], rest[k].len(), expected.len()));
        }
        for (got, f) in rest[k].iter().zip(expected) {
            let e = page(*f);
            reg_err = reg_err.max((got[0] - e[0]).abs()).max((got[1] - e[1]).abs());
        }
    }
    if reg_err > REGISTRATION_TOLERANCE_PX {
        return Err(format!("registration error {reg_err:.4} px"));
    }

    // Motion: each light drifts on its own, core and halo as one; the forest barely breathes.
    let mut live = engine(&original.book, &original.packed, max_instances)?;
    let (s0, s1) = (snapshot(&mut live, 0.0, view, &ids)?, snapshot(&mut live, MOTION_T, view, &ids)?);
    let (mut shifts, mut rigid, mut forest_shift) = (Vec::new(), 0.0_f64, 0.0);
    for k in 0..ids.len() {
        let d: Vec<[f64; 2]> = s0[k].iter().zip(&s1[k]).map(|(a, b)| [b[0] - a[0], b[1] - a[1]]).collect();
        let n = d.len().max(1) as f64;
        let mean = [d.iter().map(|v| v[0]).sum::<f64>() / n, d.iter().map(|v| v[1]).sum::<f64>() / n];
        if k == 0 {
            forest_shift = mean[0].hypot(mean[1]);
            continue;
        }
        rigid = d.iter().fold(rigid, |m, v| m.max((v[0] - mean[0]).hypot(v[1] - mean[1])));
        let len = mean[0].hypot(mean[1]);
        if len < 0.05 || len > 0.02 * unit {
            return Err(format!("light `{}` moved {len:.3} px in {MOTION_T}s", ids[k]));
        }
        shifts.push(mean);
    }
    let in_step = shifts
        .iter()
        .enumerate()
        .any(|(i, a)| shifts[i + 1..].iter().any(|b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01));
    if rigid > 0.01 || in_step || forest_shift > 1.0 {
        return Err(format!(
            "motion: core/halo spread {rigid:.4} px, lights in lockstep: {in_step}, forest {forest_shift:.3} px"
        ));
    }
    let lens: Vec<f64> = shifts.iter().map(|m| m[0].hypot(m[1])).collect();
    let (min_shift, max_shift) = lens.iter().fold((f64::MAX, 0.0_f64), |(lo, hi), &v| (lo.min(v), hi.max(v)));

    // Isolated edit: one named light resized in `.pc`, saved, reopened, exported.
    let mid = lights.len() / 2;
    let (edit, edit_art) = (&lights[mid], &art[mid]);
    let new_size = round_to(edit_art.size * EDIT_SCALE, 6);
    store.dispatch_command(
        &sid,
        "brushwork.entity.transform",
        &json!({ "path": "pc/brushwork.pc", "scene": SCENE, "holdId": edit.id, "size": new_size }),
        "designer",
        None,
    )?;
    let edited_pc = store.read_pc_file(&sid, "brushwork.pc")?.ok_or("brushwork.pc vanished")?;
    check_isolated_pc(&pc, &edited_pc, &edit.id, new_size)?;
    // The edited project, saved to disk and reopened from those bytes.
    let edited_path = output.join("Lanterns-edited.dotproj");
    write(&edited_path, &store.export_dotproj(&sid, None)?)?;
    let edited_bytes = read(&edited_path)?;
    let edited_proj = DotprojArchive::from_bytes(&edited_bytes)?;
    check_private(&edited_pc, &edited_proj, &[input, output])?;
    if edited_proj.pc_files.get("brushwork.pc") != Some(&edited_pc) {
        return Err("Lanterns-edited.dotproj does not carry the edited brushwork.pc".to_string());
    }
    let (store2, sid2) = open(edited_bytes)?;
    if store2.read_pc_file(&sid2, "brushwork.pc")?.as_deref() != Some(edited_pc.as_str()) {
        return Err("the reopened project lost the edit".to_string());
    }
    let edited = export(&store2, &sid2, "edited")?;
    write(&output.join("Lanterns-edited.dotwork"), &edited.bytes)?;
    compare_books(&original.book, &edited.book, &edit.id, new_size)?;
    let mut a = engine(&original.book, &original.packed, max_instances)?;
    let mut b = engine(&edited.book, &edited.packed, max_instances)?;
    for eng in [&mut a, &mut b] {
        eng.step(2.0, 1.0 / 60.0, view.0, view.1, None, Some(0.0), false);
    }
    let named = b.entity_ids().into_iter().filter(|id| lights.iter().any(|l| l.id == *id)).count();
    if named != lights.len() {
        return Err(format!("{named} of {} named lights in the edited runtime", lights.len()));
    }
    for id in &ids {
        if (instances(&a, id)? == instances(&b, id)?) == (*id == edit.id) {
            return Err(format!("runtime bytes of `{id}` {}", if *id == edit.id { "did not change" } else { "changed" }));
        }
    }

    let (core, halo): (usize, usize) = art.iter().fold((0, 0), |(c, h), a| (c + a.core, h + a.halo));
    println!("OK Lanterns: {} named lights + forest, {w}x{h}", lights.len());
    println!("  forest: {forest_dots} dots (public ingest, budget {FOREST_DOT_BUDGET}), depth {}", num(forest_depth));
    println!(
        "  lights: {core} core + {halo} halo dots from {} core / {} halo px; dropped outside every reach: {} core / {} halo px",
        cov.core_px, cov.halo_px, cov.stray_core_px, cov.stray_halo_px
    );
    println!("  registration (effects held still): max {reg_err:.4} px");
    println!(
        "  motion over {MOTION_T}s: lights {min_shift:.2}-{max_shift:.2} px, core+halo spread {rigid:.4} px, forest {forest_shift:.3} px"
    );
    println!(
        "  edit: `{}` size {} -> {}; {} siblings + forest unchanged in formatted .pc, book and runtime after reopen",
        edit.id,
        num(edit_art.size),
        num(new_size),
        lights.len() - 1
    );
    println!(
        "  wrote Lanterns.dotproj, Lanterns-edited.dotproj, brushwork.pc, Lanterns.dotwork, Lanterns-edited.dotwork to {}",
        output.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("usage: lanterns_roundtrip <input_dir> <output_dir>");
        return ExitCode::from(2);
    };
    match run(input, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lanterns_roundtrip failed: {e}");
            ExitCode::FAILURE
        }
    }
}
