//! `dotwork preview --metal` / `--diff`: native Apple Metal preview helper & cross-backend
//! golden pixel parity verification.

use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;

use dotwork_compiler::export::Remix;
use image::{GenericImageView, ImageBuffer, Rgba};
use serde_json::json;

use crate::exit;
use crate::render_cmd::{execute_render, RenderArgs};

const PREVIEW_USAGE: &str = "\
Usage:
  dotwork preview <file.dotwork> --metal [--ws <ws://...>] [--scene <name>] [--storyboard <0..1>] [--headless] [--width <px>] [--height <px>] [--frames <n>] [--out <file.png>]
  dotwork preview <file.dotwork> --diff [--width <px>] [--height <px>] [--frames <n>] [--out-diff <file.png>] [--json]

Options:
  --metal              Launch native Apple Metal preview (`dotwork-metal-preview`) or render headlessly
  --diff               Render both Apple Metal and wgpu reference and compute pixel parity metrics
  --headless           Render offscreen without opening a window
  --ws <url>           Optional Studio WebSocket URL for live Metal hot reload
  --scene <name>       Initial scene name (for Brushwork bundles)
  --storyboard <0..1>  Initial normalized storyboard driver position [0..1]
  --width <px>         Viewport width in pixels (default: 1200 interactive, 512 headless, 256 --diff)
  --height <px>        Viewport height in pixels (default: 760 interactive, 512 headless, 256 --diff)
  --frames <n>         Number of fixed-timestep frames to advance (default: 1)
  --out <file.png>     Write rendered Metal frame PNG
  --out-diff <png>     Write 16x amplified visual diff PNG (--diff mode)
  --json               Emit structured JSON output";

#[derive(Debug, Clone)]
pub struct DiffMetrics {
    pub width: u32,
    pub height: u32,
    pub total_pixels: u64,
    pub pixels_within_1: u64,
    pub pct_within_1: f64,
    pub max_channel_delta: u8,
    pub mean_abs_delta: f64,
}

/// Computes per-pixel RGB/RGBA parity metrics between two same-sized images and optionally
/// constructs a 16x amplified visual diff image.
pub fn compute_image_diff(
    a: &image::DynamicImage,
    b: &image::DynamicImage,
) -> Result<(DiffMetrics, ImageBuffer<Rgba<u8>, Vec<u8>>), String> {
    let (w, h) = a.dimensions();
    if b.dimensions() != (w, h) {
        return Err(format!(
            "Image dimension mismatch: Metal is {}x{}, reference is {}x{}.",
            w,
            h,
            b.width(),
            b.height()
        ));
    }
    let ra = a.to_rgba8();
    let rb = b.to_rgba8();
    let mut diff_img = ImageBuffer::new(w, h);
    let total_pixels = u64::from(w) * u64::from(h);
    let mut pixels_within_1 = 0u64;
    let mut max_delta = 0u8;
    let mut sum_delta = 0u64;

    for y in 0..h {
        for x in 0..w {
            let pa = ra.get_pixel(x, y);
            let pb = rb.get_pixel(x, y);
            let dr = pa[0].abs_diff(pb[0]);
            let dg = pa[1].abs_diff(pb[1]);
            let db = pa[2].abs_diff(pb[2]);
            let da = pa[3].abs_diff(pb[3]);
            let pmax = dr.max(dg).max(db).max(da);
            if pmax <= 1 {
                pixels_within_1 += 1;
            }
            if pmax > max_delta {
                max_delta = pmax;
            }
            sum_delta += u64::from(dr) + u64::from(dg) + u64::from(db) + u64::from(da);
            diff_img.put_pixel(
                x,
                y,
                Rgba([
                    dr.saturating_mul(16),
                    dg.saturating_mul(16),
                    db.saturating_mul(16),
                    255,
                ]),
            );
        }
    }

    let pct_within_1 = if total_pixels > 0 {
        (pixels_within_1 as f64 / total_pixels as f64) * 100.0
    } else {
        100.0
    };
    let mean_abs_delta = if total_pixels > 0 {
        sum_delta as f64 / (total_pixels as f64 * 4.0)
    } else {
        0.0
    };
    Ok((
        DiffMetrics {
            width: w,
            height: h,
            total_pixels,
            pixels_within_1,
            pct_within_1,
            max_channel_delta: max_delta,
            mean_abs_delta,
        },
        diff_img,
    ))
}

#[cfg(target_os = "macos")]
fn find_swift_package_dir(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let cand = dir.join("libs/swift/Package.swift");
        if cand.is_file() {
            return Some(dir.join("libs/swift"));
        }
        cur = dir.parent();
    }
    None
}

