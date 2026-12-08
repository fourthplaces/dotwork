//! A board's activity: every change by the designer or Claude, plus file changes and failures, with
//! Revert where there is something to put back (Dotwork's Activity.swift).
//!
//! An entry's inverse is bound to the [`CanvasInstanceId`] it was recorded on, not to the canvas's
//! board id, so Revert never acts on a different canvas that later took the same id.

use std::collections::{BTreeMap, HashMap, VecDeque};

use dotwork_runtime::eval::DialSpec;
use serde_json::{json, Map, Value};

use crate::clock::iso8601;
use crate::ids::{uuid_v4, CanvasInstanceId};
use crate::origin::EditOrigin;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActivityKind {
    Dials,
    Roll,
    Reset,
    Spawn,
    Close,
    Move,
    Resize,
    FileChange,
    Failed,
    Recovered,
}

impl ActivityKind {
    /// The word `activity.list` writes (Swift's `String(describing:)`).
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityKind::Dials => "dials",
            ActivityKind::Roll => "roll",
            ActivityKind::Reset => "reset",
            ActivityKind::Spawn => "spawn",
            ActivityKind::Close => "close",
            ActivityKind::Move => "move",
            ActivityKind::Resize => "resize",
            ActivityKind::FileChange => "fileChange",
            ActivityKind::Failed => "failed",
            ActivityKind::Recovered => "recovered",
        }
    }
}

/// One thing that happened on a board.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityEntry {
    pub id: String,
    /// Seconds, on the session's clock.
    pub date: f64,
    /// `None` for file changes and load results.
    pub origin: Option<EditOrigin>,
    pub canvas_id: String,
    pub kind: ActivityKind,
    /// "Set Ink 1, Ink 2", "Rolled 12 dials", "look.metal changed".
    pub summary: String,
    /// Revert would do something: false for file changes and failures, and once the canvas is gone
    /// (for a close: once it's back).
    pub can_revert: bool,
}

/// What reverting an entry does. Kept beside the entries, not in them.
#[derive(Clone, Debug, PartialEq)]
pub enum ActivityInverse {
    /// Put these dials back to their values before the edit (`None`: the dial had no value).
    Dials(BTreeMap<String, Option<Value>>),
    Position(Vec<f64>),
    Size(Vec<f64>),
    /// Close the canvas the entry added.
    Remove,
    /// Put back the canvas the entry closed (the entry's target instance), where it was.
    PutBack { index: usize, selected: bool },
}

/// A canvas's report of something that happened to it, for its board to log.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityRecord {
    pub kind: ActivityKind,
    pub origin: Option<EditOrigin>,
    pub summary: String,
    pub inverse: Option<ActivityInverse>,
    /// The designer's quick repeats with the same key (nudges, slider steps outside a hold) share one
    /// entry.
    pub coalesce_key: Option<String>,
}

impl ActivityRecord {
    pub fn new(kind: ActivityKind, origin: Option<EditOrigin>, summary: impl Into<String>) -> ActivityRecord {
        ActivityRecord { kind, origin, summary: summary.into(), inverse: None, coalesce_key: None }
    }

    pub fn with_inverse(mut self, inverse: ActivityInverse) -> ActivityRecord {
        self.inverse = Some(inverse);
        self
    }

    pub fn coalescing(mut self, key: Option<String>) -> ActivityRecord {
        self.coalesce_key = key;
        self
    }
}

/// Whether an entry's inverse would act: for a put-back, no canvas has the entry's id and the closed
/// instance is still held; otherwise the canvas under the entry's id is the instance it recorded.
pub fn revertible(
    inverse: Option<&ActivityInverse>,
    target: Option<CanvasInstanceId>,
    on_board: Option<CanvasInstanceId>,
    target_closed: bool,
) -> bool {
    match inverse {
        None => false,
        Some(ActivityInverse::PutBack { .. }) => on_board.is_none() && target_closed,
        Some(_) => target.is_some() && on_board == target,
    }
}

