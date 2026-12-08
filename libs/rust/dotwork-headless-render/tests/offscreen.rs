//! The library paints offscreen with no window, the same every time; a painter settles, presents and
//! repaints; and the sandbox binary's `--headless` entry writes exactly what the library paints. The
//! GPU checks are skipped, with a note, on a machine with no GPU adapter; the command-line checks
//! always run. Scratch images go in Cargo's per-package target tmp dir.

use std::path::PathBuf;
use std::process::Command;

use dotwork_headless_render::{
    paint_offscreen, save_rgba, Canvas, Error, Gpu, Painter, Source, Style, DEFAULT_TARGET_FRAMES,
};

const SANDBOX: &str = env!("CARGO_BIN_EXE_dotwork-headless-render");

/// A test card: a warm-to-cool gradient with a dark disc, so the strokes have edges to follow.
fn card(width: u32, height: u32) -> Source {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = (i64::from(x) - i64::from(width / 2), i64::from(y) - i64::from(height / 2));
            let disc = dx * dx + dy * dy < i64::from(height * height / 9);
            let (r, b) = ((x * 255 / width) as u8, (y * 255 / height) as u8);
            rgba.extend_from_slice(&if disc { [r / 4, 30, 200, 255] } else { [r, 140, b, 255] });
        }
    }
    Source::from_rgba(rgba, width, height).expect("card")
}

/// A GPU, or `None` (and a note) on a machine with no adapter.
fn gpu() -> Option<Gpu> {
    match Gpu::headless() {
        Ok(gpu) => Some(gpu),
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

fn scratch(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("brushwork-{}-{name}", std::process::id()))
}

#[test]
fn paints_offscreen_with_no_window_the_same_every_time() {
    let Some(gpu) = gpu() else { return };
    let source = card(96, 64);
    let style = Style::default();
    let first = paint_offscreen(&gpu, &source, &style).expect("paint");
    assert_eq!(first.len(), 96 * 64 * 4);
    assert!(first.chunks_exact(4).all(|p| p[3] == 255), "opaque");
    let corner = &first[..4];
    assert!(first.chunks_exact(4).any(|p| p != corner), "painted, not one flat colour");
    assert!(paint_offscreen(&gpu, &source, &style).expect("again") == first, "a function of source and style");
    let framed = paint_offscreen(&gpu, &source, &Style { framed: true, ..style }).expect("framed");
    assert!(framed != first, "the frame shows");
}

#[test]
fn a_painter_settles_presents_and_repaints() {
    let Some(gpu) = gpu() else { return };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let source = card(64, 48);
    let canvas = Canvas::new(device, 64, 48);
    let mut painter = Painter::new(device, queue, Canvas::FORMAT, &source, &Style::default()).expect("painter");
    assert_eq!((painter.size(), painter.frames_painted(), painter.target_frames()), ((64, 48), 0, DEFAULT_TARGET_FRAMES));

    painter.set_target_frames(8);
    assert_eq!(painter.paint(device, queue, canvas.view()), 8);
    assert!(painter.is_settled());
    let settled = canvas.read_rgba(device, queue).expect("read back");
    painter.step_and_present(device, queue, canvas.view());
    assert_eq!(painter.frames_painted(), 8, "a settled painting only presents");
    assert!(canvas.read_rgba(device, queue).expect("read back") == settled, "the same picture");

    painter.nudge_relief(10.0);
    assert_eq!(painter.style().relief, Style::MAX_RELIEF);
    painter.nudge_relief(f32::NAN);
    assert_eq!(painter.style().relief, Style::MAX_RELIEF, "a delta that isn't a number is ignored");
    painter.set_framed(true);
    assert_eq!(painter.frames_painted(), 0, "framing repaints from the ground");
    assert_eq!(painter.paint(device, queue, canvas.view()), 8);

    let regrid = Style { grid_size: 12.0, ..*painter.style() };
    assert!(matches!(painter.set_style(regrid), Err(Error::InvalidStyle(_))), "the grid is fixed");
    let thinner = Style { paint_opacity: 0.5, ..*painter.style() };
    painter.set_style(thinner).expect("the rest may change");
    assert_eq!(painter.style().paint_opacity, 0.5);
}

#[test]
fn images_past_the_devices_limits_are_refused() {
    let Some(gpu) = gpu() else { return };
    let max = gpu.device.limits().max_texture_dimension_2d;
    let wide = Source::from_rgba(vec![0; (max as usize + 1) * 4], max + 1, 1).expect("source");
    let refused = Painter::new(&gpu.device, &gpu.queue, Canvas::FORMAT, &wide, &Style::default());
    assert!(matches!(refused, Err(Error::TooLarge(_))));
}

#[test]
fn the_sandbox_entry_writes_what_the_library_paints() {
    let Some(gpu) = gpu() else { return };
    let source = card(96, 64);
    let (input, output) = (scratch("card.png"), scratch("painted.png"));
    save_rgba(&input, source.rgba(), 96, 64).expect("card png");

    let run = Command::new(SANDBOX)
        .arg("--headless")
        .arg(&input)
        .arg(&output)
        .arg("--framed")
        .output()
        .expect("run the sandbox");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{stdout}\n{}", String::from_utf8_lossy(&run.stderr));
    assert!(stdout.contains("GPU Adapter: "), "{stdout}");
    assert!(
        stdout.contains(&format!("Rendered {DEFAULT_TARGET_FRAMES} impasto Metal compute accumulation passes at 96x64 in ")),
        "{stdout}"
    );
    assert!(stdout.contains("Saved native Metal render -> "), "{stdout}");

    let written = Source::open(&output).expect("the PNG it wrote");
    let painted = paint_offscreen(&gpu, &source, &Style { framed: true, ..Style::default() }).expect("paint");
    assert_eq!((written.width(), written.height()), (96, 64));
    assert!(written.rgba() == painted.as_slice(), "the same bytes as the library paints");
    let _ = std::fs::remove_file(&input);
    let _ = std::fs::remove_file(&output);
}

#[test]
fn the_sandbox_entry_explains_itself() {
    let help = Command::new(SANDBOX).arg("--help").output().expect("run --help");
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("usage: dotwork-brushwork <image.jpg> [--framed] | --headless <in> <out.png>"), "{text}");

    let bare = Command::new(SANDBOX).output().expect("run bare");
    assert_eq!(bare.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bare.stderr).contains("usage: dotwork-brushwork"));

    let short = Command::new(SANDBOX).args(["--headless", "only-one.png"]).output().expect("run short");
    assert_eq!(short.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&short.stderr).contains("usage: --headless <in.jpg> <out.png>"));
}
