//! Undo through the window's own `NSUndoManager`, so Edit ▸ Undo and Redo get AppKit's names
//! ("Undo Add Canvas"), dimming and Redo for free.
//!
//! Each change registers its inverse. Undoing runs that inverse, which registers the change
//! again; because it registers while the manager is undoing, AppKit files it under Redo.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui::AsyncApp;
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
    /// Set a dial back; `None` hands it back to the station.
    Param { board: u64, id: String, value: Option<Value> },
    Station { board: u64, station: usize },
    Rename { board: u64, title: String },
    /// Set several dials back at once; `None` hands a dial back to the station.
    Dials { board: u64, values: Vec<(String, Option<Value>)> },
}

thread_local! {
    static APP: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };
}

/// Lets undo handlers, which AppKit calls from its menu, reach the app.
pub fn install(app: AsyncApp) {
    APP.with_borrow_mut(|a| *a = Some(app));
}

pub struct Undo {
    manager: Retained<NSUndoManager>,
    target: Retained<NSObject>,
    /// The last dial change recorded (its canvas and dial ids), so one drag is one undo step.
    last_param: Option<(u64, String, Instant)>,
}

/// A slider drag sends many changes; those this close together on one dial undo as one.
const COALESCE: Duration = Duration::from_millis(1200);

impl Undo {
    pub fn new(manager: Retained<NSUndoManager>) -> Self {
        // Each change gets its own group, closed at once. Grouping by event waits for the end of
        // a run-loop pass, which gpui's own scheduling doesn't reliably give it, so several
        // changes could fold into one undo step.
        manager.setGroupsByEvent(false);
        Self { manager, target: NSObject::new(), last_param: None }
    }

    pub fn is_reverting(&self) -> bool {
        self.manager.isUndoing() || self.manager.isRedoing()
    }

    /// Record `op` as the way back from a change named `name`.
    pub fn record(&mut self, name: &str, op: Op) {
        if !matches!(op, Op::Param { .. } | Op::Dials { .. }) {
            self.last_param = None;
        }
        let cell = RefCell::new(Some((name.to_owned(), op)));
        let block = RcBlock::new(move |_: NonNull<AnyObject>| {
            let Some((name, op)) = cell.borrow_mut().take() else { return };
            let Some(app) = APP.with_borrow(Clone::clone) else { return };
            app.update(|cx| crate::with_project(cx, move |p, cx| p.apply(&name, op, cx)));
        });
        // While undoing or redoing, AppKit has a group open for the way back already.
        let own_group = !self.is_reverting();
        if own_group {
            self.manager.beginUndoGrouping();
        }
        unsafe { self.manager.registerUndoWithTarget_handler(&self.target, &block) };
        self.manager.setActionName(&NSString::from_str(name));
        if own_group {
            self.manager.endUndoGrouping();
        }
    }

    /// Record a dial change unless it continues the last one (same dial, moments ago).
    pub fn record_param(&mut self, name: &str, board: u64, id: &str, before: Option<Value>) {
        if !self.continues(board, id) {
            self.record(name, Op::Param { board, id: id.to_owned(), value: before });
            self.started(board, id);
        }
    }

    /// Record a change to several dials at once unless it continues the last one (the same
    /// dials, moments ago), as a pad drag sends.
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
