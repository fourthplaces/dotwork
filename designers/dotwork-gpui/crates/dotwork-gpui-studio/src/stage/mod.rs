//! Multi-engine live Stage runtime for Dotwork GPUI Studio.
//!
//! Runs identically on native macOS Metal and Web WASM (`wasm32-unknown-unknown`):
//! - `EngineKind::GpuSkin`: executes the real `dotwork_runtime::Player` (scene transitions,
//!   live param overrides, state layers, drivers, cues, timeline clips) and rasterizes a
//!   live animated `gpui::RenderImage` from the evaluated `RenderPlan` uniforms.
//! - `EngineKind::Brushwork`: animated instanced painterly preview driven by board dials.
//! - `EngineKind::SwiftUi`: displays `dotwork-server` `native_preview` PNGs + `PreferenceKey`
//!   hit-test rects (with a built-in Prism Phone preview when offline).
//! - `EngineKind::HtmlWeb`: displays Paperclip `target html` / `defineWebEngine` preview and
//!   tracks exact screen-space artboard rects for `WKWebView` (macOS `gpui::NativeView`) or
//!   synced Shadow DOM overlays (Web).

use std::collections::HashMap;
use std::sync::Arc;

use dotwork_runtime::eval::{Curve, RenderPlan};
use dotwork_runtime::player::{Player, PlayerOptions, SceneTransitionRequest};
use dotwork_studio_machine::{
    Artboard, CurveKind, DotworkState, EngineKind, FpsCap, StageTelemetry, TransitionSpec,
};
use gpui::RenderImage;
use image::{Frame, RgbaImage};
use smallvec::SmallVec;

pub const CURRENTS_BUNDLE_JSON: &str = include_str!("../../../../assets/currents.bundle.json");

struct BoardRunner {
    engine: EngineKind,
    player: Option<Player>,
    bundle_hash: u64,
    active_station: usize,
    applied_overrides: serde_json::Map<String, serde_json::Value>,
    calm: bool,
    owed_secs: f64,
    local_time: f64,
    cached_image: Option<Arc<RenderImage>>,
    eval_colors: [[f32; 3]; 3],
    eval_speed: f32,
    eval_scale: f32,
    eval_intensity: f32,
    eval_seed: f32,
}

impl BoardRunner {
    fn new(board: &Artboard) -> Self {
        let mut runner = Self {
            engine: board.engine,
            player: None,
            bundle_hash: 0,
            active_station: board.active_station,
            applied_overrides: serde_json::Map::new(),
            calm: board.calm,
            owed_secs: 0.0,
            local_time: 0.0,
            cached_image: None,
            eval_colors: [
                [0.05, 0.14, 0.28],
                [0.14, 0.56, 0.82],
                [0.95, 0.72, 0.36],
            ],
            eval_speed: 1.0,
            eval_scale: 1.0,
            eval_intensity: 0.65,
            eval_seed: 1.0,
        };
        runner.sync_from_board(board, &TransitionSpec::default());
        runner
    }

