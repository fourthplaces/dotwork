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
    /// The last dial change recorded, so one slider drag is one undo step.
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
        if !matches!(op, Op::Param { .. }) {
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
        let now = Instant::now();
        let continues = !self.is_reverting()
            && self.last_param.as_ref().is_some_and(|(b, i, t)| *b == board && i == id && now - *t < COALESCE);
        if continues {
            if let Some(last) = &mut self.last_param {
                last.2 = now;
            }
            return;
        }
        self.record(name, Op::Param { board, id: id.to_owned(), value: before });
        self.last_param = (!self.is_reverting()).then(|| (board, id.to_owned(), now));
    }
}
