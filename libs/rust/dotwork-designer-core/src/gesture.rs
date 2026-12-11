use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Box2D {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DragKind {
    Frame,
    Element,
}

/// Declarative canvas pointer interaction statechart.
/// Mirrors `libs/stage-protocol/src/toolStatechart.ts` 1:1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum CanvasToolState {
    Idle,
    Selecting {
        #[serde(rename = "pointerId")]
        pointer_id: i64,
        start: Point2D,
    },
    Dragging {
        kind: DragKind,
        id: String,
        label: String,
        #[serde(rename = "box")]
        rect: Box2D,
        #[serde(rename = "dxWorld")]
        dx_world: f64,
        #[serde(rename = "dyWorld")]
        dy_world: f64,
    },
    Resizing {
        id: String,
        handle: String,
        #[serde(rename = "startBox")]
        start_box: Box2D,
        #[serde(rename = "currentBox")]
        current_box: Box2D,
    },
    Marquee {
        start: Point2D,
        current: Point2D,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        additive: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deep: Option<bool>,
        #[serde(default, rename = "spaceHeld", skip_serializing_if = "Option::is_none")]
        space_held: Option<bool>,
    },
    Panning {
        start: Point2D,
    },
    TextEditing {
        id: String,
        text: String,
        #[serde(rename = "box")]
        rect: Box2D,
    },
    Drawing {
        #[serde(rename = "toolId")]
        tool_id: String,
        points: Vec<[f64; 2]>,
    },
    DropHover {
        #[serde(rename = "targetId")]
        target_id: Option<String>,
    },
}

impl Default for CanvasToolState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CanvasToolEvent {
    SelectDown {
        #[serde(rename = "pointerId")]
        pointer_id: i64,
        point: Point2D,
    },
    SelectUp,
    PanStart {
        point: Point2D,
    },
    PanEnd,
    DragStart {
        kind: DragKind,
        id: String,
        label: String,
        #[serde(rename = "box")]
        rect: Box2D,
    },
    DragMove {
        #[serde(rename = "dxWorld")]
        dx_world: f64,
        #[serde(rename = "dyWorld")]
        dy_world: f64,
    },
    DragEnd,
    ResizeStart {
        id: String,
        handle: String,
        #[serde(rename = "box")]
        rect: Box2D,
    },
    ResizeMove {
        #[serde(rename = "box")]
        rect: Box2D,
    },
    ResizeEnd,
    MarqueeStart {
        point: Point2D,
        #[serde(default)]
        additive: Option<bool>,
        #[serde(default)]
        deep: Option<bool>,
    },
    MarqueeMove {
        point: Point2D,
        #[serde(default)]
        start: Option<Point2D>,
        #[serde(default)]
        additive: Option<bool>,
        #[serde(default)]
        deep: Option<bool>,
        #[serde(default, rename = "spaceHeld")]
        space_held: Option<bool>,
    },
    MarqueeEnd,
    TextEditStart {
        id: String,
        text: String,
        #[serde(rename = "box")]
        rect: Box2D,
    },
    TextEditEnd,
    DrawStart {
        #[serde(rename = "toolId")]
        tool_id: String,
        point: [f64; 2],
    },
    DrawMove {
        point: [f64; 2],
    },
    DrawEnd,
    DropEnter {
        #[serde(rename = "targetId")]
        target_id: Option<String>,
    },
    DropMove {
        #[serde(rename = "targetId")]
        target_id: Option<String>,
    },
    DropEnd,
    Cancel,
}