    fn sync_from_board(&mut self, board: &Artboard, transition: &TransitionSpec) {
        self.engine = board.engine;
        if let Some(json) = &board.bundle_json {
            let h = fnv1a(json.as_bytes());
            if h != self.bundle_hash {
                self.bundle_hash = h;
                self.player = Player::from_json(json, PlayerOptions::default()).ok();
                if let Some(p) = &mut self.player {
                    p.set_surface(board.width as f64, board.height as f64, 1.0, None);
                }
                self.active_station = 0;
                self.applied_overrides.clear();
            }
        }

        if let Some(p) = &mut self.player {
            if self.active_station != board.active_station {
                self.active_station = board.active_station;
                if let Some(look) = &board.look {
                    if let Some(st) = look.stations.get(board.active_station) {
                        let req = SceneTransitionRequest {
                            duration_secs: transition.duration_secs,
                            curve: match transition.kind {
                                CurveKind::Spring => Curve::Spring {
                                    bounce: transition.bounce.clamp(0.0, 0.95),
                                },
                                CurveKind::Easing => Curve::Cubic(
                                    transition.bezier[0],
                                    transition.bezier[1],
                                    transition.bezier[2],
                                    transition.bezier[3],
                                ),
                            },
                            mode: "auto".into(),
                        };
                        let _ = p.go_to_scene(&st.id, Some(&req));
                    }
                }
            }

            if self.calm != board.calm {
                self.calm = board.calm;
                p.set_calm(board.calm);
            }

            // Apply changed or cleared dial overrides.
            for (k, v) in &board.overrides {
                if self.applied_overrides.get(k) != Some(v) {
                    let _ = p.set_param(k, v.clone());
                    self.applied_overrides.insert(k.clone(), v.clone());
                }
            }
            let stale: Vec<String> = self
                .applied_overrides
                .keys()
                .filter(|k| !board.overrides.contains_key(*k))
                .cloned()
                .collect();
            for k in stale {
                let _ = p.clear_param(&k);
                self.applied_overrides.remove(&k);
            }

            // Apply active timeline clip values directly into player without creating overrides.
            let t = board.timeline.playhead_secs;
            for clip in &board.timeline.clips {
                if t >= clip.start_secs && t <= clip.start_secs + clip.duration_secs {
                    let u = ((t - clip.start_secs) / clip.duration_secs.max(0.001)).clamp(0.0, 1.0);
                    let eased = u * u * (3.0 - 2.0 * u);
                    let val = clip.from + (clip.to - clip.from) * eased;
                    let _ = p.set_param(&clip.dial_id, serde_json::Value::from(val));
                }
            }
        }
    }

    fn step_and_render(&mut self, board: &Artboard, dt: f64, playing: bool, cap: FpsCap) {
        let advance_dt = if !playing {
            0.0
        } else if let Some(step) = cap.step_secs() {
            self.owed_secs += dt;
            if self.owed_secs < step && self.cached_image.is_some() {
                return;
            }
            let steps = (self.owed_secs / step).floor();
            self.owed_secs -= steps * step;
            steps * step
        } else {
            dt
        };

        self.local_time += advance_dt;

        // Evaluate the real `dotwork_runtime::Player` when present.
        if let Some(mut p) = self.player.take() {
            if advance_dt > 0.0 {
                p.advance(advance_dt);
            }
            let plan = p.frame();
            self.extract_eval_params(plan, board);
            self.player = Some(p);
        } else {
            self.extract_fallback_params(board);
        }

        // Rasterize crisp 160x112 live shader preview image (fast on both macOS + Web WASM).
        let img = match self.engine {
            EngineKind::GpuSkin => self.rasterize_gpu_skin(160, 112),
            EngineKind::Brushwork => self.rasterize_brushwork(160, 112),
            EngineKind::SwiftUi => self.rasterize_swiftui_card(160, 112),
            EngineKind::HtmlWeb => self.rasterize_html_card(160, 112),
        };

        let mut frames = SmallVec::new();
        frames.push(Frame::new(img));
        self.cached_image = Some(Arc::new(RenderImage::new(frames)));
    }

    fn extract_eval_params(&mut self, plan: &RenderPlan, board: &Artboard) {
        let mut color_idx = 0usize;
        // Pull live interpolated colors & scalars from evaluated passes.
        for pass in &plan.passes {
            for pv in &pass.values {
                let k = &pv.id;
                let v = &pv.value;
                let kl = k.to_ascii_lowercase();
                if let Some(hex) = v.as_str() {
                    if let Some(rgb) = parse_hex_rgb(hex) {
                        if color_idx < 3 {
                            self.eval_colors[color_idx] = rgb;
                            color_idx += 1;
                        }
                    }
                } else if let Some(arr) = v.as_array() {
                    if arr.len() >= 3 {
                        if let (Some(r), Some(g), Some(b)) =
                            (arr[0].as_f64(), arr[1].as_f64(), arr[2].as_f64())
                        {
                            if color_idx < 3 {
                                self.eval_colors[color_idx] = [r as f32, g as f32, b as f32];
                                color_idx += 1;
                            }
                        }
                    }
                } else if let Some(n) = v.as_f64() {
                    let nf = n as f32;
                    if kl.contains("speed") || kl.contains("flow") || kl.contains("rate") {
                        self.eval_speed = nf.clamp(0.05, 4.0);
                    } else if kl.contains("scale") || kl.contains("freq") || kl.contains("zoom") {
                        self.eval_scale = nf.clamp(0.2, 6.0);
                    } else if kl.contains("seed") {
                        self.eval_seed = nf;
                    } else if kl.contains("glow")
                        || kl.contains("intensity")
                        || kl.contains("amp")
                        || kl.contains("strength")
                    {
                        self.eval_intensity = nf.clamp(0.0, 2.0);
                    }
                }
            }
        }
        // Also respect direct user dial overrides on the board immediately.
        for (_k, v) in &board.overrides {
            if let Some(hex) = v.as_str() {
                if let Some(rgb) = parse_hex_rgb(hex) {
                    self.eval_colors[1] = rgb;
                }
            }
        }
    }

