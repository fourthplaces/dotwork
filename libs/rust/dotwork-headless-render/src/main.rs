//! The Brushwork sandbox: the dotwork-brushwork library behind its original command line.
//!
//! ```text
//! dotwork-brushwork <image.jpg> [--framed]          paint in a window (the `window` feature, on by default)
//! dotwork-brushwork --headless <in> <out.png> [--framed]   paint offscreen, no window, and save a PNG
//! dotwork-brushwork --help
//! ```

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use dotwork_headless_render::{headless_adapter, save_rgba, Canvas, Gpu, Painter, Source, Style};

const USAGE: &str = "usage: dotwork-brushwork <image.jpg> [--framed] | --headless <in> <out.png>";
const HEADLESS_USAGE: &str = "usage: --headless <in.jpg> <out.png>";
const HELP: &str = "\
Brushwork sandbox: paints an image with wgpu compute strokes, Kubelka-Munk pigment mixing and
impasto relief lighting (Metal on Apple).

usage: dotwork-brushwork <image.jpg> [--framed] | --headless <in> <out.png>

  <image.jpg>                 paint the image in a window (needs the `window` feature, on by default)
  --headless <in> <out.png>   paint offscreen with no window and save the painting as a PNG
  --framed                    add the deckled paper frame
  --help                      show this

Images wider than 1280 pixels are scaled to fit 1280 x 960.
In the window: R repaints, F frames or unframes, [ and ] lower and raise the relief, Esc quits.";

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Help,
    Headless { input: PathBuf, output: PathBuf, framed: bool },
    Window { input: PathBuf, framed: bool },
}

/// The arguments (program name first) as the sandbox has always read them: `--framed` anywhere,
/// other `--` flags ignored, `--headless <in> <out.png>`, else `<image>` for the window. `--help`
/// asks for the help. A usage line when they don't make a command.
fn parse(args: &[String]) -> Result<Mode, &'static str> {
    let flag = |name: &str| args.iter().skip(1).any(|a| a == name);
    let positional: Vec<&str> = args.iter().skip(1).map(String::as_str).filter(|a| !a.starts_with("--")).collect();
    let framed = flag("--framed");
    if flag("--help") {
        return Ok(Mode::Help);
    }
    if flag("--headless") {
        return match positional.as_slice() {
            [input, output, ..] => Ok(Mode::Headless { input: PathBuf::from(*input), output: PathBuf::from(*output), framed }),
            _ => Err(HEADLESS_USAGE),
        };
    }
    match positional.first() {
        Some(input) => Ok(Mode::Window { input: PathBuf::from(*input), framed }),
        None => Err(USAGE),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match parse(&args) {
        Ok(Mode::Help) => println!("{HELP}"),
        Ok(Mode::Headless { input, output, framed }) => run_headless(&input, &output, framed),
        Ok(Mode::Window { input, framed }) => window::run(input, framed),
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    }
}

/// Paint offscreen with no window and save a PNG, reporting the adapter and the time taken.
fn run_headless(input: &Path, output: &Path, framed: bool) {
    let source = Source::open(input).expect("failed to open input image");
    let adapter = headless_adapter().expect("no GPU adapter found");
    let info = adapter.get_info();
    println!("GPU Adapter: {} ({:?})", info.name, info.backend);
    let gpu = Gpu::open(&adapter).expect("failed to open GPU device");
    let (w, h) = (source.width(), source.height());
    let canvas = Canvas::new(&gpu.device, w, h);

    let style = Style { framed, ..Style::default() };
    let t0 = Instant::now();
    let mut painter =
        Painter::new(&gpu.device, &gpu.queue, Canvas::FORMAT, &source, &style).expect("failed to set up the painter");
    let steps = painter.paint(&gpu.device, &gpu.queue, canvas.view());
    gpu.wait();
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Rendered {steps} impasto Metal compute accumulation passes at {w}x{h} in {ms:.1} ms ({:.2} ms/frame)",
        ms / f64::from(steps)
    );

    let pixels = canvas.read_rgba(&gpu.device, &gpu.queue).expect("failed to read back the render");
    save_rgba(output, &pixels, w, h).expect("failed to save PNG");
    println!("Saved native Metal render -> {}", output.display());
}

#[cfg(feature = "window")]
mod window {
    use std::path::PathBuf;
    use std::sync::Arc;

