//! Root GPUI view (`DotworkStudioView`) shared by BOTH:
//! - `dotwork-gpui-desktop` (macOS native app with Gallery + Studio + Menus)
//! - `dotwork-gpui-web` (embeddable Web WASM `<canvas>` Studio with zero Gallery chrome)

use dotwork_studio_machine::{
    CanvasEvent, DotworkEvent, DotworkState, EngineKind, InteractionMode, Machine, SelectionEvent,
    SessionEvent, StageEvent, SurfaceMode, WorkspaceEvent,
};
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::engines::StudioOrchestratorEngine;
use crate::pc::Tokens;
use crate::stage::StageRuntime;
use crate::views::{gallery, inspector, plane, sidebar, timeline};

#[derive(Debug, Clone)]
pub struct StudioLaunchOptions {
    /// True for embeddable web target (mounts straight into Studio, hides Gallery).
    /// False for desktop app (opens on Gallery with Starter Projects + Studio switcher).
    pub embed_mode: bool,
    /// Optional `dotwork-server` base URL (e.g. `"http://127.0.0.1:4173"`).
    pub server_url: Option<String>,
    /// Optional initial project/board title.
    pub initial_title: Option<String>,
}

impl Default for StudioLaunchOptions {
    fn default() -> Self {
        Self {
            embed_mode: false,
            server_url: None,
            initial_title: None,
        }
    }
}

pub struct DotworkStudioView {
    pub machine: Machine,
    pub stage: StageRuntime,
}

impl DotworkStudioView {
    pub fn new(options: StudioLaunchOptions) -> Self {
        let initial = if options.embed_mode {
            DotworkState::for_web_embed()
        } else {
            DotworkState::for_desktop_gallery()
        };
        let mut machine = Machine::new(initial);
        machine.register_engine(StudioOrchestratorEngine);

        if let Some(url) = options.server_url {
            machine.dispatch(DotworkEvent::Session(SessionEvent::ServerConfigured {
                url,
                room_id: "main".into(),
            }));
        }

        // In embeddable Web mode (no Gallery), boot straight into a live multi-engine studio
        // with Currents (GPU Skin) + Prism Phone (SwiftUI) side by side on the infinite plane.
        if options.embed_mode {
            if let Some(title) = options.initial_title {
                machine.dispatch(DotworkEvent::Workspace(WorkspaceEvent::ProjectRenamed(title)));
            } else {
                machine.dispatch(DotworkEvent::Workspace(WorkspaceEvent::ProjectRenamed(
                    "Dotwork Studio · Embed".into(),
                )));
            }
            machine.dispatch(DotworkEvent::Canvas(CanvasEvent::BoardAdded {
                title: "Currents".into(),
                engine: EngineKind::GpuSkin,
                width: 680.0,
                height: 440.0,
            }));
            machine.dispatch(DotworkEvent::Canvas(CanvasEvent::BoardAdded {
                title: "Prism Phone".into(),
                engine: EngineKind::SwiftUi,
                width: 340.0,
                height: 440.0,
            }));
            // Keep Currents selected on boot.
            machine.dispatch(DotworkEvent::Selection(SelectionEvent::BoardSelected(Some(1))));
        }

        Self {
            machine,
            stage: StageRuntime::new(),
        }
    }

    pub fn dispatch(&mut self, event: DotworkEvent, cx: &mut Context<Self>) {
        if let DotworkEvent::Stage(StageEvent::CueFired { board_id, ref cue }) = event {
            self.stage.fire_cue(board_id, cue);
        }
        self.machine.dispatch(event);
        cx.notify();
    }
}

