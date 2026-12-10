//! Embeddable WebAssembly Dotwork Studio shell (`wasm32-unknown-unknown`).
//!
//! Renders the exact same [`dotwork_gpui_studio::DotworkStudioView`] as Desktop, locked to
//! `embed_mode = true` (zero Gallery chrome) so it drops cleanly into any web host page,
//! iframe, or `/studio-gpui/` route served by `dotwork-server`.

use dotwork_gpui_studio::StudioLaunchOptions;

#[cfg(target_family = "wasm")]
use dotwork_gpui_studio::DotworkStudioView;
#[cfg(target_family = "wasm")]
use gpui::{App, WindowOptions, prelude::*};
#[cfg(target_family = "wasm")]
use wasm_bindgen::prelude::*;

/// Mount the embeddable Dotwork GPUI Studio into the page's GPUI WebGPU/WebGL2 canvas.
#[cfg(target_family = "wasm")]
#[wasm_bindgen]
pub fn mount_dotwork_studio(server_url: Option<String>, title: Option<String>) {
    gpui_platform::web_init();
    let options = StudioLaunchOptions {
        embed_mode: true,
        server_url,
        initial_title: title,
    };
    gpui_platform::single_threaded_web().run(move |cx: &mut App| {
        let opts = options.clone();
        cx.open_window(WindowOptions::default(), move |_, cx| {
            cx.new(|_| DotworkStudioView::new(opts))
        })
        .detach_and_log_err(cx);
    });
}

/// Default `wasm_bindgen(start)` entrypoint when loaded directly via `<script type="module">`.
#[cfg(target_family = "wasm")]
#[wasm_bindgen(start)]
pub fn start() {
    let server_url = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .and_then(|search| {
            search
                .trim_start_matches('?')
                .split('&')
                .find_map(|pair| pair.strip_prefix("server=").map(str::to_string))
        });
    mount_dotwork_studio(server_url, None);
}

/// Non-WASM smoke check so `cargo test --workspace` exercises the web crate on host builds too.
#[cfg(not(target_family = "wasm"))]
pub fn embed_launch_options(server_url: Option<String>) -> StudioLaunchOptions {
    StudioLaunchOptions {
        embed_mode: true,
        server_url,
        initial_title: Some("Dotwork Studio · Embed".into()),
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn web_shell_always_uses_embed_mode() {
        let opts = embed_launch_options(Some("http://127.0.0.1:4173".into()));
        assert!(opts.embed_mode);
        assert_eq!(opts.server_url.as_deref(), Some("http://127.0.0.1:4173"));
    }
}