/// The board's log, newest last in memory and newest first in [`ActivityLog::entries`].
#[derive(Clone, Debug, Default)]
pub struct ActivityLog {
    entries: VecDeque<ActivityEntry>,
    inverses: HashMap<String, ActivityInverse>,
    keys: HashMap<String, String>,
    targets: HashMap<String, CanvasInstanceId>,
}

impl ActivityLog {
    pub const LIMIT: usize = 500;
    /// Repeats closer together than this share an entry, as they share an undo step.
    pub const COALESCING: f64 = 0.5;

    pub fn new() -> ActivityLog {
        ActivityLog::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Newest first, as the Activity tab lists them.
    pub fn entries(&self) -> impl Iterator<Item = &ActivityEntry> {
        self.entries.iter().rev()
    }

    pub fn newest(&self) -> Option<&ActivityEntry> {
        self.entries.back()
    }

    pub fn entry(&self, id: &str) -> Option<&ActivityEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn inverse(&self, id: &str) -> Option<&ActivityInverse> {
        self.inverses.get(id)
    }

    pub fn target(&self, id: &str) -> Option<CanvasInstanceId> {
        self.targets.get(id).copied()
    }

    /// Every instance an inverse may still act on, so the board keeps closed canvases they name.
    pub(crate) fn referenced_instances(&self) -> impl Iterator<Item = CanvasInstanceId> + '_ {
        self.targets.values().copied()
    }

    /// Log a record. Edits are skipped while undoing or redoing (`replaying`): the step's author isn't
    /// who pressed Undo, and the edit it puts back is already listed. The designer's repeats with the
    /// same key on the same canvas within [`ActivityLog::COALESCING`] seconds move the last entry's
    /// time up and keep its before-values. Returns the id of the entry that holds the record.
    pub(crate) fn record(
        &mut self,
        record: ActivityRecord,
        canvas_id: &str,
        target: Option<CanvasInstanceId>,
        now: f64,
        can_revert: bool,
        replaying: bool,
    ) -> Option<String> {
        if record.origin.is_some() && replaying {
            return None;
        }
        if let (Some(key), Some(EditOrigin::Designer)) = (&record.coalesce_key, record.origin) {
            if let Some(last) = self.entries.back_mut() {
                let same_run = last.canvas_id == canvas_id
                    && last.origin == Some(EditOrigin::Designer)
                    && self.keys.get(&last.id) == Some(key)
                    && now - last.date < Self::COALESCING;
                if same_run {
                    last.date = now;
                    if record.kind != ActivityKind::Move {
                        last.summary = record.summary;
                    }
                    return Some(last.id.clone());
                }
            }
        }
        let entry = ActivityEntry {
            id: uuid_v4(),
            date: now,
            origin: record.origin,
            canvas_id: canvas_id.to_string(),
            kind: record.kind,
            summary: record.summary,
            can_revert,
        };
        let id = entry.id.clone();
        if let Some(inverse) = record.inverse {
            self.inverses.insert(id.clone(), inverse);
        }
        if let Some(key) = record.coalesce_key {
            self.keys.insert(id.clone(), key);
        }
        if let Some(target) = target {
            self.targets.insert(id.clone(), target);
        }
        self.entries.push_back(entry);
        while self.entries.len() > Self::LIMIT {
            if let Some(dropped) = self.entries.pop_front() {
                self.inverses.remove(&dropped.id);
                self.keys.remove(&dropped.id);
                self.targets.remove(&dropped.id);
            }
        }
        Some(id)
    }

    /// Canvases came or went: recompute every entry's `can_revert`. `check(inverse, canvas id,
    /// target)` is [`revertible`] against the board as it is now.
    pub(crate) fn refresh_revertability(
        &mut self,
        check: impl Fn(Option<&ActivityInverse>, &str, Option<CanvasInstanceId>) -> bool,
    ) {
        for entry in self.entries.iter_mut() {
            entry.can_revert = check(self.inverses.get(&entry.id), &entry.canvas_id, self.targets.get(&entry.id).copied());
        }
    }

    /// The board file was read again: entries stay listed, but nothing they point at is there any more.
    pub(crate) fn forget_inverses(&mut self) {
        self.inverses.clear();
        self.targets.clear();
        for entry in self.entries.iter_mut() {
            entry.can_revert = false;
        }
    }

