//! The board's undo and redo stacks, as data (Dotwork registers closures with NSUndoManager; here
//! a step is a list of [`UndoAction`]s the board performs).
//!
//! The rules NSUndoManager and `UndoSteps.swift` give Dotwork, kept here:
//! - A fresh edit pushes a step and clears redo.
//! - Performing a step's actions registers their opposites into one step on the other stack, under
//!   the same name ("Redo Add Canvas by Claude" stays that).
//! - A canvas edit whose coalescing keys match the last one on the same canvas instance, less than
//!   [`UndoStack::COALESCING`] seconds later, joins it: the first step already restores where the run
//!   began. The origin is one of the keys, so the designer's and Claude's edits never share a step.

use std::collections::BTreeSet;

use dotwork_runtime::schema::PageSpec;
use serde_json::Value;

use crate::ids::CanvasInstanceId;
use crate::origin::EditOrigin;

/// One thing an undo or redo does. Canvas actions name the instance they were recorded on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UndoAction {
    /// Put dials back (`None`: the dial had no value, so its default).
    Dials { canvas: CanvasInstanceId, previous: std::collections::BTreeMap<String, Option<Value>> },
    Lock { canvas: CanvasInstanceId, dial: String, lock: bool, origin: EditOrigin },
    Position { canvas: CanvasInstanceId, position: Vec<f64>, origin: EditOrigin },
    Size { canvas: CanvasInstanceId, size: Vec<f64>, origin: EditOrigin },
    /// Close the canvas an add or restore put on the board.
    Close { canvas: CanvasInstanceId, origin: EditOrigin },
    /// Put a closed canvas back at its place in the stack.
    Restore { canvas: CanvasInstanceId, index: usize, selected: bool, origin: EditOrigin },
    RemovePage { page: String, origin: EditOrigin },
    RestorePage { page: PageSpec, index: usize, canvases: Vec<(CanvasInstanceId, usize)>, show: bool, origin: EditOrigin },
    RenamePage { page: String, name: String, origin: EditOrigin },
    CanvasToPage { canvas: CanvasInstanceId, page: String, origin: EditOrigin },
}

impl UndoAction {
    /// Instances this action may bring back or act on.
    pub(crate) fn instances(&self) -> Vec<CanvasInstanceId> {
        match self {
            UndoAction::Dials { canvas, .. }
            | UndoAction::Lock { canvas, .. }
            | UndoAction::Position { canvas, .. }
            | UndoAction::Size { canvas, .. }
            | UndoAction::Close { canvas, .. }
            | UndoAction::Restore { canvas, .. }
            | UndoAction::CanvasToPage { canvas, .. } => vec![*canvas],
            UndoAction::RestorePage { canvases, .. } => canvases.iter().map(|(canvas, _)| *canvas).collect(),
            UndoAction::RemovePage { .. } | UndoAction::RenamePage { .. } => Vec::new(),
        }
    }
}

/// A named group of actions, undone or redone together.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UndoStep {
    pub name: String,
    pub actions: Vec<UndoAction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Replay {
    Idle,
    Undoing,
    Redoing,
}

#[derive(Clone, Debug)]
pub(crate) struct UndoStack {
    undo: Vec<UndoStep>,
    redo: Vec<UndoStep>,
    replay: Replay,
    /// What performing the current step registered, in order.
    group: Vec<UndoAction>,
    /// The last coalescable canvas edit: its instance, keys and time.
    last_edit: Option<(CanvasInstanceId, BTreeSet<String>, f64)>,
}

impl Default for UndoStack {
    fn default() -> Self {
        UndoStack { undo: Vec::new(), redo: Vec::new(), replay: Replay::Idle, group: Vec::new(), last_edit: None }
    }
}

impl UndoStack {
    /// Edits to the same dials closer together than this share one undo step.
    pub(crate) const COALESCING: f64 = 0.5;

    pub(crate) fn is_replaying(&self) -> bool {
        self.replay != Replay::Idle
    }

    /// Register a canvas edit. `coalescing` is `(instance, keys)` for edits that may join the last.
    pub(crate) fn register_canvas(
        &mut self,
        name: String,
        action: UndoAction,
        coalescing: Option<(CanvasInstanceId, BTreeSet<String>)>,
        now: f64,
    ) {
        if self.is_replaying() {
            self.group.push(action);
            self.last_edit = None;
            return;
        }
        if let (Some((canvas, keys)), Some((last_canvas, last_keys, at))) = (&coalescing, &mut self.last_edit) {
            if canvas == last_canvas && keys == last_keys && now - *at < Self::COALESCING {
                *at = now;
                return;
            }
        }
        self.push(UndoStep { name, actions: vec![action] });
        self.last_edit = coalescing.map(|(canvas, keys)| (canvas, keys, now));
    }

