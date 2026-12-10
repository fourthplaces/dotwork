//! Native Desktop Dotwork Studio shell (macOS Metal via GPUI).
//!
//! Wraps the embeddable [`dotwork_gpui_studio::DotworkStudioView`] with:
//! - Desktop Gallery mode enabled by default (`embed_mode = false`)
//! - Native macOS menu bar (`Dotwork`, `View`, `Window`)
//! - CLI flags: `--embed` (skip Gallery, boot straight to Studio), `--server <url>`

use std::env;

use dotwork_gpui_studio::{DotworkStudioView, StudioLaunchOptions};
use gpui::{
    App, Bounds, Menu, MenuItem, WindowBounds, WindowOptions, actions, prelude::*, px, size,
};

actions!(dotwork_desktop, [Quit]);

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let embed_mode = args.iter().any(|a| a == "--embed");
    let server_url = args
        .windows(2)
        .find(|w| w[0] == "--server")
        .map(|w| w[1].clone());

    let options = StudioLaunchOptions {
        embed_mode,
        server_url,
        initial_title: None,
    };

    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus(vec![Menu {
            name: "Dotwork".into(),
            items: vec![MenuItem::action("Quit Dotwork", Quit)],
            disabled: false,
        }]);

        let bounds = Bounds::centered(None, size(px(1360.0), px(840.0)), cx);
        let opts = options.clone();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                focus: true,
                ..Default::default()
            },
            move |_, cx| cx.new(|_| DotworkStudioView::new(opts)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