    /// `activity.list`: the entries after the cursor `since`, oldest first, and a cursor for next
    /// time. An entry the designer's quick repeats merge into comes back with a later time and the
    /// same id.
    pub fn list(&self, since: Option<&str>) -> Result<Value, String> {
        let after = match since {
            None => None,
            Some(text) => match text.trim().parse::<f64>() {
                Ok(seconds) if seconds.is_finite() => Some(seconds),
                _ => return Err(format!("since must be a cursor from an earlier activity.list, not {text}")),
            },
        };
        let entries: Vec<Value> = self
            .entries
            .iter()
            .filter(|entry| after.is_none_or(|after| entry.date > after))
            .map(|entry| {
                let mut out = Map::new();
                out.insert("id".into(), Value::from(entry.id.clone()));
                out.insert("time".into(), Value::from(iso8601(entry.date)));
                out.insert("canvas".into(), Value::from(entry.canvas_id.clone()));
                out.insert("kind".into(), Value::from(entry.kind.as_str()));
                out.insert("summary".into(), Value::from(entry.summary.clone()));
                if let Some(origin) = entry.origin {
                    out.insert("who".into(), Value::from(origin.as_str()));
                }
                Value::Object(out)
            })
            .collect();
        let newest = self.entries.iter().map(|entry| entry.date).fold(None, |best: Option<f64>, date| {
            Some(best.map_or(date, |best| best.max(date)))
        });
        let cursor = newest.or(after).map_or_else(|| "0".to_string(), |seconds| seconds.to_string());
        Ok(json!({ "entries": entries, "cursor": cursor }))
    }
}

/// The label a dial shows: its own, or its id in sentence case.
pub fn dial_label(id: &str, specs: &[DialSpec]) -> String {
    match specs.iter().find(|spec| spec.id == id) {
        Some(spec) => spec.label.clone().unwrap_or_else(|| dotwork_runtime::schema::label_from_id(id)),
        None => id.to_string(),
    }
}

