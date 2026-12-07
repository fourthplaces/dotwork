//! The Assist tab's state for one canvas, after Studio's chat: a thread with Claude, and the
//! looks Claude stages for you to preview on the canvas and keep (Studio's `VariationProposal`).
//! Nothing here reaches Claude yet; dotwork-server's chat is what would fill the thread and looks.

use gpui::Context;
use serde_json::Value;

use crate::Project;

pub enum Sender {
    You,
    /// Written by dotwork-server's chat, once the app reaches it.
    #[allow(dead_code)]
    Claude,
    /// The app itself, such as when Claude can't be reached.
    App,
}

pub struct Message {
    pub from: Sender,
    pub text: String,
}

/// One look Claude proposes: dial values to try on the canvas.
pub struct Look {
    pub label: String,
    pub rationale: String,
    /// Dial id and value.
    pub set: Vec<(String, Value)>,
}

#[derive(Default)]
pub struct Assist {
    pub thread: Vec<Message>,
    pub looks: Vec<Look>,
    /// The look showing on the canvas.
    pub previewing: Option<usize>,
    /// What the previewed look's dials were before it, to put back.
    restore: Vec<(String, Option<Value>)>,
    /// What's typed in the field.
    pub draft: String,
}

impl Project {
    /// Send what's typed to Claude. Without a connection, the thread says so.
    pub fn send_ask(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let assist = &mut self.boards[i].assist;
        assist.thread.push(Message { from: Sender::You, text });
        assist.thread.push(Message { from: Sender::App, text: "Not connected to Claude.".into() });
        assist.draft.clear();
        cx.notify();
    }

    /// Show look `k` on the selected canvas, or none. Hiding a look puts the canvas's own values back.
    pub fn preview_look(&mut self, k: Option<usize>, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        self.end_preview(i);
        let board = &mut self.boards[i];
        if let (Some(k), Some(stage)) = (k, board.stage.clone()) {
            let Some(set) = board.assist.looks.get(k).map(|l| l.set.clone()) else { return };
            board.assist.restore = set.iter().map(|(id, _)| (id.clone(), board.overrides.get(id).cloned())).collect();
            let mut stage = stage.borrow_mut();
            for (id, v) in set {
                stage.player.set_param(&id, v).ok();
            }
            stage.touch();
            board.assist.previewing = Some(k);
        }
        cx.notify();
    }

    /// Put back what a previewed look replaced on canvas `i`.
    pub fn end_preview(&mut self, i: usize) {
        let board = &mut self.boards[i];
        if board.assist.previewing.take().is_none() {
            return;
        }
        let restore = std::mem::take(&mut board.assist.restore);
        if let Some(stage) = &board.stage {
            let mut stage = stage.borrow_mut();
            for (id, v) in restore {
                match v {
                    Some(v) => drop(stage.player.set_param(&id, v)),
                    None => drop(stage.player.clear_param(&id)),
                }
            }
            stage.touch();
        }
    }

    /// Keep the look being previewed: its dials are set as if by hand, in one undo step.
    pub fn keep_look(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        let Some(k) = self.boards[i].assist.previewing else { return };
        let look = &self.boards[i].assist.looks[k];
        let (name, set) = (format!("Keep {}", look.label), look.set.clone());
        self.end_preview(i);
        self.boards[i].assist.looks.clear();
        self.set_dials(i, &name, set.into_iter().map(|(id, v)| (id, Some(v))).collect(), cx);
    }

    pub fn dismiss_looks(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.selected else { return };
        self.end_preview(i);
        self.boards[i].assist.looks.clear();
        cx.notify();
    }

    /// Set several dials on canvas `i` as one undo step; `None` hands a dial back to the station.
    pub fn set_dials(&mut self, i: usize, name: &str, values: Vec<(String, Option<Value>)>, cx: &mut Context<Self>) {
        let board = &mut self.boards[i];
        let Some(stage) = board.stage.clone() else { return };
        let before = values.iter().map(|(id, _)| (id.clone(), board.overrides.get(id).cloned())).collect();
        let mut stage = stage.borrow_mut();
        for (id, v) in values {
            match v {
                Some(v) => {
                    stage.player.set_param(&id, v.clone()).ok();
                    board.overrides.insert(id, v);
                }
                None => {
                    stage.player.clear_param(&id).ok();
                    board.overrides.remove(&id);
                }
            }
        }
        stage.touch();
        drop(stage);
        let id = board.id;
        if let Some(u) = &mut self.undo {
            u.record_dials(name, id, before);
        }
        cx.notify();
    }
}