/// Pure statechart transition enforcing mutually exclusive canvas gesture ownership.
pub fn transition_tool(state: &CanvasToolState, event: CanvasToolEvent) -> CanvasToolState {
    match event {
        CanvasToolEvent::Cancel => CanvasToolState::Idle,
        CanvasToolEvent::PanStart { point } => match state {
            CanvasToolState::Idle | CanvasToolState::Selecting { .. } => {
                CanvasToolState::Panning { start: point }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::PanEnd => match state {
            CanvasToolState::Panning { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::SelectDown { pointer_id, point } => match state {
            CanvasToolState::Idle => CanvasToolState::Selecting {
                pointer_id,
                start: point,
            },
            _ => state.clone(),
        },
        CanvasToolEvent::SelectUp => match state {
            CanvasToolState::Selecting { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::DragStart {
            kind,
            id,
            label,
            rect,
        } => match state {
            CanvasToolState::Idle | CanvasToolState::Selecting { .. } => {
                CanvasToolState::Dragging {
                    kind,
                    id,
                    label,
                    rect,
                    dx_world: 0.0,
                    dy_world: 0.0,
                }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::DragMove { dx_world, dy_world } => match state {
            CanvasToolState::Dragging {
                kind,
                id,
                label,
                rect,
                ..
            } => CanvasToolState::Dragging {
                kind: *kind,
                id: id.clone(),
                label: label.clone(),
                rect: *rect,
                dx_world,
                dy_world,
            },
            _ => state.clone(),
        },
        CanvasToolEvent::DragEnd => match state {
            CanvasToolState::Dragging { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::ResizeStart { id, handle, rect } => match state {
            CanvasToolState::Idle | CanvasToolState::Selecting { .. } => {
                CanvasToolState::Resizing {
                    id,
                    handle,
                    start_box: rect,
                    current_box: rect,
                }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::ResizeMove { rect } => match state {
            CanvasToolState::Resizing {
                id,
                handle,
                start_box,
                ..
            } => CanvasToolState::Resizing {
                id: id.clone(),
                handle: handle.clone(),
                start_box: *start_box,
                current_box: rect,
            },
            _ => state.clone(),
        },
        CanvasToolEvent::ResizeEnd => match state {
            CanvasToolState::Resizing { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::MarqueeStart {
            point,
            additive,
            deep,
        } => match state {
            CanvasToolState::Idle | CanvasToolState::Selecting { .. } => {
                CanvasToolState::Marquee {
                    start: point,
                    current: point,
                    additive,
                    deep,
                    space_held: Some(false),
                }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::MarqueeMove {
            point,
            start,
            additive,
            deep,
            space_held,
        } => match state {
            CanvasToolState::Marquee {
                start: cur_start,
                additive: cur_add,
                deep: cur_deep,
                space_held: cur_space,
                ..
            } => CanvasToolState::Marquee {
                start: start.unwrap_or(*cur_start),
                current: point,
                additive: additive.or(*cur_add),
                deep: deep.or(*cur_deep),
                space_held: space_held.or(*cur_space),
            },
            _ => state.clone(),
        },
        CanvasToolEvent::MarqueeEnd => match state {
            CanvasToolState::Marquee { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::TextEditStart { id, text, rect } => match state {
            CanvasToolState::Idle | CanvasToolState::Selecting { .. } => {
                CanvasToolState::TextEditing { id, text, rect }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::TextEditEnd => match state {
            CanvasToolState::TextEditing { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::DrawStart { tool_id, point } => match state {
            CanvasToolState::Idle | CanvasToolState::Selecting { .. } => {
                CanvasToolState::Drawing {
                    tool_id,
                    points: vec![point],
                }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::DrawMove { point } => match state {
            CanvasToolState::Drawing { tool_id, points } => {
                let mut next = points.clone();
                next.push(point);
                CanvasToolState::Drawing {
                    tool_id: tool_id.clone(),
                    points: next,
                }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::DrawEnd => match state {
            CanvasToolState::Drawing { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
        CanvasToolEvent::DropEnter { target_id } => match state {
            CanvasToolState::Idle | CanvasToolState::DropHover { .. } => {
                CanvasToolState::DropHover { target_id }
            }
            _ => state.clone(),
        },
        CanvasToolEvent::DropMove { target_id } => match state {
            CanvasToolState::DropHover { .. } => CanvasToolState::DropHover { target_id },
            _ => state.clone(),
        },
        CanvasToolEvent::DropEnd => match state {
            CanvasToolState::DropHover { .. } => CanvasToolState::Idle,
            _ => state.clone(),
        },
    }
}