    use dotwork_headless_render::{request_adapter, wgpu, Gpu, Painter, Source, Style};
    use winit::application::ApplicationHandler;
    use winit::event::{ElementState, KeyEvent, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::keyboard::{KeyCode, PhysicalKey};
    use winit::window::{Window, WindowId};

    /// How far `[` and `]` move the relief.
    const RELIEF_STEP: f32 = 0.05;

    /// Paint `input` in a window until it closes.
    pub fn run(input: PathBuf, framed: bool) {
        let event_loop = EventLoop::new().expect("event loop");
        let mut app = App { input, framed, session: None };
        event_loop.run_app(&mut app).expect("run app");
    }

    /// The open window and what paints into it.
    struct Session {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
        painter: Painter,
        gpu: Gpu,
        window: Arc<Window>,
    }

    struct App {
        input: PathBuf,
        framed: bool,
        session: Option<Session>,
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.session.is_some() {
                return;
            }
            let source = Source::open(&self.input).expect("failed to open input image");
            let (w, h) = (source.width(), source.height());
            let attrs = Window::default_attributes()
                .with_title("Dotwork Brushwork — Native Metal (R: Repaint, F: Frame, [/]: Relief)")
                .with_inner_size(winit::dpi::LogicalSize::new(w.min(1200), h.min(840)));
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));

            let instance = dotwork_headless_render::instance();
            let surface = instance.create_surface(window.clone()).expect("create Metal surface");
            let adapter = request_adapter(&instance, Some(&surface)).expect("no adapter");
            let info = adapter.get_info();
            println!("Interactive GPU: {} ({:?})", info.name, info.backend);
            let gpu = Gpu::open(&adapter).expect("device");

            let caps = surface.get_capabilities(&adapter);
            let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(caps.formats[0]);
            let size = window.inner_size();
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode: wgpu::PresentMode::AutoVsync,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            };
            surface.configure(&gpu.device, &config);

            let style = Style { framed: self.framed, ..Style::default() };
            let painter =
                Painter::new(&gpu.device, &gpu.queue, format, &source, &style).expect("failed to set up the painter");
            self.session = Some(Session { surface, config, painter, gpu, window });
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(size) => {
                    if let Some(s) = &mut self.session {
                        if size.width > 0 && size.height > 0 {
                            s.config.width = size.width;
                            s.config.height = size.height;
                            s.surface.configure(&s.gpu.device, &s.config);
                        }
                    }
                }
                WindowEvent::KeyboardInput {
                    event: KeyEvent { physical_key: PhysicalKey::Code(code), state: ElementState::Pressed, .. },
                    ..
                } => {
                    if let Some(s) = &mut self.session {
                        match code {
                            KeyCode::Escape => event_loop.exit(),
                            KeyCode::KeyR => s.painter.reset(),
                            KeyCode::KeyF => {
                                let framed = !s.painter.style().framed;
                                s.painter.set_framed(framed);
                            }
                            KeyCode::BracketRight => s.painter.nudge_relief(RELIEF_STEP),
                            KeyCode::BracketLeft => s.painter.nudge_relief(-RELIEF_STEP),
                            _ => {}
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    if let Some(s) = &mut self.session {
                        if let Ok(frame) = s.surface.get_current_texture() {
                            let view = frame.texture.create_view(&Default::default());
                            s.painter.step_and_present(&s.gpu.device, &s.gpu.queue, &view);
                            frame.present();
                        }
                        s.window.request_redraw();
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(not(feature = "window"))]
mod window {
    use std::path::PathBuf;

    /// Built without winit: say how to paint instead.
    pub fn run(_input: PathBuf, _framed: bool) {
        eprintln!(
            "This dotwork-brushwork was built without its `window` feature. Paint offscreen with \
             --headless <in> <out.png>, or build with --features window."
        );
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Result<Mode, &'static str> {
        let args: Vec<String> =
            std::iter::once("dotwork-brushwork").chain(line.split_whitespace()).map(str::to_owned).collect();
        parse(&args)
    }

    fn headless(input: &str, output: &str, framed: bool) -> Result<Mode, &'static str> {
        Ok(Mode::Headless { input: input.into(), output: output.into(), framed })
    }

    #[test]
    fn reads_the_arguments_the_sandbox_always_has() {
        assert_eq!(parse_line("--headless in.jpg out.png"), headless("in.jpg", "out.png", false));
        assert_eq!(parse_line("--framed --headless in.jpg out.png"), headless("in.jpg", "out.png", true));
        assert_eq!(parse_line("in.jpg --headless out.png --framed"), headless("in.jpg", "out.png", true), "flags go anywhere");
        assert_eq!(parse_line("--headless a.jpg b.png c.png"), headless("a.jpg", "b.png", false), "extra paths are ignored");
        assert_eq!(parse_line("photo.jpg"), Ok(Mode::Window { input: "photo.jpg".into(), framed: false }));
        assert_eq!(
            parse_line("--verbose photo.jpg --framed"),
            Ok(Mode::Window { input: "photo.jpg".into(), framed: true }),
            "unknown flags are ignored"
        );
        assert_eq!(parse_line("--headless in.jpg"), Err(HEADLESS_USAGE));
        assert_eq!(parse_line(""), Err(USAGE));
        assert_eq!(parse_line("--help"), Ok(Mode::Help));
        assert_eq!(parse_line("photo.jpg --help"), Ok(Mode::Help));
        assert!(HELP.contains(USAGE));
    }
}