    /// Register a board edit (pages, adding and closing canvases). Doesn't touch canvas coalescing.
    pub(crate) fn register_board(&mut self, name: String, action: UndoAction) {
        if self.is_replaying() {
            self.group.push(action);
            return;
        }
        self.push(UndoStep { name, actions: vec![action] });
    }

    fn push(&mut self, step: UndoStep) {
        self.undo.push(step);
        self.redo.clear();
    }

    pub(crate) fn undo_name(&self) -> Option<&str> {
        self.undo.last().map(|step| step.name.as_str())
    }

    pub(crate) fn redo_name(&self) -> Option<&str> {
        self.redo.last().map(|step| step.name.as_str())
    }

    /// Start undoing: the step to perform, its actions last-registered first.
    pub(crate) fn begin_undo(&mut self) -> Option<UndoStep> {
        let step = self.undo.pop()?;
        self.replay = Replay::Undoing;
        self.group.clear();
        Some(step)
    }

    pub(crate) fn begin_redo(&mut self) -> Option<UndoStep> {
        let step = self.redo.pop()?;
        self.replay = Replay::Redoing;
        self.group.clear();
        Some(step)
    }

    /// The step is performed: what it registered becomes one step on the other stack, under its name.
    pub(crate) fn end(&mut self, name: String) {
        let actions = std::mem::take(&mut self.group);
        let replay = std::mem::replace(&mut self.replay, Replay::Idle);
        self.last_edit = None;
        if actions.is_empty() {
            return;
        }
        let step = UndoStep { name, actions };
        match replay {
            Replay::Undoing => self.redo.push(step),
            Replay::Redoing => self.undo.push(step),
            Replay::Idle => self.push(step),
        }
    }

    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.group.clear();
        self.last_edit = None;
    }

    /// Every instance a step on either stack names.
    pub(crate) fn referenced_instances(&self) -> impl Iterator<Item = CanvasInstanceId> + '_ {
        self.undo
            .iter()
            .chain(self.redo.iter())
            .flat_map(|step| step.actions.iter())
            .chain(self.group.iter())
            .flat_map(UndoAction::instances)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn dials(canvas: CanvasInstanceId) -> UndoAction {
        UndoAction::Dials { canvas, previous: BTreeMap::new() }
    }

    fn keys(words: &[&str]) -> BTreeSet<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn quick_repeats_on_one_canvas_share_a_step() {
        let canvas = CanvasInstanceId::fresh();
        let mut stack = UndoStack::default();
        let coalesce = Some((canvas, keys(&["ink", "@designer"])));
        stack.register_canvas("Change Ink".into(), dials(canvas), coalesce.clone(), 1.0);
        stack.register_canvas("Change Ink".into(), dials(canvas), coalesce.clone(), 1.3);
        stack.register_canvas("Change Ink".into(), dials(canvas), coalesce.clone(), 1.7);
        assert_eq!(stack.undo.len(), 1);
        stack.register_canvas("Change Ink".into(), dials(canvas), coalesce.clone(), 2.5);
        assert_eq!(stack.undo.len(), 2);
        // Claude's edit never joins the designer's.
        stack.register_canvas("Change Ink by Claude".into(), dials(canvas), Some((canvas, keys(&["ink", "@claude"]))), 2.6);
        assert_eq!(stack.undo.len(), 3);
        assert_eq!(stack.undo_name(), Some("Change Ink by Claude"));
    }

    #[test]
    fn replays_move_steps_across_under_the_same_name() {
        let canvas = CanvasInstanceId::fresh();
        let mut stack = UndoStack::default();
        stack.register_board("Add Canvas by Claude".into(), UndoAction::Close { canvas, origin: EditOrigin::Claude });
        let step = stack.begin_undo().unwrap();
        assert!(stack.is_replaying());
        stack.register_board("Restore Canvas by Claude".into(), UndoAction::Restore {
            canvas,
            index: 0,
            selected: false,
            origin: EditOrigin::Claude,
        });
        stack.end(step.name);
        assert_eq!(stack.undo_name(), None);
        assert_eq!(stack.redo_name(), Some("Add Canvas by Claude"));
        let step = stack.begin_redo().unwrap();
        stack.register_board("x".into(), UndoAction::Close { canvas, origin: EditOrigin::Claude });
        stack.end(step.name);
        assert_eq!(stack.undo_name(), Some("Add Canvas by Claude"));
        assert_eq!(stack.redo_name(), None);
        // A fresh edit clears redo.
        let step = stack.begin_undo().unwrap();
        stack.register_board("y".into(), UndoAction::Restore { canvas, index: 0, selected: false, origin: EditOrigin::Claude });
        stack.end(step.name);
        stack.register_board("Add Page".into(), UndoAction::RemovePage { page: "p2".into(), origin: EditOrigin::Designer });
        assert_eq!(stack.redo_name(), None);
    }
}