#[cfg(target_os = "macos")]
fn resolve_metal_preview_command() -> Result<(String, Vec<String>), String> {
    if let Ok(explicit) = std::env::var("DOTWORK_METAL_PREVIEW_BIN") {
        let p = PathBuf::from(&explicit);
        if p.is_file() {
            return Ok((explicit, Vec::new()));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("dotwork-metal-preview");
            if sibling.is_file() {
                return Ok((sibling.to_string_lossy().into_owned(), Vec::new()));
            }
        }
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let swift_pkg = find_swift_package_dir(&cwd).ok_or_else(|| {
        "Could not locate `dotwork-metal-preview` binary or `libs/swift/Package.swift`.".to_string()
    })?;
    for profile in ["release", "debug"] {
        let bin = swift_pkg.join(".build").join(profile).join("dotwork-metal-preview");
        if bin.is_file() {
            return Ok((bin.to_string_lossy().into_owned(), Vec::new()));
        }
    }
    Ok((
        "swift".to_string(),
        vec![
            "run".to_string(),
            "--package-path".to_string(),
            swift_pkg.to_string_lossy().into_owned(),
            "dotwork-metal-preview".to_string(),
        ],
    ))
}

fn run_metal_helper(
    bundle: &Path,
    width: Option<u32>,
    height: Option<u32>,
    frames: u32,
    headless: bool,
    out_png: Option<&Path>,
    ws_url: Option<&str>,
    scene: Option<&str>,
    storyboard: Option<f64>,
) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (bundle, width, height, frames, headless, out_png, ws_url, scene, storyboard);
        return Err("`dotwork preview --metal` requires macOS with Apple Metal.".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let (bin, mut args) = resolve_metal_preview_command()?;
        args.push("--bundle".to_string());
        args.push(bundle.to_string_lossy().into_owned());
        if let Some(w) = width {
            args.push("--width".to_string());
            args.push(w.to_string());
        }
        if let Some(h) = height {
            args.push("--height".to_string());
            args.push(h.to_string());
        }
        args.push("--frames".to_string());
        args.push(frames.to_string());
        if headless || out_png.is_some() {
            args.push("--headless".to_string());
        }
        if let Some(out) = out_png {
            args.push("--out".to_string());
            args.push(out.to_string_lossy().into_owned());
        }
        if let Some(ws) = ws_url {
            args.push("--ws".to_string());
            args.push(ws.to_string());
        }
        if let Some(sc) = scene {
            args.push("--scene".to_string());
            args.push(sc.to_string());
        }
        if let Some(sb) = storyboard {
            args.push("--storyboard".to_string());
            args.push(sb.to_string());
        }
        let mut cmd = Command::new(&bin);
        cmd.args(&args);
        if Path::new("/Applications/Xcode.app/Contents/Developer").is_dir()
            && std::env::var_os("DEVELOPER_DIR").is_none()
        {
            cmd.env("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer");
        }
        let output = cmd
            .output()
            .map_err(|e| format!("Failed to spawn `{bin}`: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("dotwork-metal-preview failed: {}", stderr.trim()));
        }
        Ok(())
    }
}

pub fn run_preview_cli(args: &[String]) -> u8 {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{PREVIEW_USAGE}");
        return exit::DONE;
    }

    let mut input: Option<PathBuf> = None;
    let mut _metal = false;
    let mut diff = false;
    let mut headless = false;
    let mut json_out = false;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut frames: u32 = 1;
    let mut out_png: Option<PathBuf> = None;
    let mut out_diff: Option<PathBuf> = None;
    let mut ws_url: Option<String> = None;
    let mut scene: Option<String> = None;
    let mut storyboard: Option<f64> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--metal" => _metal = true,
            "--diff" => diff = true,
            "--headless" => headless = true,
            "--json" => json_out = true,
            "--width" => {
                i += 1;
                width = args.get(i).and_then(|s| s.parse().ok());
            }
            "--height" => {
                i += 1;
                height = args.get(i).and_then(|s| s.parse().ok());
            }
            "--frames" => {
                i += 1;
                frames = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(1).max(1);
            }
            "--out" => {
                i += 1;
                out_png = args.get(i).map(PathBuf::from);
            }
            "--out-diff" => {
                i += 1;
                out_diff = args.get(i).map(PathBuf::from);
            }
            "--ws" => {
                i += 1;
                ws_url = args.get(i).cloned();
            }
            "--scene" => {
                i += 1;
                scene = args.get(i).cloned();
            }
            "--storyboard" => {
                i += 1;
                storyboard = args.get(i).and_then(|s| s.parse().ok());
            }
            flag if flag.starts_with('-') => {
                eprintln!("Unknown flag \"{flag}\".\n\n{PREVIEW_USAGE}");
                return exit::USAGE;
            }
            pos => {
                if input.is_none() {
                    input = Some(PathBuf::from(pos));
                }
            }
        }
        i += 1;
    }

    let Some(bundle_path) = input else {
        eprintln!("Missing <file.dotwork> argument.\n\n{PREVIEW_USAGE}");
        return exit::USAGE;
    };
    if !bundle_path.is_file() {
        eprintln!("Bundle not found: {}", bundle_path.display());
        return exit::COMMAND_ERROR;
    }

    if diff {
        let w = width.unwrap_or(256);
        let h = height.unwrap_or(256);
        let tmp_dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Failed to create temp dir: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        let metal_png = tmp_dir.path().join("metal.png");
        if let Err(e) = run_metal_helper(
            &bundle_path,
            Some(w),
            Some(h),
            frames,
            true,
            Some(&metal_png),
            None,
            scene.as_deref(),
            storyboard,
        ) {
            eprintln!("{e}");
            return exit::COMMAND_ERROR;
        }
        let ref_png = tmp_dir.path().join("ref.png");
        let render_args = RenderArgs {
            input: bundle_path.clone(),
            out: ref_png.clone(),
            width: Some(w),
            height: Some(h),
            // `render_cmd` advances `step * (1/60)` from `time` when `frames > 1`; keep `time = 0.0`
            // so Metal and wgpu step identical frames `0..frames-1` in lockstep.
            time: 0.0,
            frames: Some(frames),
            spices: None,
            remix: Remix::default(),
        };
        let (_, ref_png_bytes) = match execute_render(&render_args) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Reference headless wgpu render failed: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        let img_metal = match image::open(&metal_png) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("Failed to decode Metal PNG: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        let img_ref = match image::load_from_memory(&ref_png_bytes) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("Failed to decode reference PNG: {e}");
                return exit::COMMAND_ERROR;
            }
        };
        let (metrics, diff_img) = match compute_image_diff(&img_metal, &img_ref) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{e}");
                return exit::COMMAND_ERROR;
            }
        };
        if let Some(diff_path) = out_diff.as_deref() {
            if let Err(e) = diff_img.save(diff_path) {
                eprintln!("Failed to save diff PNG {}: {e}", diff_path.display());
                return exit::COMMAND_ERROR;
            }
        }
        let passed = metrics.pct_within_1 >= 99.9 && metrics.max_channel_delta <= 2;
        if json_out {
            println!(
                "{}",
                json!({
                    "ok": passed,
                    "bundle": bundle_path.display().to_string(),
                    "width": metrics.width,
                    "height": metrics.height,
                    "frames": frames,
                    "totalPixels": metrics.total_pixels,
                    "pixelsWithin1": metrics.pixels_within_1,
                    "pctWithin1": metrics.pct_within_1,
                    "maxChannelDelta": metrics.max_channel_delta,
                    "meanAbsDelta": metrics.mean_abs_delta,
                    "diffImage": out_diff.as_ref().map(|p| p.display().to_string()),
                })
            );
        } else {
            println!(
                "Metal vs reference parity ({}x{}, frames={frames}): {:.3}% pixels <= 1/255, max Δ = {}/255, mean Δ = {:.4} [{}]",
                metrics.width,
                metrics.height,
                metrics.pct_within_1,
                metrics.max_channel_delta,
                metrics.mean_abs_delta,
                if passed { "PASS" } else { "DIFF" }
            );
        }
        return if passed {
            exit::DONE
        } else {
            exit::COMMAND_ERROR
        };
    }

    let eff_w = width.unwrap_or(if headless || out_png.is_some() { 512 } else { 1200 });
    let eff_h = height.unwrap_or(if headless || out_png.is_some() { 512 } else { 760 });
    match run_metal_helper(
        &bundle_path,
        width.or(if headless || out_png.is_some() { Some(512) } else { None }),
        height.or(if headless || out_png.is_some() { Some(512) } else { None }),
        frames,
        headless,
        out_png.as_deref(),
        ws_url.as_deref(),
        scene.as_deref(),
        storyboard,
    ) {
        Ok(()) => {
            if json_out {
                println!(
                    "{}",
                    json!({
                        "ok": true,
                        "bundle": bundle_path.display().to_string(),
                        "width": eff_w,
                        "height": eff_h,
                        "frames": frames,
                        "out": out_png.as_ref().map(|p| p.display().to_string()),
                    })
                );
            }
            exit::DONE
        }
        Err(e) => {
            eprintln!("{e}");
            exit::COMMAND_ERROR
        }
    }
}