/// "Ink 1, Ink 2" for up to three dials, in the look's order, then "Ink 1, Ink 2, Ink 3 and 4 more".
pub fn dial_list(ids: &[String], specs: &[DialSpec]) -> String {
    let mut ordered: Vec<&String> = ids.iter().collect();
    ordered.sort_by_key(|id| specs.iter().position(|spec| spec.id == **id).unwrap_or(usize::MAX));
    let labels: Vec<String> = ordered.iter().map(|id| dial_label(id, specs)).collect();
    if labels.len() <= 3 {
        return labels.join(", ");
    }
    format!("{} and {} more", labels[..3].join(", "), labels.len() - 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotwork_runtime::eval::DialType;

    fn specs() -> Vec<DialSpec> {
        let mut ink = DialSpec::new("ink_1", DialType::Color, json!("#000000"));
        ink.label = Some("Ink 1".into());
        vec![
            ink,
            DialSpec::new("ink_2", DialType::Color, json!("#000000")),
            DialSpec::new("grain", DialType::Number, json!(0.5)),
            DialSpec::new("seed", DialType::Seed, json!("a")),
            DialSpec::new("tone", DialType::Number, json!(0.5)),
        ]
    }

    #[test]
    fn dial_lists_follow_the_looks_order() {
        let ids: Vec<String> = ["grain", "ink_1"].iter().map(|s| s.to_string()).collect();
        assert_eq!(dial_list(&ids, &specs()), "Ink 1, Grain");
        let ids: Vec<String> = ["tone", "seed", "grain", "ink_2", "ink_1"].iter().map(|s| s.to_string()).collect();
        assert_eq!(dial_list(&ids, &specs()), "Ink 1, Ink 2, Grain and 2 more");
    }

    #[test]
    fn the_designers_repeats_share_an_entry_and_keep_its_inverse() {
        let mut log = ActivityLog::new();
        let canvas = CanvasInstanceId::fresh();
        let before = BTreeMap::from([("grain".to_string(), Some(json!(0.5)))]);
        let first = ActivityRecord::new(ActivityKind::Dials, Some(EditOrigin::Designer), "Set Grain")
            .with_inverse(ActivityInverse::Dials(before.clone()))
            .coalescing(Some("dials:grain".into()));
        let id = log.record(first.clone(), "c1", Some(canvas), 10.0, true, false).unwrap();
        let later = ActivityRecord {
            inverse: Some(ActivityInverse::Dials(BTreeMap::from([("grain".to_string(), Some(json!(0.6)))]))),
            ..first.clone()
        };
        assert_eq!(log.record(later.clone(), "c1", Some(canvas), 10.3, true, false).as_deref(), Some(id.as_str()));
        assert_eq!(log.len(), 1);
        assert_eq!(log.inverse(&id), Some(&ActivityInverse::Dials(before)));
        assert_eq!(log.newest().unwrap().date, 10.3);
        // Past the window, or from Claude, it's a new entry.
        assert_ne!(log.record(later.clone(), "c1", Some(canvas), 11.0, true, false).as_deref(), Some(id.as_str()));
        let claude = ActivityRecord { origin: Some(EditOrigin::Claude), ..later };
        log.record(claude.clone(), "c1", Some(canvas), 11.1, true, false);
        assert_eq!(log.len(), 3);
        // Nothing is recorded while undoing.
        assert_eq!(log.record(claude, "c1", Some(canvas), 11.2, true, true), None);
        assert_eq!(log.len(), 3);
    }

    #[test]
    fn the_log_keeps_the_newest_five_hundred() {
        let mut log = ActivityLog::new();
        for n in 0..(ActivityLog::LIMIT + 20) {
            let record = ActivityRecord::new(ActivityKind::Move, Some(EditOrigin::Claude), format!("Moved {n}"))
                .with_inverse(ActivityInverse::Position(vec![0.0, 0.0]));
            log.record(record, "c1", Some(CanvasInstanceId::fresh()), n as f64, true, false);
        }
        assert_eq!(log.len(), ActivityLog::LIMIT);
        assert_eq!(log.entries().last().unwrap().summary, "Moved 20");
        assert_eq!(log.inverses.len(), ActivityLog::LIMIT);
        assert_eq!(log.targets.len(), ActivityLog::LIMIT);
    }

    #[test]
    fn list_takes_a_cursor() {
        let mut log = ActivityLog::new();
        log.record(ActivityRecord::new(ActivityKind::FileChange, None, "look.metal changed"), "c1", None, 5.0, false, false);
        log.record(ActivityRecord::new(ActivityKind::Roll, Some(EditOrigin::Claude), "Rolled 3 dials"), "c1", None, 6.5, false, false);
        let all = log.list(None).unwrap();
        assert_eq!(all["entries"].as_array().unwrap().len(), 2);
        assert_eq!(all["entries"][0]["kind"], "fileChange");
        assert!(all["entries"][0].get("who").is_none());
        assert_eq!(all["entries"][1]["who"], "claude");
        assert_eq!(all["cursor"], "6.5");
        let newer = log.list(Some("5")).unwrap();
        assert_eq!(newer["entries"].as_array().unwrap().len(), 1);
        let none = log.list(Some("6.5")).unwrap();
        assert_eq!(none["entries"].as_array().unwrap().len(), 0);
        assert_eq!(none["cursor"], "6.5");
        assert_eq!(log.list(Some("soon")).unwrap_err(), "since must be a cursor from an earlier activity.list, not soon");
    }

    #[test]
    fn revertibility_follows_the_instance_not_the_id() {
        let closed = CanvasInstanceId::fresh();
        let newcomer = CanvasInstanceId::fresh();
        let dials = ActivityInverse::Dials(BTreeMap::new());
        let put_back = ActivityInverse::PutBack { index: 0, selected: false };
        assert!(revertible(Some(&dials), Some(closed), Some(closed), false));
        // A new canvas took the id: the old entry mustn't act on it.
        assert!(!revertible(Some(&dials), Some(closed), Some(newcomer), false));
        assert!(revertible(Some(&put_back), Some(closed), None, true));
        assert!(!revertible(Some(&put_back), Some(closed), Some(newcomer), true));
        assert!(!revertible(None, Some(closed), Some(closed), false));
    }
}