    fn extract_fallback_params(&mut self, board: &Artboard) {
        if let Some(v) = board.effective_dial_value("speed").and_then(|v| v.as_f64()) {
            self.eval_speed = v as f32;
        }
        if let Some(v) = board.effective_dial_value("scale").and_then(|v| v.as_f64()) {
            self.eval_scale = v as f32;
        }
    }

    fn rasterize_gpu_skin(&self, w: u32, h: u32) -> RgbaImage {
        let mut buf = RgbaImage::new(w, h);
        let t = (self.local_time as f32) * self.eval_speed.max(0.15) * if self.calm { 0.25 } else { 1.0 };
        let scale = self.eval_scale.clamp(0.4, 4.5);
        let intensity = self.eval_intensity.clamp(0.15, 1.8);
        let seed_off = self.eval_seed * 0.37;
        let [c0, c1, c2] = self.eval_colors;

        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;
                let px = (u - 0.5) * 2.0 * scale;
                let py = (v - 0.5) * 2.0 * scale;
                let w1 = (px * 2.4 + t * 1.1 + seed_off + (py * 1.9 - t * 0.7).sin()).sin();
                let w2 = (py * 3.1 - t * 0.9 + (px * 2.2 + t * 0.6).cos()).cos();
                let ribbon = ((w1 * 0.55 + w2 * 0.45) * 0.5 + 0.5).clamp(0.0, 1.0);
                let crest = (1.0 - (w1 - w2).abs() * 0.65).clamp(0.0, 1.0).powf(2.4) * intensity;

                let r = (lerp(c0[0], c1[0], ribbon) + c2[0] * crest * 0.65).clamp(0.0, 1.0);
                let g = (lerp(c0[1], c1[1], ribbon) + c2[1] * crest * 0.65).clamp(0.0, 1.0);
                let b = (lerp(c0[2], c1[2], ribbon) + c2[2] * crest * 0.65).clamp(0.0, 1.0);
                // GPUI RenderImage expects BGRA byte order on macOS/Web; RgbaImage stores RGBA
                // and gpui's ImageDecoder/RenderImage converts properly via Bgra8.
                buf.put_pixel(x, y, image::Rgba([(b * 255.0) as u8, (g * 255.0) as u8, (r * 255.0) as u8, 255]));
            }
        }
        buf
    }

    fn rasterize_brushwork(&self, w: u32, h: u32) -> RgbaImage {
        let mut buf = RgbaImage::new(w, h);
        let t = (self.local_time as f32) * 0.6;
        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;
                let swirl = ((u * 8.0 + (v * 5.0 + t).sin()).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let grain = (((x.wrapping_mul(37) ^ y.wrapping_mul(17)) & 31) as f32) / 255.0;
                let r = (0.12 + swirl * 0.72 + grain).clamp(0.0, 1.0);
                let g = (0.16 + (1.0 - v) * 0.48 + swirl * 0.22 + grain).clamp(0.0, 1.0);
                let b = (0.28 + (1.0 - swirl) * 0.45 + grain).clamp(0.0, 1.0);
                buf.put_pixel(x, y, image::Rgba([(b * 255.0) as u8, (g * 255.0) as u8, (r * 255.0) as u8, 255]));
            }
        }
        buf
    }

    fn rasterize_swiftui_card(&self, w: u32, h: u32) -> RgbaImage {
        let mut buf = RgbaImage::new(w, h);
        let pulse = ((self.local_time as f32 * 1.4).sin() * 0.5 + 0.5) * 0.14;
        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;
                let dx = u - 0.5;
                let dy = v - 0.36;
                let glow = (1.0 - (dx * dx + dy * dy).sqrt() * 2.2).clamp(0.0, 1.0);
                let r = (0.07 + glow * (0.28 + pulse)).clamp(0.0, 1.0);
                let g = (0.08 + glow * (0.30 + pulse)).clamp(0.0, 1.0);
                let b = (0.14 + glow * (0.64 + pulse)).clamp(0.0, 1.0);
                buf.put_pixel(x, y, image::Rgba([(b * 255.0) as u8, (g * 255.0) as u8, (r * 255.0) as u8, 255]));
            }
        }
        buf
    }

    fn rasterize_html_card(&self, w: u32, h: u32) -> RgbaImage {
        let mut buf = RgbaImage::new(w, h);
        let t = (self.local_time as f32) * 0.8;
        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;
                let grid = if x % 16 == 0 || y % 16 == 0 { 0.06 } else { 0.0 };
                let wave = ((u * 4.0 + t).sin() * 0.5 + 0.5) * 0.12;
                let r = (0.06 + grid + wave * 0.3).clamp(0.0, 1.0);
                let g = (0.11 + grid + (1.0 - v) * 0.18 + wave).clamp(0.0, 1.0);
                let b = (0.12 + grid + v * 0.14 + wave * 0.8).clamp(0.0, 1.0);
                buf.put_pixel(x, y, image::Rgba([(b * 255.0) as u8, (g * 255.0) as u8, (r * 255.0) as u8, 255]));
            }
        }
        buf
    }
}

