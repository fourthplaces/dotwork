//! Undo through the window's own `NSUndoManager`, so Edit ▸ Undo and Redo get AppKit's names
//! ("Undo Add Canvas"), dimming and Redo for free.
//!
//! Each change registers its inverse. Undoing runs that inverse, which registers the change
//! again; because it registers while the manager is undoing, AppKit files it under Redo.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui::{AnyWindowHandle, App, AppContext, AsyncApp};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2_foundation::{NSString, NSUndoManager};
use serde_json::Value;

use crate::plane::Board;

/// What undoing does.
pub enum Op {
    /// Take a canvas off the plane (undoes an add or duplicate).
    Remove(u64),
    /// Put a canvas back at its old place in the list (undoes a delete).
    Restore(Box<Board>, usize),
    Station { board: u64, station: usize },
    Rename { board: u64, title: String },
    /// Set dials back, one or several at once; `None` hands a dial back to the station.
    Dials { board: u64, values: Vec<(String, Option<Value>)> },
}

impl Op {
    /// The canvas whose look this step depends on, if any. Steps that only move canvases about
    /// (add, delete, rename) outlive a canvas loading another project; these don't.
    fn look_of(&self) -> Option<u64> {
        match self {
            Op::Station { board, .. } | Op::Dials { board, .. } => Some(*board),
            Op::Remove(_) | Op::Restore(..) | Op::Rename { .. } => None,
        }
    }
}

thread_local! {
    static APP: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };
    /// Steps AppKit ran while the app was busy, to run on the next frame.
    static WAITING: RefCell<Vec<(String, Op)>> = const { RefCell::new(Vec::new()) };
}

/// Lets undo handlers, which AppKit calls from its menu, reach the app.
pub fn install(app: AsyncApp) {
    APP.with_borrow_mut(|a| *a = Some(app));
}

/// Run the steps that had to wait. Called each frame.
pub fn replay(cx: &mut App) {
    for (name, op) in WAITING.with_borrow_mut(std::mem::take) {
        crate::project::with_project(cx, move |p, cx| p.apply(&name, op, cx));
    }
}

pub struct Undo {
    manager: Retained<NSUndoManager>,
    /// The window the steps belong to, so a handler can reach it without assuming the app is free.
    window: AnyWindowHandle,
    /// What AppKit files the project's own steps under.
    target: Retained<NSObject>,
    /// One target per canvas for the steps that depend on its look, so they can be dropped
    /// together when the canvas loads another project.
    looks: HashMap<u64, Retained<NSObject>>,
    /// The last dial change recorded (its canvas and dial ids), so one drag is one undo step.
    last_param: Option<(u64, String, Instant)>,
}

/// A slider drag sends many changes; those this close together on one dial undo as one.
const COALESCE: Duration = Duration::from_millis(1200);

impl Undo {
    pub fn new(manager: Retained<NSUndoManager>, window: AnyWindowHandle) -> Self {
        // Each change gets its own group, closed at once. Grouping by event waits for the end of
        // a run-loop pass, which gpui's own scheduling doesn't reliably give it, so several
        // changes could fold into one undo step.
        manager.setGroupsByEvent(false);
        Self { manager, window, target: NSObject::new(), looks: HashMap::new(), last_param: None }
    }

    /// Drop every step that depends on canvas `board`'s look. Its add, delete and rename stay.
    pub fn forget(&mut self, board: u64) {
        if let Some(target) = self.looks.remove(&board) {
            // SAFETY: main thread; the target is one of ours and nothing else registers on it.
            unsafe { self.manager.removeAllActionsWithTarget(&target) };
        }
        self.last_param = None;
    }

    pub fn is_reverting(&self) -> bool {
        self.manager.isUndoing() || self.manager.isRedoing()
    }

    /// Record `op` as the way back from a change named `name`.
    pub fn record(&mut self, name: &str, op: Op) {
        if !matches!(op, Op::Dials { .. }) {
            self.last_param = None;
        }
        let target = match op.look_of() {
            Some(board) => self.looks.entry(board).or_insert_with(NSObject::new).clone(),
            None => self.target.clone(),
        };
        let window = self.window;
        let cell = RefCell::new(Some((name.to_owned(), op)));
        let block = RcBlock::new(move |_: NonNull<AnyObject>| {
            let Some(step) = cell.borrow_mut().take() else { return };
            let Some(mut app) = APP.with_borrow(Clone::clone) else { return };
            // AppKit can call this while GPUI is in the middle of an update. `update_window`
            // tries the borrow rather than assuming it, and a step that can't run now is kept
            // for the next frame instead of being lost.
            let step = RefCell::new(Some(step));
            let ran = app.update_window(window, |_, _, cx| {
                if let Some((name, op)) = step.borrow_mut().take() {
                    crate::project::with_project(cx, move |p, cx| p.apply(&name, op, cx));
                }
            });
            if ran.is_err() {
                if let Some(step) = step.into_inner() {
                    WAITING.with_borrow_mut(|w| w.push(step));
                }
            }
        });
        // While undoing or redoing, AppKit has a group open for the way back already.
        let own_group = !self.is_reverting();
        if own_group {
            self.manager.beginUndoGrouping();
        }
        unsafe { self.manager.registerUndoWithTarget_handler(&target, &block) };
        self.manager.setActionName(&NSString::from_str(name));
        if own_group {
            self.manager.endUndoGrouping();
        }
    }

    /// Record a change to one dial or several at once, unless it continues the last one (the
    /// same dials, moments ago), as a slider or pad drag sends.
    pub fn record_dials(&mut self, name: &str, board: u64, before: Vec<(String, Option<Value>)>) {
        let ids = before.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(" ");
        if !self.continues(board, &ids) {
            self.record(name, Op::Dials { board, values: before });
            self.started(board, &ids);
        }
    }

    fn continues(&mut self, board: u64, ids: &str) -> bool {
        let now = Instant::now();
        let reverting = self.is_reverting();
        match &mut self.last_param {
            Some((b, i, t)) if !reverting && *b == board && i == ids && now - *t < COALESCE => {
                *t = now;
                true
            }
            _ => false,
        }
    }

    fn started(&mut self, board: u64, ids: &str) {
        self.last_param = (!self.is_reverting()).then(|| (board, ids.to_owned(), Instant::now()));
    }
}