impl Render for DotworkStudioView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Step live engines and publish 60fps telemetry to the side-channel.
        let dt = 1.0 / 60.0;
        let telemetry = self.stage.sync_and_tick(self.machine.state(), dt);
        self.machine.publish_telemetry(telemetry);

        let playing = self.machine.state().stage.playing;
        let has_boards = !self.machine.state().canvas.boards.is_empty();
        let in_studio = self.machine.state().workspace.surface == SurfaceMode::Studio;

        if playing && has_boards && in_studio {
            window.request_animation_frame();
        }

        let ws = &self.machine.state().workspace;
        let tokens = Tokens::for_theme(ws.light_theme, ws.compact);

        // Desktop Gallery vs Embeddable Studio
        if !ws.embed_mode && ws.surface == SurfaceMode::Gallery {
            return gallery::render_gallery(self, tokens, cx).into_any_element();
        }

        let sidebar_open = ws.sidebar_open;
        let inspector_open = ws.inspector_open;
        let timeline_open = ws.timeline_open;
        let light = ws.light_theme;
        let mode = self.machine.state().selection.interaction_mode;

        div()
            .id("dotwork-studio-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(tokens.bg)
            .text_color(tokens.ink)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    "space" => {
                        this.dispatch(DotworkEvent::Stage(StageEvent::PlayPauseToggled), cx);
                    }
                    "escape" => {
                        this.dispatch(DotworkEvent::Selection(SelectionEvent::EscapePressed), cx);
                    }
                    "z" if ev.keystroke.modifiers.platform && ev.keystroke.modifiers.shift => {
                        this.dispatch(
                            DotworkEvent::History(dotwork_studio_machine::HistoryEvent::RedoRequested),
                            cx,
                        );
                    }
                    "z" if ev.keystroke.modifiers.platform => {
                        this.dispatch(
                            DotworkEvent::History(dotwork_studio_machine::HistoryEvent::UndoRequested),
                            cx,
                        );
                    }
                    "t" if ev.keystroke.modifiers.platform => {
                        this.dispatch(
                            DotworkEvent::Workspace(WorkspaceEvent::TimelineToggled),
                            cx,
                        );
                    }
                    _ => {}
                }
            }))
            // Compact Top Studio Toolbar
            .child(
                div()
                    .h(px(40.0))
                    .w_full()
                    .px(tokens.space04)
                    .bg(tokens.panel)
                    .border_b_1()
                    .border_color(tokens.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(top_btn(
                                "tb-sidebar",
                                "◧",
                                sidebar_open,
                                tokens,
                                cx.listener(|this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Workspace(WorkspaceEvent::SidebarToggled),
                                        cx,
                                    );
                                }),
                            ))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.machine.state().workspace.project_title.clone()),
                            ),
                    )
                    // Center Design / Interact mode toggle
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .p(px(2.0))
                            .rounded(tokens.radius_md)
                            .bg(tokens.surface)
                            .border_1()
                            .border_color(tokens.border)
                            .child(top_btn(
                                "tb-mode-design",
                                "Design",
                                mode == InteractionMode::Design,
                                tokens,
                                cx.listener(|this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Selection(
                                            SelectionEvent::InteractionModeChanged(
                                                InteractionMode::Design,
                                            ),
                                        ),
                                        cx,
                                    );
                                }),
                            ))
                            .child(top_btn(
                                "tb-mode-interact",
                                "Interact",
                                mode == InteractionMode::Interact,
                                tokens,
                                cx.listener(|this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Selection(
                                            SelectionEvent::InteractionModeChanged(
                                                InteractionMode::Interact,
                                            ),
                                        ),
                                        cx,
                                    );
                                }),
                            )),
                    )
                    // Right chrome toggles
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(top_btn(
                                "tb-theme",
                                if light { "☾" } else { "☀" },
                                false,
                                tokens,
                                cx.listener(|this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Workspace(WorkspaceEvent::ThemeLightToggled),
                                        cx,
                                    );
                                }),
                            ))
                            .child(top_btn(
                                "tb-inspector",
                                "◨",
                                inspector_open,
                                tokens,
                                cx.listener(|this, _, _, cx| {
                                    this.dispatch(
                                        DotworkEvent::Workspace(WorkspaceEvent::InspectorToggled),
                                        cx,
                                    );
                                }),
                            )),
                    ),
            )
            // Main 3-column workspace (Sidebar | Plane + Timeline | Inspector)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .when(sidebar_open, |el| el.child(sidebar::render_sidebar(self, tokens, cx)))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(plane::render_plane(self, tokens, cx))
                            .when(timeline_open, |el| {
                                el.child(timeline::render_timeline(self, tokens, cx))
                            }),
                    )
                    .when(inspector_open, |el| {
                        el.child(inspector::render_inspector(self, tokens, cx))
                    }),
            )
            .into_any_element()
    }
}

fn top_btn(
    id: &'static str,
    label: &str,
    active: bool,
    tokens: Tokens,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .px(px(8.0))
        .py(px(4.0))
        .rounded(tokens.radius_sm)
        .cursor_pointer()
        .text_size(px(11.5))
        .when(active, |el| el.bg(tokens.tint_active).text_color(tokens.ink))
        .when(!active, |el| {
            el.text_color(tokens.muted)
                .hover(|s| s.bg(tokens.tint_hover).text_color(tokens.ink))
        })
        .on_click(on_click)
        .child(label.to_string())
}
