//! The plane as the window draws it: every canvas at its place, the selection's ring, panning
//! and zooming, and what an empty canvas or an empty plane shows. The math is in `plane.rs`.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use native_gpui::tokens::{SystemColor, system_color};
use native_gpui::{native_button, native_label};

use crate::canvas::metal_canvas;
use crate::plane::{self, Board, TITLE_ROOM, View, extent, intersects};
use crate::project::Project;
use crate::{navigator, playbar};

impl Project {
    /// The plane: a pannable, zoomable field with each artboard's live canvas on it.
    pub fn plane_element(
        &mut self,
        window: &mut Window,
        left: gpui::Pixels,
        right: gpui::Pixels,
        top: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        let size = (f32::from(viewport.width - left - right), f32::from(viewport.height));
        self.plane = (f32::from(left), size);
        if self.fit_mode && size.0 > 100. && !self.boards.is_empty() {
            // Clear the toolbar at the top and the playback bar at the bottom.
            self.view = View::fit(extent(&self.boards), size, (f32::from(top), playbar::CLEARANCE + self.timeline_px()));
        }
        let screen = [0., 0., size.0, size.1];
        if let Some(nav) = &self.navigator {
            let shapes = self.boards.iter().enumerate().map(|(i, b)| navigator::Shape {
                world: b.world,
                filled: b.stage.is_some(),
                selected: Some(i) == self.selected,
            });
            let (origin, zoom) = (self.view.origin, self.view.zoom);
            nav.show(navigator::Picture {
                shapes: shapes.collect(),
                viewport: [origin.0, origin.1, size.0 / zoom, size.1 / zoom],
                active: window.is_window_active(),
            });
        }
        // Accent while the window is key, like a selection in any Mac list.
        let accent = system_color(if window.is_window_active() { SystemColor::ControlAccent } else { SystemColor::SecondaryLabel });

        let mut out = div()
            .id("plane")
            .absolute()
            .top_0()
            .bottom_0()
            .left(left)
            .right(right)
            .overflow_hidden()
            .child(div().absolute().inset_0().child(native_gpui::material("plane-bg", native_gpui::Material::WindowBackground)))
            .on_scroll_wheel(cx.listener(|this, e: &gpui::ScrollWheelEvent, _, cx| {
                let (dx, dy) = match e.delta {
                    gpui::ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y)),
                    gpui::ScrollDelta::Lines(d) => (d.x * 20., d.y * 20.),
                };
                this.fit_mode = false;
                if e.modifiers.platform {
                    // ⌘-scroll zooms, for mice without a pinch.
                    let at = (f32::from(e.position.x) - this.plane.0, f32::from(e.position.y));
                    this.view.zoom_by((dy * 0.01).exp(), at);
                } else {
                    this.view.pan(dx, dy);
                }
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, e: &gpui::PinchEvent, _, cx| {
                let at = (f32::from(e.position.x) - this.plane.0, f32::from(e.position.y));
                this.fit_mode = false;
                this.view.zoom_by(1. + e.delta, at);
                cx.notify();
            }));

        for (i, board) in self.boards.iter().enumerate() {
            let r = self.view.to_screen(board.world);
            let visible = intersects(r, screen);
            if let Some(stage) = &board.stage {
                stage.borrow_mut().visible = visible;
            }
            if !visible {
                continue;
            }
            let selected = Some(i) == self.selected;
            out = out.child(
                div()
                    .absolute()
                    .left(px(r[0]))
                    .top(px(r[1] - TITLE_ROOM + 4.))
                    .h(px(TITLE_ROOM - 8.))
                    .text_size(px(12.))
                    .text_color(system_color(if selected { SystemColor::Label } else { SystemColor::SecondaryLabel }))
                    .child(board.title.clone()),
            );
            out = out.child(
                div()
                    .id(("board", board.id as usize))
                    .absolute()
                    .left(px(r[0]))
                    .top(px(r[1]))
                    .w(px(r[2]))
                    .h(px(r[3]))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| this.select(Some(i), cx)),
                    )
                    .child(match &board.stage {
                        Some(stage) => metal_canvas(("canvas", board.id as usize), stage.clone(), (board.world[2] as f64, board.world[3] as f64)).into_any_element(),
                        None => empty_canvas(board, cx),
                    }),
            );
            if selected {
                // GPUI paints over the Metal views, so the ring sits on top of the art.
                out = out.child(
                    div()
                        .absolute()
                        .left(px(r[0] - 3.))
                        .top(px(r[1] - 3.))
                        .w(px(r[2] + 6.))
                        .h(px(r[3] + 6.))
                        .rounded(px(3.))
                        .border_2()
                        .border_color(accent),
                );
            }
        }
        if self.boards.is_empty() {
            out = out.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div().w(px(200.)).child(
                            native_label("empty-plane", "No Canvases")
                                .font_size(px(15.))
                                .color(SystemColor::SecondaryLabel)
                                .align(native_gpui::LabelAlign::Center),
                        ),
                    )
                    .child(
                        native_button("empty-add", "New Canvas…")
                            .on_click(cx.listener(|this, _, window, cx| this.new_canvas_sheet(window, cx))),
                    ),
            );
        }
        out.into_any_element()
    }

    /// Zoom around the middle of the plane to `zoom`.
    pub fn zoom_to(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let (w, h) = self.plane.1;
        self.fit_mode = false;
        self.view.zoom_by(zoom / self.view.zoom, (w / 2., h / 2.));
        cx.notify();
    }

    /// The next rung of the zoom ladder strictly above (`up`) or below the current zoom.
    pub fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
        if let Some(next) = plane::ladder_step(self.view.zoom, up) {
            self.zoom_to(next, cx);
        }
    }

    pub fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.zoom_to(1., cx);
    }

    pub fn zoom_to_fit(&mut self, cx: &mut Context<Self>) {
        self.fit_mode = true;
        cx.notify();
    }

    /// Pan or zoom from the navigator.
    pub fn navigate(&mut self, m: navigator::Move, cx: &mut Context<Self>) {
        self.fit_mode = false;
        match m {
            navigator::Move::To(origin) => self.view.origin = origin,
            navigator::Move::Zoom(factor) => {
                let (w, h) = self.plane.1;
                self.view.zoom_by(factor, (w / 2., h / 2.));
            }
        }
        cx.notify();
    }
}

/// An artboard with nothing loaded: a frame with a button to load a project into it.
fn empty_canvas(board: &Board, cx: &mut Context<Project>) -> AnyElement {
    let id = board.id;
    let this = cx.entity().downgrade();
    let mut column = div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .bg(system_color(SystemColor::QuaternaryLabel))
        .border_1()
        .border_color(system_color(SystemColor::Separator))
        .child(
            native_button(("load-project", id as usize), "Load Project…").on_click(move |_, _, cx| {
                this.update(cx, |p, cx| p.choose_project(id, cx)).ok();
            }),
        );
    if let Some(problem) = &board.problem {
        column = column.child(
            // A wrapping label takes its parent's size: the canvas's width, room for three lines.
            div().w_full().max_w(px(260.)).h(px(44.)).child(
                native_label(("load-problem", id as usize), problem)
                    .font_size(px(11.))
                    .color(SystemColor::SecondaryLabel)
                    .align(native_gpui::LabelAlign::Center)
                    .wraps(true),
            ),
        );
    }
    column.into_any_element()
}