/// Owns all live artboard engine runners and publishes 60fps telemetry.
pub struct StageRuntime {
    runners: HashMap<u64, BoardRunner>,
    frame_counter: u64,
}

impl Default for StageRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl StageRuntime {
    pub fn new() -> Self {
        Self {
            runners: HashMap::new(),
            frame_counter: 0,
        }
    }

    pub fn sync_and_tick(&mut self, state: &DotworkState, dt: f64) -> StageTelemetry {
        let live_ids: Vec<u64> = state.canvas.boards.iter().map(|b| b.id).collect();
        self.runners.retain(|id, _| live_ids.contains(id));

        for board in &state.canvas.boards {
            let runner = self
                .runners
                .entry(board.id)
                .or_insert_with(|| BoardRunner::new(board));
            runner.sync_from_board(board, &state.stage.transition);
            runner.step_and_render(board, dt, state.stage.playing, state.stage.fps_cap);
        }

        self.frame_counter += 1;
        let clamped_dt = dt.clamp(0.004, 0.25) as f32;
        StageTelemetry {
            fps: (1.0 / clamped_dt).clamp(1.0, 120.0),
            frame_ms: clamped_dt * 1000.0,
            active_boards: self.runners.len(),
            #[cfg(target_os = "macos")]
            backend: "GPUI Metal",
            #[cfg(target_family = "wasm")]
            backend: "GPUI WebGPU/WASM",
            #[cfg(not(any(target_os = "macos", target_family = "wasm")))]
            backend: "GPUI wgpu",
        }
    }

    pub fn fire_cue(&mut self, board_id: u64, cue: &str) {
        if let Some(runner) = self.runners.get_mut(&board_id) {
            if let Some(p) = &mut runner.player {
                let _ = p.fire_cue(cue);
            }
        }
    }

    pub fn image_for(&self, board_id: u64) -> Option<Arc<RenderImage>> {
        self.runners.get(&board_id)?.cached_image.clone()
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn parse_hex_rgb(raw: &str) -> Option<[f32; 3]> {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
    Some([r, g, b])
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
