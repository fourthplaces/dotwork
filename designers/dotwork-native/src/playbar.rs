//! The playback bar: a glass pill floating over the bottom of the plane, like QuickTime's. Play
//! and pause for every canvas, the zoom steps, the frame rate, and the timeline's switch.

use gpui::{AnyElement, App, Context, Pixels, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{ButtonBezel, ControlSize, glass, native_button, native_label, native_popup};

use crate::project::Project;
use crate::stage::Cap;

/// The frame rates a canvas can draw at, as the popup lists them.
pub const CAPS: &[(&str, Cap)] = &[("Live", Cap::Live), ("24 fps", Cap::Fps(24)), ("12 fps", Cap::Fps(12))];

const HEIGHT: f32 = 44.;
/// Room between the bar and the plane's edges.
const MARGIN: f32 = 18.;
/// Room the plane keeps clear at its bottom so a fitted canvas isn't under the bar.
pub const CLEARANCE: f32 = MARGIN + HEIGHT;
const BUTTON: f32 = 28.;
const ZOOM_SLOT: f32 = 44.;
const CAP_SLOT: f32 = 92.;
const INSET: f32 = 10.;
const DIVIDER_HEIGHT: f32 = 20.;
/// Room on each side of a divider, on top of the bar's own gap.
const DIVIDER_GAP: f32 = 4.;

impl Project {
    /// Play or pause every canvas.
    pub fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        self.playing = !self.playing;
        for stage in self.boards.iter().filter_map(|b| b.stage.as_ref()) {
            let mut stage = stage.borrow_mut();
            if self.playing { stage.player.play() } else { stage.player.pause() }
            stage.touch();
        }
        cx.notify();
    }

    /// Draw every canvas at the frame rate at `index` of `CAPS`.
    fn set_cap(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((_, cap)) = CAPS.get(index) else { return };
        self.cap = index;
        for stage in self.boards.iter().filter_map(|b| b.stage.as_ref()) {
            stage.borrow_mut().set_cap(*cap);
        }
        cx.notify();
    }

    /// The bar, centred between `left` and `right` (the sidebar and the inspector), above the
    /// timeline when that's open.
    pub fn playbar_element(&self, left: Pixels, right: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let canvases = !self.boards.is_empty();
        let on = |f: fn(&mut Project, &mut Context<Project>)| {
            let this = this.clone();
            move |cx: &mut App| {
                this.update(cx, f).ok();
            }
        };
        let divider = || div().flex_none().w(px(1.)).h(px(DIVIDER_HEIGHT)).mx(px(DIVIDER_GAP)).bg(system_color(SystemColor::Separator));
        let set_cap = this.clone();
        div()
            .absolute()
            .bottom(px(MARGIN + self.timeline_px()))
            .left(left + px(MARGIN))
            .right(right + px(MARGIN))
            .flex()
            .justify_center()
            .child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(HEIGHT))
                    .px(px(INSET))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().absolute().inset_0().child(glass("playbar-glass").frosting_desktop().corner_radius(px(HEIGHT / 2.))))
                    .child(slot(BUTTON, bar_button("playpause", if self.playing { "pause.fill" } else { "play.fill" }, canvases, on(|p, cx| p.toggle_playback(cx)))))
                    .child(slot(BUTTON, bar_button("zoom-out", "minus.magnifyingglass", canvases, on(|p, cx| p.zoom_step(false, cx)))))
                    .child(slot(
                        ZOOM_SLOT,
                        native_label("zoom-value", &format!("{:.0}%", self.view.zoom * 100.))
                            .font_size(px(crate::text::CALLOUT))
                            .tabular(true)
                            .disabled(!canvases)
                            .align(native_gpui::LabelAlign::Center)
                            .into_any_element(),
                    ))
                    .child(slot(BUTTON, bar_button("zoom-in", "plus.magnifyingglass", canvases, on(|p, cx| p.zoom_step(true, cx)))))
                    .child(divider())
                    .child(slot(
                        CAP_SLOT,
                        native_popup("cap", self.cap)
                            .enabled(canvases)
                            .items(CAPS.iter().map(|(label, _)| *label))
                            .control_size(ControlSize::Small)
                            .on_change(move |i, _, cx| {
                                let i = *i;
                                set_cap.update(cx, |p, cx| p.set_cap(i, cx)).ok();
                            })
                            .into_any_element(),
                    ))
                    .child(divider())
                    .child(slot(BUTTON, bar_button("timeline", "timeline.selection", self.selected.is_some(), on(|p, cx| p.toggle_timeline(cx))))),
            )
            .into_any_element()
    }
}

/// A fixed-width slot, so a native control keeps its size inside a flex row.
fn slot(width: f32, child: AnyElement) -> AnyElement {
    div().flex_none().w(px(width)).h(px(BUTTON)).flex().items_center().justify_center().child(child).into_any_element()
}

/// A borderless symbol button for the bar.
fn bar_button(id: &'static str, symbol: &str, enabled: bool, click: impl Fn(&mut App) + 'static) -> AnyElement {
    native_button(id, "")
        .enabled(enabled)
        .symbol(symbol)
        .bezel_style(ButtonBezel::Toolbar)
        // The glass bar is already the container; no box per icon until hover.
        .border_on_hover(true)
        .square(BUTTON)
        .on_click(move |_, _, cx| click(cx))
        .into_any_element()
}
