//! One canvas on a board (Dotwork's CanvasModel): its board entry, look, base dial values, locks,
//! the designer's held dials with Claude's deferred sets, the states run, page logs, takes and
//! candidate sweeps.
//!
//! A canvas never touches the undo stack or the activity log itself: each edit writes what to undo
//! and what to log into a [`Journal`] that its [`BoardSession`](crate::BoardSession) commits, bound to
//! this canvas's [`CanvasInstanceId`].

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use dotwork_runtime::eval::value::{from_f64, number, same};
use dotwork_runtime::eval::{self as eval, DialSpec, Refresh, Rng, RollMode, StateRun};
use dotwork_runtime::schema::{Candidate, CanvasSpec, GraphSpec, LayoutMetrics, Look, Origin};
use serde_json::{json, Map, Value};

use crate::activity::{dial_label, dial_list, ActivityInverse, ActivityKind, ActivityRecord};
use crate::clock::iso8601;
use crate::error::CommandError;
use crate::ids::CanvasInstanceId;
use crate::origin::EditOrigin;
use crate::undo::UndoAction;

/// Whether a canvas's renderer is up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanvasStatus {
    Loading,
    Ready,
    Failed(String),
}

impl CanvasStatus {
    pub fn word(&self) -> &'static str {
        match self {
            CanvasStatus::Loading => "loading",
            CanvasStatus::Ready => "ready",
            CanvasStatus::Failed(_) => "failed",
        }
    }

    pub fn is_failure(&self) -> bool {
        matches!(self, CanvasStatus::Failed(_))
    }

    /// `status`, and `error` when failed, as commands reply.
    pub fn fields(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("status".into(), Value::from(self.word()));
        if let CanvasStatus::Failed(message) = self {
            out.insert("error".into(), Value::from(message.clone()));
        }
        out
    }
}

/// One line a canvas's page logged (or the host's note on what it did).
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub time: f64,
    pub level: String,
    pub text: String,
}

/// What a roll did: the rolled values, the dials it skipped with why (`locked`, `held`,
/// `driven`), and whether a draw explored past a sweet spot.
pub type RollOutcome = (Map<String, Value>, BTreeMap<String, String>, bool);

/// A saved set of dial values.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub id: String,
    pub name: String,
    pub values: Map<String, Value>,
    pub created: f64,
}

impl Take {
    pub fn to_json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "values": self.values, "created": iso8601(self.created) })
    }
}

/// What a hold lease is holding.
#[derive(Clone, Debug, PartialEq)]
pub enum HoldTarget {
    /// The designer is dragging these dials.
    Dials(Vec<String>),
    /// The designer is previewing a candidate.
    Candidate(String),
}

/// What [`CanvasSession::preview_candidate`] shows.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewMode {
    Single(String),
    /// Numbers blend from `a` to `b` by `t`; other values switch at `t = 0.5`.
    Morph { a: String, b: String, t: f64 },
}

/// One undo registration an edit asks its board for.
#[derive(Clone, Debug)]
pub(crate) struct PendingUndo {
    pub name: String,
    pub action: UndoAction,
    /// The coalescing keys for an edit that may join the last one on this canvas.
    pub coalesce: Option<BTreeSet<String>>,
}

/// What an edit asks its board to register and log, and when.
#[derive(Debug)]
pub(crate) struct Journal {
    pub now: f64,
    pub undo: Vec<PendingUndo>,
    pub activity: Vec<ActivityRecord>,
    /// The board file changed.
    pub dirty: bool,
}

impl Journal {
    pub fn new(now: f64) -> Journal {
        Journal { now, undo: Vec::new(), activity: Vec::new(), dirty: false }
    }

    fn undo(&mut self, name: String, action: UndoAction, coalesce: Option<BTreeSet<String>>) {
        self.undo.push(PendingUndo { name, action, coalesce });
    }
}

/// The undo coalescing key for who edited.
fn origin_key(origin: EditOrigin) -> String {
    format!("@{}", origin.as_str())
}

/// How one dial edit is named and logged.
struct DialEdit {
    undo_name: String,
    kind: ActivityKind,
    origin: EditOrigin,
    /// The designer's quick repeats share an undo step and an activity entry.
    coalesce: bool,
    /// The activity summary, when it isn't the kind's own ("Set Ink", "Rolled 3 dials").
    summary: Option<String>,
}

/// A look as read from its folder: the typed file, its graph, and what the evaluator runs.
#[derive(Clone, Debug)]
pub struct LoadedLook {
    pub look: Look,
    pub graph: Option<GraphSpec>,
    pub runtime: eval::Look,
    /// Something wrong that doesn't stop the canvas (a graph.json that doesn't read).
    pub warnings: Vec<String>,
}

impl LoadedLook {
    /// Reads `look.json` text (and `graph.json` text, when the folder has one).
    pub fn from_texts(look_json: &str, graph_json: Option<&str>) -> Result<LoadedLook, String> {
        let look = Look::from_json(look_json).map_err(|error| error.to_string())?;
        let raw: Value = serde_json::from_str(look_json).map_err(|error| error.to_string())?;
        let runtime = eval::Look::from_value(&raw).map_err(|error| error.to_string())?;
        let mut warnings = Vec::new();
        let graph = match graph_json.map(GraphSpec::from_json) {
            None => None,
            Some(Ok(graph)) => Some(graph),
            Some(Err(error)) => {
                warnings.push(format!("graph.json: {error}"));
                None
            }
        };
        Ok(LoadedLook { look, graph, runtime, warnings })
    }
}

/// One canvas.
#[derive(Clone, Debug)]
pub struct CanvasSession {
    instance: CanvasInstanceId,
    spec: CanvasSpec,
    look_folder: Option<PathBuf>,
    look: Option<Look>,
    graph: Option<GraphSpec>,
    runtime: eval::Look,
    /// Base values for every dial, clamped.
    values: Map<String, Value>,
    locked: BTreeSet<String>,
    /// Dials the designer is holding, with their value when the hold began.
    held: BTreeMap<String, Option<Value>>,
    /// Claude's sets to held dials, applied on release.
    deferred: Map<String, Value>,
    run: StateRun,
    status: CanvasStatus,
    failing: bool,
    warnings: Vec<String>,
    logs: VecDeque<LogLine>,
    errors_since_load: Vec<LogLine>,
    move_start: Option<Vec<f64>>,
    new_from_claude: bool,
    takes: Vec<Take>,
    next_take: u64,
    candidates: BTreeMap<String, Candidate>,
    leases: BTreeMap<String, HoldTarget>,
    preview: Option<Map<String, Value>>,
    text_inputs: BTreeMap<String, String>,
}

impl CanvasSession {
    /// The page log keeps this many lines.
    pub const LOG_LIMIT: usize = 100;
    /// Canvas sizes run from 1 to this many pixels a side.
    pub const MAX_SIDE: f64 = 16384.0;

    /// A canvas for a board entry. `loaded` is `None` for a plain URL canvas, `Some(Err)` when the
    /// look didn't read (the canvas shows as failed with that message, which is logged).
    pub(crate) fn new(
        spec: CanvasSpec,
        look_folder: Option<PathBuf>,
        loaded: Option<Result<LoadedLook, String>>,
        journal: &mut Journal,
    ) -> CanvasSession {
        let mut canvas = CanvasSession {
            instance: CanvasInstanceId::fresh(),
            locked: spec.locked.iter().flatten().cloned().collect(),
            spec,
            look_folder,
            look: None,
            graph: None,
            runtime: eval::Look::default(),
            values: Map::new(),
            held: BTreeMap::new(),
            deferred: Map::new(),
            run: StateRun::new(&eval::Look::default(), Map::new()),
            status: CanvasStatus::Loading,
            failing: false,
            warnings: Vec::new(),
            logs: VecDeque::new(),
            errors_since_load: Vec::new(),
            move_start: None,
            new_from_claude: false,
            takes: Vec::new(),
            next_take: 1,
            candidates: BTreeMap::new(),
            leases: BTreeMap::new(),
            preview: None,
            text_inputs: BTreeMap::new(),
        };
        match loaded {
            None if canvas.spec.url.is_none() => {
                let message = "This canvas has no look and no url in the board file.".to_string();
                canvas.set_status(CanvasStatus::Failed(message), journal);
            }
            None => {}
            Some(Ok(loaded)) => canvas.take_look(loaded),
            Some(Err(message)) => canvas.set_status(CanvasStatus::Failed(message), journal),
        }
        canvas
    }

    fn take_look(&mut self, loaded: LoadedLook) {
        self.values = eval::resolved(&loaded.runtime.dials, self.spec.dials.as_ref());
        self.run = StateRun::new(&loaded.runtime, Map::new());
        self.warnings = loaded.warnings;
        self.look = Some(loaded.look);
        self.graph = loaded.graph;
        self.runtime = loaded.runtime;
        let base = self.base();
        self.run.refresh(&base, 0.0);
    }

    /// The look was read again (an edit on disk, `canvas.reload`): new specs, the canvas's own
    /// values kept where the dials still exist, the states clock kept. The canvas starts loading.
    pub(crate) fn replace_look(&mut self, loaded: Result<LoadedLook, String>, journal: &mut Journal) {
        match loaded {
            Err(message) => self.set_status(CanvasStatus::Failed(message), journal),
            Ok(loaded) => {
                let overrides = eval::overrides(&self.runtime.dials, &self.values);
                let overrides = if self.look.is_some() { Some(overrides) } else { self.spec.dials.clone() };
                self.values = eval::resolved(&loaded.runtime.dials, overrides.as_ref());
                self.run.set_look(&loaded.runtime);
                self.warnings = loaded.warnings;
                self.look = Some(loaded.look);
                self.graph = loaded.graph;
                self.runtime = loaded.runtime;
                let values = &self.values;
                self.held.retain(|id, _| values.contains_key(id));
                self.set_status(CanvasStatus::Loading, journal);
                let base = self.base();
                self.run.refresh(&base, journal.now);
            }
        }
    }

    // MARK: - Reading

    pub fn id(&self) -> &str {
        &self.spec.id
    }

    pub fn instance(&self) -> CanvasInstanceId {
        self.instance
    }

    /// The board entry as it stands (dials are the overrides, kept up to date).
    pub fn spec(&self) -> &CanvasSpec {
        &self.spec
    }

    pub(crate) fn spec_mut(&mut self) -> &mut CanvasSpec {
        &mut self.spec
    }

    pub fn look(&self) -> Option<&Look> {
        self.look.as_ref()
    }

    pub fn look_folder(&self) -> Option<&Path> {
        self.look_folder.as_deref()
    }

    pub fn graph(&self) -> Option<&GraphSpec> {
        self.graph.as_ref()
    }

    pub fn dial_specs(&self) -> &[DialSpec] {
        &self.runtime.dials
    }

    pub fn spec_for(&self, id: &str) -> Option<&DialSpec> {
        self.runtime.dials.iter().find(|spec| spec.id == id)
    }

    /// Base values for every dial.
    pub fn values(&self) -> &Map<String, Value> {
        &self.values
    }

    /// What shows: the base values (and any preview) through the states run.
    pub fn rendered(&self) -> &Map<String, Value> {
        self.run.rendered()
    }

    pub fn locked(&self) -> &BTreeSet<String> {
        &self.locked
    }

    pub fn is_held(&self, id: &str) -> bool {
        self.held.contains_key(id)
    }

    pub fn held(&self) -> Vec<String> {
        self.held.keys().cloned().collect()
    }

    /// Claude's values waiting for the designer to let go.
    pub fn deferred(&self) -> &Map<String, Value> {
        &self.deferred
    }

    pub fn status(&self) -> &CanvasStatus {
        &self.status
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn is_new_from_claude(&self) -> bool {
        self.new_from_claude
    }

    pub(crate) fn set_new_from_claude(&mut self, new: bool) {
        self.new_from_claude = new;
    }

    /// The designer is dragging this canvas right now.
    pub fn is_moving(&self) -> bool {
        self.move_start.is_some()
    }

    pub fn takes(&self) -> &[Take] {
        &self.takes
    }

    pub fn candidates(&self) -> impl Iterator<Item = &Candidate> {
        self.candidates.values()
    }

    pub fn text_input(&self, slot: &str) -> Option<&str> {
        self.text_inputs.get(slot).map(String::as_str)
    }

    /// The dials a state is setting right now, by the layer that sets them.
    pub fn driven(&self) -> BTreeMap<String, String> {
        self.run.dial_drivers().iter().map(|(dial, driver)| (dial.clone(), driver.layer.clone())).collect()
    }

    /// The look's name, else the URL, else the id (`CanvasModel.title`).
    pub fn title(&self) -> String {
        if let Some(look) = &self.look {
            return look.name.clone();
        }
        self.spec.url.clone().unwrap_or_else(|| self.spec.id.clone())
    }

    /// The output the canvas draws: the look's output of the spec's kind, or its first.
    pub fn output_kind(&self) -> Option<&'static str> {
        let from_look = self.look.as_ref().and_then(|look| look.output(self.spec.output)).map(|output| output.kind);
        from_look.or(self.spec.output).map(|kind| kind.as_str())
    }

    /// The values with any candidate or preset preview on top: what the states run starts from.
    fn base(&self) -> Map<String, Value> {
        let mut base = self.values.clone();
        if let Some(preview) = &self.preview {
            for (id, value) in preview {
                base.insert(id.clone(), value.clone());
            }
        }
        base
    }

    fn refresh(&mut self, now: f64) -> Refresh {
        let base = self.base();
        self.run.refresh(&base, now)
    }

    // MARK: - Checks

    /// `No dial x on c1. Dials: a, b` for ids the look doesn't have.
    pub fn check_dials(&self, ids: &[String]) -> Result<(), CommandError> {
        let known: HashSet<&str> = self.runtime.dials.iter().map(|spec| spec.id.as_str()).collect();
        let mut unknown: Vec<&str> = ids.iter().map(String::as_str).filter(|id| !known.contains(id)).collect();
        if unknown.is_empty() {
            return Ok(());
        }
        unknown.sort_unstable();
        unknown.dedup();
        let list: Vec<&str> = self.runtime.dials.iter().map(|spec| spec.id.as_str()).collect();
        Err(CommandError::new(format!(
            "No dial {} on {}. Dials: {}",
            unknown.join(", "),
            self.spec.id,
            if list.is_empty() { "none".to_string() } else { list.join(", ") }
        )))
    }

    /// Refuses the whole set when any id is unknown or any value has the wrong type, so nothing
    /// changes by half.
    pub fn check_values(&self, values: &Map<String, Value>) -> Result<(), CommandError> {
        let ids: Vec<String> = values.keys().cloned().collect();
        self.check_dials(&ids)?;
        check_values_against(values, &self.runtime.dials)
    }

    /// Claude can't move, resize or close a canvas the designer is dragging.
    pub fn check_not_moving(&self) -> Result<(), CommandError> {
        if self.is_moving() {
            return Err(CommandError::new(format!("The designer is moving {}.", self.spec.id)));
        }
        Ok(())
    }

    // MARK: - Dials

    /// Writes clamped values for known dials. Returns what each changed dial held before, and every
    /// known dial's clamped value.
    fn write_dials(&mut self, changes: &Map<String, Value>) -> (BTreeMap<String, Option<Value>>, Map<String, Value>) {
        let mut previous = BTreeMap::new();
        let mut applied = Map::new();
        for (id, raw) in changes {
            let Some(spec) = self.runtime.dials.iter().find(|spec| &spec.id == id) else { continue };
            let value = eval::clamp(spec, raw);
            applied.insert(id.clone(), value.clone());
            let old = self.values.get(id).cloned();
            if old.as_ref().is_some_and(|old| same(old, &value)) {
                continue;
            }
            previous.insert(id.clone(), old);
            self.values.insert(id.clone(), value);
        }
        (previous, applied)
    }

    /// Writes the dials back to the board entry as overrides.
    fn save_dials(&mut self, journal: &mut Journal) {
        let overrides = eval::overrides(&self.runtime.dials, &self.values);
        let dials = if overrides.is_empty() { None } else { Some(overrides) };
        if dials != self.spec.dials {
            self.spec.dials = dials;
            journal.dirty = true;
        }
    }

    /// One undo step and one activity entry for changed dials.
    fn register_dials(&self, previous: BTreeMap<String, Option<Value>>, edit: &DialEdit, journal: &mut Journal) {
        let changed: Vec<String> = previous.keys().cloned().collect();
        let mut keys: BTreeSet<String> = changed.iter().cloned().collect();
        keys.insert(origin_key(edit.origin));
        journal.undo(
            edit.undo_name.clone(),
            UndoAction::Dials { canvas: self.instance, previous: previous.clone() },
            edit.coalesce.then_some(keys),
        );
        let list = dial_list(&changed, &self.runtime.dials);
        let summary = edit.summary.clone().unwrap_or_else(|| match edit.kind {
            ActivityKind::Reset if changed.len() == self.runtime.dials.len() && changed.len() > 1 => {
                "Reset all dials".to_string()
            }
            ActivityKind::Reset => format!("Reset {list}"),
            ActivityKind::Roll if changed.len() == 1 => format!("Rolled {list}"),
            ActivityKind::Roll => format!("Rolled {} dials", changed.len()),
            _ => format!("Set {list}"),
        });
        journal.activity.push(
            ActivityRecord::new(edit.kind, Some(edit.origin), summary)
                .with_inverse(ActivityInverse::Dials(previous))
                .coalescing(edit.coalesce.then(|| format!("dials:{}", changed.join(",")))),
        );
    }

    /// Writes values and registers the edit (`CanvasModel.apply`). Inside the designer's own hold the
    /// release registers the one step instead. Returns every known dial's clamped value.
    fn apply(&mut self, values: &Map<String, Value>, edit: DialEdit, journal: &mut Journal) -> Map<String, Value> {
        let (previous, applied) = self.write_dials(values);
        if previous.is_empty() {
            return applied;
        }
        let in_hold = edit.origin == EditOrigin::Designer && previous.keys().all(|id| self.held.contains_key(id));
        if !in_hold {
            self.register_dials(previous, &edit, journal);
        }
        self.save_dials(journal);
        self.refresh(journal.now);
        applied
    }

    /// Sets dials, clamped; unknown ids are ignored (check first with
    /// [`CanvasSession::check_values`]). Claude's values for dials the designer is holding wait in
    /// [`CanvasSession::deferred`] and land on release. Returns the clamped values set now.
    pub(crate) fn set(&mut self, values: &Map<String, Value>, origin: EditOrigin, journal: &mut Journal) -> Map<String, Value> {
        let mut now = values.clone();
        if origin == EditOrigin::Claude {
            for (id, value) in values {
                if self.held.contains_key(id) {
                    self.deferred.insert(id.clone(), value.clone());
                    now.remove(id);
                }
            }
        }
        let single = match now.keys().collect::<Vec<_>>().as_slice() {
            [one] => self.spec_for(one).map(|_| dial_label(one, &self.runtime.dials)),
            _ => None,
        };
        let name = single.map_or_else(|| "Change Dials".to_string(), |label| format!("Change {label}"));
        let edit = DialEdit {
            undo_name: origin.undo_name(&name),
            kind: ActivityKind::Dials,
            origin,
            coalesce: origin == EditOrigin::Designer,
            summary: None,
        };
        self.apply(&now, edit, journal)
    }

    /// Puts dials back as an undo or redo step (`None`: the default), registering the opposite step.
    /// Values are clamped to the dials as they are now; a dial that's gone is skipped.
    pub(crate) fn restore_dials(&mut self, previous: &BTreeMap<String, Option<Value>>, journal: &mut Journal) {
        let mut changes = Map::new();
        for (id, value) in previous {
            let Some(spec) = self.spec_for(id) else { continue };
            changes.insert(id.clone(), value.clone().unwrap_or_else(|| spec.default.clone()));
        }
        let (before, _) = self.write_dials(&changes);
        if before.is_empty() {
            return;
        }
        journal.undo(String::new(), UndoAction::Dials { canvas: self.instance, previous: before }, None);
        self.save_dials(journal);
        self.refresh(journal.now);
    }

    /// Rolls dials within their sweet spots ([`eval::roll_plan`]: the named ones unless locked or
    /// held, or every live, visible dial that isn't locked, held or driven by a state). Returns the
    /// rolled values, what was skipped with why, and whether a draw explored past a sweet spot.
    pub(crate) fn roll(
        &mut self,
        named: Option<&[String]>,
        origin: EditOrigin,
        mode: RollMode,
        rng: &mut Rng,
        journal: &mut Journal,
    ) -> RollOutcome {
        let locked: HashSet<String> = self.locked.iter().cloned().collect();
        let held: HashSet<String> = self.held.keys().cloned().collect();
        let driven: HashSet<String> = self.run.dial_drivers().keys().cloned().collect();
        let plan = eval::roll_plan(&self.runtime.dials, named, &locked, &held, &driven);
        let result = eval::roll(&self.runtime.dials, &self.values, Some(&plan.ids), &HashSet::new(), mode, rng);
        let rolled: Map<String, Value> = result.rolled.iter().map(|dial| (dial.id.clone(), dial.value.clone())).collect();
        let edit = DialEdit {
            undo_name: origin.undo_name("Roll Dials"),
            kind: ActivityKind::Roll,
            origin,
            coalesce: false,
            summary: None,
        };
        self.apply(&rolled, edit, journal);
        let explored = result.explored_outside_sweet();
        let mut skipped = plan.skipped;
        skipped.extend(result.skipped);
        (rolled, skipped, explored)
    }

    /// Resets dials to the look's defaults: the named ones (locked too) or every unlocked dial.
    /// Claude's resets leave held dials alone. Returns what was skipped with why.
    pub(crate) fn reset(&mut self, named: Option<&[String]>, origin: EditOrigin, journal: &mut Journal) -> BTreeMap<String, String> {
        let locked: HashSet<String> = self.locked.iter().cloned().collect();
        let held: HashSet<String> =
            if origin == EditOrigin::Claude { self.held.keys().cloned().collect() } else { HashSet::new() };
        let plan = eval::reset_plan(&self.runtime.dials, named, &locked, &held);
        let defaults: Map<String, Value> = plan
            .ids
            .iter()
            .filter_map(|id| self.spec_for(id).map(|spec| (id.clone(), spec.default.clone())))
            .collect();
        let name = match named {
            Some([one]) if self.spec_for(one).is_some() => format!("Reset {}", dial_label(one, &self.runtime.dials)),
            _ => "Reset Dials".to_string(),
        };
        let edit = DialEdit {
            undo_name: origin.undo_name(&name),
            kind: ActivityKind::Reset,
            origin,
            coalesce: false,
            summary: None,
        };
        self.apply(&defaults, edit, journal);
        plan.skipped
    }

    /// Locks or unlocks a dial: "Lock X" / "Unlock X". Nothing is logged.
    pub(crate) fn set_lock(&mut self, id: &str, lock: bool, origin: EditOrigin, journal: &mut Journal) {
        let changed = if lock { self.locked.insert(id.to_string()) } else { self.locked.remove(id) };
        if !changed {
            return;
        }
        self.spec.locked = if self.locked.is_empty() { None } else { Some(self.locked.iter().cloned().collect()) };
        let label = dial_label(id, &self.runtime.dials);
        let action = if lock { format!("Lock {label}") } else { format!("Unlock {label}") };
        journal.undo(
            origin.undo_name(&action),
            UndoAction::Lock { canvas: self.instance, dial: id.to_string(), lock: !lock, origin },
            None,
        );
        journal.dirty = true;
    }

    // MARK: - Holds

    /// The designer grabs a dial (a slider drag, a colour well): everything until release is one
    /// step, and Claude's sets to it wait.
    pub(crate) fn begin_hold(&mut self, id: &str) {
        if self.spec_for(id).is_some() && !self.held.contains_key(id) {
            self.held.insert(id.to_string(), self.values.get(id).cloned());
        }
    }

    /// The designer lets go of a dial: the hold becomes one "Change X" step and one "Set X" entry,
    /// then Claude's waiting value lands as Claude's edit. `true` when a waiting value landed.
    pub(crate) fn end_hold(&mut self, id: &str, journal: &mut Journal) -> bool {
        let Some(start) = self.held.remove(id) else { return false };
        let moved = match (&start, self.values.get(id)) {
            (Some(start), Some(now)) => !same(start, now),
            (None, None) => false,
            _ => true,
        };
        if moved {
            let label = dial_label(id, &self.runtime.dials);
            let previous = BTreeMap::from([(id.to_string(), start)]);
            let edit = DialEdit {
                undo_name: format!("Change {label}"),
                kind: ActivityKind::Dials,
                origin: EditOrigin::Designer,
                coalesce: false,
                summary: Some(format!("Set {label}")),
            };
            self.register_dials(previous, &edit, journal);
            self.save_dials(journal);
        }
        match self.deferred.remove(id) {
            Some(pending) => {
                let values = Map::from_iter([(id.to_string(), pending)]);
                self.set(&values, EditOrigin::Claude, journal);
                true
            }
            None => false,
        }
    }

    /// Lets go of every held dial, as a release would (a canvas closing, a page going away).
    pub(crate) fn end_all_holds(&mut self, journal: &mut Journal) {
        for id in self.held() {
            self.end_hold(&id, journal);
        }
    }

    // MARK: - Place and size

    /// Moves the canvas's top-left corner. During the designer's drag the position just follows;
    /// otherwise it's a "Move Canvas" step and a "Moved" entry (the designer's nudges share both).
    pub(crate) fn move_to(&mut self, position: Vec<f64>, origin: EditOrigin, journal: &mut Journal) {
        if position.len() != 2 || position == self.spec.position {
            return;
        }
        if origin == EditOrigin::Claude && self.is_moving() {
            return;
        }
        let old = std::mem::replace(&mut self.spec.position, position);
        journal.dirty = true;
        if self.move_start.is_some() {
            return;
        }
        let designer = origin == EditOrigin::Designer;
        let keys: BTreeSet<String> = ["@position".to_string(), origin_key(origin)].into_iter().collect();
        journal.undo(
            origin.undo_name("Move Canvas"),
            UndoAction::Position { canvas: self.instance, position: old.clone(), origin },
            designer.then_some(keys),
        );
        journal.activity.push(
            ActivityRecord::new(ActivityKind::Move, Some(origin), "Moved")
                .with_inverse(ActivityInverse::Position(old))
                .coalescing(designer.then(|| "move".to_string())),
        );
    }

    /// The designer starts dragging the canvas: moves until [`CanvasSession::end_move`] are one step.
    pub(crate) fn begin_move(&mut self) {
        if self.move_start.is_none() {
            self.move_start = Some(self.spec.position.clone());
        }
    }

    /// The drag ends. Cancelled, the canvas goes back where it started and nothing is registered.
    pub(crate) fn end_move(&mut self, cancel: bool, journal: &mut Journal) {
        let Some(start) = self.move_start.take() else { return };
        if start == self.spec.position {
            return;
        }
        if cancel {
            self.spec.position = start;
            journal.dirty = true;
            return;
        }
        journal.undo(
            "Move Canvas".to_string(),
            UndoAction::Position { canvas: self.instance, position: start.clone(), origin: EditOrigin::Designer },
            None,
        );
        journal.activity.push(
            ActivityRecord::new(ActivityKind::Move, Some(EditOrigin::Designer), "Moved")
                .with_inverse(ActivityInverse::Position(start)),
        );
    }

    /// "1080 × 1350", whole pixels.
    pub fn size_text(size: &[f64]) -> String {
        let side = |index: usize| size.get(index).copied().unwrap_or(0.0) as i64;
        format!("{} × {}", side(0), side(1))
    }

    pub(crate) fn resize(&mut self, size: Vec<f64>, origin: EditOrigin, journal: &mut Journal) {
        if size.len() != 2 || size == self.spec.size {
            return;
        }
        if origin == EditOrigin::Claude && self.is_moving() {
            return;
        }
        let summary = format!("Resized to {}", CanvasSession::size_text(&size));
        let old = std::mem::replace(&mut self.spec.size, size);
        journal.undo(
            origin.undo_name("Resize Canvas"),
            UndoAction::Size { canvas: self.instance, size: old.clone(), origin },
            None,
        );
        journal
            .activity
            .push(ActivityRecord::new(ActivityKind::Resize, Some(origin), summary).with_inverse(ActivityInverse::Size(old)));
        journal.dirty = true;
    }

    // MARK: - Status and logs

    /// The host's report on the renderer. Starting to load starts a new stretch of log lines; the
    /// first failure logs a "failed" entry (its first line), and working again logs "recovered".
    pub(crate) fn set_status(&mut self, status: CanvasStatus, journal: &mut Journal) {
        if status == CanvasStatus::Loading && self.status != CanvasStatus::Loading {
            self.errors_since_load.clear();
        }
        match &status {
            CanvasStatus::Failed(message) if !self.failing => {
                self.failing = true;
                let first = message.split('\n').next().unwrap_or(message).to_string();
                journal.activity.push(ActivityRecord::new(ActivityKind::Failed, None, first));
            }
            CanvasStatus::Ready if self.failing => {
                self.failing = false;
                journal.activity.push(ActivityRecord::new(ActivityKind::Recovered, None, "Working again"));
            }
            _ => {}
        }
        self.status = status;
    }

    /// Files in the look changed and the host reloaded it: "look.metal changed", "a and 2 more changed".
    pub(crate) fn note_file_change(&mut self, names: &[String], journal: &mut Journal) {
        let mut names: Vec<String> = names
            .iter()
            .map(|name| Path::new(name).file_name().map_or_else(|| name.clone(), |n| n.to_string_lossy().into_owned()))
            .collect();
        names.sort();
        let summary = match names.as_slice() {
            [] => return,
            [one] => format!("{one} changed"),
            [first, rest @ ..] => format!("{first} and {} more changed", rest.len()),
        };
        journal.activity.push(ActivityRecord::new(ActivityKind::FileChange, None, summary));
    }

    /// A line from the page (or the host). Errors also count toward `app.status` until the next load.
    pub fn log(&mut self, level: &str, text: &str, now: f64) {
        let line = LogLine { time: now, level: level.to_string(), text: text.to_string() };
        if level == "error" {
            self.errors_since_load.push(line.clone());
            if self.errors_since_load.len() > Self::LOG_LIMIT {
                self.errors_since_load.remove(0);
            }
        }
        self.logs.push_back(line);
        while self.logs.len() > Self::LOG_LIMIT {
            self.logs.pop_front();
        }
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
        self.errors_since_load.clear();
    }

    pub fn errors_since_load(&self) -> &[LogLine] {
        &self.errors_since_load
    }

    /// `canvas.logs`: the last `limit` lines at `level` (any when `None`), oldest first.
    pub fn logs_json(&self, level: Option<&str>, limit: usize) -> Value {
        let lines: Vec<&LogLine> = self.logs.iter().filter(|line| level.is_none_or(|level| line.level == level)).collect();
        let start = lines.len().saturating_sub(limit);
        let lines: Vec<Value> = lines[start..]
            .iter()
            .map(|line| json!({ "time": iso8601(line.time), "level": line.level, "text": line.text, "from": "page" }))
            .collect();
        json!({ "canvas": self.spec.id, "lines": lines })
    }

    // MARK: - Inputs and states

    pub fn check_inputs(&self, values: &Map<String, Value>) -> Result<(), CommandError> {
        self.run.check_inputs(&self.spec.id, values).map_err(CommandError::from)
    }

    pub fn check_trigger(&self, input: &str) -> Result<(), CommandError> {
        self.run.check_trigger(&self.spec.id, input).map_err(CommandError::from)
    }

    /// The look's input ids.
    pub fn input_ids(&self) -> Vec<String> {
        self.runtime.inputs.iter().map(|input| input.id.clone()).collect()
    }

    /// The look's trigger inputs (taps).
    pub fn trigger_ids(&self) -> Vec<String> {
        self.runtime
            .inputs
            .iter()
            .filter(|input| input.kind == eval::InputKind::Trigger)
            .map(|input| input.id.clone())
            .collect()
    }

    /// Sets look inputs. `false` when nothing changed.
    pub fn set_inputs(&mut self, values: &Map<String, Value>, now: f64) -> bool {
        let base = self.base();
        self.run.set_inputs(&base, values, now).is_some()
    }

    /// Fires a trigger. `false` when no transition answered it.
    pub fn trigger(&mut self, input: &str, now: f64) -> bool {
        let base = self.base();
        self.run.trigger(&base, input, now)
    }

    /// The renderer is about to draw at `now`: starts the canvas clock on the first frame, then
    /// brings the rendered values up to `now`.
    pub fn frame(&mut self, now: f64) -> Refresh {
        let base = self.base();
        if self.run.clock_running() {
            self.run.refresh(&base, now)
        } else {
            self.run.start_clock(&base, now)
        }
    }

    /// The rendered values packed as `FlatDials` rows (one `float4` per dial, look order) into `out`.
    /// Returns how many rows were written. No allocation.
    pub fn pack_lt_dials(&self, out: &mut [[f32; 4]]) -> usize {
        eval::pack_lt_dials_into(self.run.rendered(), &self.runtime.dials, out)
    }

    /// Puts a layer in a state now (the web studio's `state-<layer>-<state>` scenes). `default` or
    /// an empty layer means the look's default layer.
    pub fn pin_state(&mut self, layer: &str, state: &str, now: f64) -> Result<Refresh, CommandError> {
        let layer_id = if self.run.machine().has_state(layer, state) {
            layer.to_string()
        } else if (layer == "default" || layer.is_empty()) && self.run.machine().has_state("", state) {
            String::new()
        } else {
            return Err(CommandError::new(format!("{} has no state {state} on layer {layer}.", self.spec.id)));
        };
        let base = self.base();
        Ok(self.run.pin_layers(&base, &[(layer_id, state.to_string())], now))
    }

    /// Shows a look preset's values over the base values without changing them (`None`: no preview).
    pub(crate) fn preview_preset(&mut self, preset: Option<&str>, now: f64) -> Result<(), CommandError> {
        self.preview = match preset {
            None => None,
            Some(id) => Some(self.preset_values(id)?),
        };
        self.refresh(now);
        Ok(())
    }

    /// Whether the look has a preset with this id.
    pub fn has_preset(&self, id: &str) -> bool {
        self.runtime.preset(id).is_some()
    }

    fn preset_values(&self, id: &str) -> Result<Map<String, Value>, CommandError> {
        let preset = self.runtime.preset(id).ok_or_else(|| {
            let ids: Vec<&str> = self.runtime.presets.iter().map(|preset| preset.id.as_str()).collect();
            CommandError::new(format!(
                "No preset {id} on {}. Presets: {}",
                self.spec.id,
                if ids.is_empty() { "none".to_string() } else { ids.join(", ") }
            ))
        })?;
        Ok(preset
            .values
            .iter()
            .filter(|(dial, _)| self.spec_for(dial).is_some())
            .map(|(dial, value)| (dial.clone(), value.clone()))
            .collect())
    }

    /// Applies a look preset as one edit; with `clear`, every other dial goes back to its default.
    pub(crate) fn apply_preset(
        &mut self,
        id: &str,
        clear: bool,
        origin: EditOrigin,
        journal: &mut Journal,
    ) -> Result<Map<String, Value>, CommandError> {
        let mut values = Map::new();
        if clear {
            for spec in &self.runtime.dials {
                values.insert(spec.id.clone(), spec.default.clone());
            }
        }
        values.extend(self.preset_values(id)?);
        let edit = DialEdit {
            undo_name: origin.undo_name("Apply Preset"),
            kind: ActivityKind::Dials,
            origin,
            coalesce: false,
            summary: Some(format!("Applied preset {id}")),
        };
        Ok(self.apply(&values, edit, journal))
    }

    /// Starts the states run over: inputs cleared, layers back at their initial states, the clock
    /// restarted at `now`.
    pub fn reset_sim(&mut self, now: f64) -> Refresh {
        self.run = StateRun::new(&self.runtime, Map::new());
        let base = self.base();
        self.run.start_clock(&base, now)
    }

    /// Text slots the web studio fills (`set_input` with `kind: text`).
    pub(crate) fn set_text_input(&mut self, slot: &str, text: &str) {
        self.text_inputs.insert(slot.to_string(), text.to_string());
    }

    // MARK: - Takes

    /// Keeps the current values under a name. Takes live with the session, not in the board file.
    pub(crate) fn save_take(&mut self, name: Option<&str>, now: f64) -> Take {
        let id = format!("t{}", self.next_take);
        self.next_take += 1;
        let take = Take {
            name: name.map(str::to_string).unwrap_or_else(|| format!("Take {}", self.takes.len() + 1)),
            id,
            values: self.values.clone(),
            created: now,
        };
        self.takes.push(take.clone());
        take
    }

    /// Puts a take's values back as one edit.
    pub(crate) fn apply_take(&mut self, id: &str, origin: EditOrigin, journal: &mut Journal) -> Result<Map<String, Value>, CommandError> {
        let take = self.takes.iter().find(|take| take.id == id).cloned().ok_or_else(|| self.no_take(id))?;
        let edit = DialEdit {
            undo_name: origin.undo_name("Apply Take"),
            kind: ActivityKind::Dials,
            origin,
            coalesce: false,
            summary: Some(format!("Applied {}", take.name)),
        };
        Ok(self.apply(&take.values, edit, journal))
    }

    pub(crate) fn delete_take(&mut self, id: &str) -> Result<Take, CommandError> {
        let index = self.takes.iter().position(|take| take.id == id).ok_or_else(|| self.no_take(id))?;
        Ok(self.takes.remove(index))
    }

    fn no_take(&self, id: &str) -> CommandError {
        let ids: Vec<&str> = self.takes.iter().map(|take| take.id.as_str()).collect();
        CommandError::new(format!(
            "No take {id} on {}. Takes: {}",
            self.spec.id,
            if ids.is_empty() { "none".to_string() } else { ids.join(", ") }
        ))
    }

    // MARK: - Candidates

    /// `count` candidates, each a roll from the seed `<prefix>-<n>` over the dials a roll covers
    /// (locked, held and driven dials left alone; with `ignore_locks`, locked dials roll too). The
    /// same prefix on the same values gives the same candidates.
    pub(crate) fn generate_sweep(
        &mut self,
        count: usize,
        prefix: &str,
        mode: RollMode,
        ignore_locks: bool,
        origin: EditOrigin,
    ) -> Vec<Candidate> {
        let locked: HashSet<String> = if ignore_locks { HashSet::new() } else { self.locked.iter().cloned().collect() };
        let held: HashSet<String> = self.held.keys().cloned().collect();
        let driven: HashSet<String> = self.run.dial_drivers().keys().cloned().collect();
        let plan = eval::roll_plan(&self.runtime.dials, None, &locked, &held, &driven);
        let mut out = Vec::with_capacity(count);
        for n in 1..=count {
            let id = format!("{prefix}-{n}");
            let mut rng = Rng::from_seed_str(&id);
            let result = eval::roll(&self.runtime.dials, &self.values, Some(&plan.ids), &HashSet::new(), mode, &mut rng);
            let candidate = Candidate {
                id: id.clone(),
                label: format!("Variant {n}"),
                origin: match origin {
                    EditOrigin::Designer => Origin::Human,
                    EditOrigin::Claude => Origin::Ai,
                },
                note: None,
                patches: result.rolled.iter().map(|dial| (dial.id.clone(), dial.value.clone())).collect(),
                explored_outside_sweet: result.explored_outside_sweet(),
                unknown: Map::new(),
            };
            self.candidates.insert(id, candidate.clone());
            out.push(candidate);
        }
        out
    }

    /// A candidate's patches by dial id (`node.dial` keys read as `dial`), limited to `subset`.
    fn patches(&self, id: &str, subset: Option<&[String]>) -> Result<Map<String, Value>, CommandError> {
        let candidate = self.candidates.get(id).ok_or_else(|| {
            let ids: Vec<&str> = self.candidates.keys().map(String::as_str).collect();
            CommandError::new(format!(
                "No candidate {id} on {}. Candidates: {}",
                self.spec.id,
                if ids.is_empty() { "none".to_string() } else { ids.join(", ") }
            ))
        })?;
        Ok(candidate
            .patches
            .iter()
            .map(|(key, value)| (key.split_once('.').map_or(key.as_str(), |(_, dial)| dial).to_string(), value.clone()))
            .filter(|(dial, _)| self.spec_for(dial).is_some())
            .filter(|(dial, _)| subset.is_none_or(|subset| subset.contains(dial)))
            .collect())
    }

    /// Starts a hold lease (the web studio's `begin_hold`).
    pub(crate) fn begin_lease(&mut self, lease: &str, target: HoldTarget) -> Result<(), CommandError> {
        match &target {
            HoldTarget::Candidate(id) => {
                self.patches(id, None)?;
            }
            HoldTarget::Dials(ids) => {
                self.check_dials(ids)?;
                for id in ids {
                    self.begin_hold(id);
                }
            }
        }
        self.leases.insert(lease.to_string(), target);
        Ok(())
    }

    /// Ends a lease: a candidate preview goes away (or, with `apply`, lands as an edit); held dials
    /// are let go as [`CanvasSession::end_hold`] does.
    pub(crate) fn end_lease(&mut self, lease: &str, apply: bool, origin: EditOrigin, journal: &mut Journal) -> Result<(), CommandError> {
        let target =
            self.leases.remove(lease).ok_or_else(|| CommandError::new(format!("No hold {lease} on {}.", self.spec.id)))?;
        match target {
            HoldTarget::Candidate(id) => {
                self.preview = None;
                if apply {
                    self.apply_candidate(&id, None, origin, journal)?;
                } else {
                    self.refresh(journal.now);
                }
            }
            HoldTarget::Dials(ids) => {
                for id in ids {
                    self.end_hold(&id, journal);
                }
            }
        }
        Ok(())
    }

    /// Shows a candidate (or a blend of two) over the base values without changing them. Needs a
    /// candidate lease.
    pub(crate) fn preview_candidate(&mut self, lease: &str, mode: &PreviewMode, now: f64) -> Result<(), CommandError> {
        if !matches!(self.leases.get(lease), Some(HoldTarget::Candidate(_))) {
            return Err(CommandError::new(format!("Hold {lease} isn't previewing a candidate on {}.", self.spec.id)));
        }
        let preview = match mode {
            PreviewMode::Single(id) => self.patches(id, None)?,
            PreviewMode::Morph { a, b, t } => {
                let from = self.patches(a, None)?;
                let to = self.patches(b, None)?;
                let t = t.clamp(0.0, 1.0);
                let mut blend = Map::new();
                for id in from.keys().chain(to.keys()) {
                    let start = from.get(id).or_else(|| self.values.get(id)).cloned().unwrap_or(Value::Null);
                    let end = to.get(id).or_else(|| self.values.get(id)).cloned().unwrap_or(Value::Null);
                    let x = if start.is_number() { number(&start) } else { None };
                    let y = if end.is_number() { number(&end) } else { None };
                    let value = match (x, y) {
                        (Some(x), Some(y)) => from_f64(x + (y - x) * t),
                        _ if t < 0.5 => start,
                        _ => end,
                    };
                    let value = match self.spec_for(id) {
                        Some(spec) => eval::clamp(spec, &value),
                        None => value,
                    };
                    blend.insert(id.clone(), value);
                }
                blend
            }
        };
        self.preview = Some(preview);
        self.refresh(now);
        Ok(())
    }

    /// Applies a candidate's patches (or a subset) as one edit: "Apply Variant", "Applied Variant 2".
    pub(crate) fn apply_candidate(
        &mut self,
        id: &str,
        subset: Option<&[String]>,
        origin: EditOrigin,
        journal: &mut Journal,
    ) -> Result<Map<String, Value>, CommandError> {
        let patches = self.patches(id, subset)?;
        let label = self.candidates.get(id).map_or_else(|| id.to_string(), |candidate| candidate.label.clone());
        let edit = DialEdit {
            undo_name: origin.undo_name("Apply Variant"),
            kind: ActivityKind::Dials,
            origin,
            coalesce: false,
            summary: Some(format!("Applied {label}")),
        };
        Ok(self.apply(&patches, edit, journal))
    }

    // MARK: - JSON views

    /// One canvas as `board.list` and `app.status` describe it.
    pub fn describe(&self, selected: Option<&str>) -> Value {
        let mut out = Map::new();
        out.insert("id".into(), Value::from(self.spec.id.clone()));
        out.insert("title".into(), Value::from(self.title()));
        out.insert("size".into(), numbers(&self.spec.size));
        out.insert("position".into(), numbers(&self.spec.position));
        out.insert("selected".into(), Value::Bool(selected == Some(self.spec.id.as_str())));
        if let Some(name) = &self.spec.name {
            out.insert("name".into(), Value::from(name.clone()));
        }
        if let Some(page) = &self.spec.page {
            out.insert("page".into(), Value::from(page.clone()));
        }
        if let Some(look) = &self.spec.look {
            out.insert("look".into(), Value::from(look.clone()));
        }
        if let Some(folder) = &self.look_folder {
            out.insert("folder".into(), Value::from(folder.display().to_string()));
        }
        if let Some(url) = &self.spec.url {
            out.insert("url".into(), Value::from(url.clone()));
        }
        if let Some(output) = self.output_kind() {
            out.insert("output".into(), Value::from(output));
        }
        if !self.warnings.is_empty() {
            out.insert("warnings".into(), Value::from(self.warnings.clone()));
        }
        if self.new_from_claude {
            out.insert("new".into(), Value::Bool(true));
        }
        out.extend(self.status.fields());
        Value::Object(out)
    }

    /// `dials.get`.
    pub fn dials_json(&self) -> Value {
        let driven = self.driven();
        let specs: Vec<Value> = self
            .look
            .as_ref()
            .map(|look| look.dials.iter().map(|dial| serde_json::to_value(dial).unwrap_or(Value::Null)).collect())
            .unwrap_or_default();
        let rendered: Map<String, Value> = self
            .run
            .rendered()
            .iter()
            .filter(|(id, _)| driven.contains_key(*id))
            .map(|(id, value)| (id.clone(), value.clone()))
            .collect();
        json!({
            "canvas": self.spec.id,
            "dials": specs,
            "values": self.values,
            "locked": self.locked.iter().collect::<Vec<_>>(),
            "driven": driven,
            "rendered": rendered,
        })
    }

    /// One dial for `graph.get`: its spec with its base value, and what shows when a state sets it.
    fn dial_json(&self, id: &str, driven: &BTreeMap<String, String>) -> Option<Value> {
        let spec = self.look.as_ref()?.dials.iter().find(|dial| dial.id == id)?;
        let Value::Object(mut out) = serde_json::to_value(spec).ok()? else { return None };
        out.insert("value".into(), self.values.get(id).cloned().unwrap_or(Value::Null));
        if let Some(layer) = driven.get(id) {
            out.insert("driven".into(), Value::from(layer.clone()));
            out.insert("rendered".into(), self.run.rendered().get(id).cloned().unwrap_or(Value::Null));
        }
        Some(Value::Object(out))
    }

    /// `graph.get`: the node view, graph.json's or the fallback one, laid out.
    pub fn graph_json(&self) -> Result<Value, CommandError> {
        let look = self
            .look
            .as_ref()
            .ok_or_else(|| CommandError::new(format!("{} shows no look, so it has no node view.", self.spec.id)))?;
        let view = self.graph.clone().unwrap_or_else(|| GraphSpec::fallback(look)).laid_out(&LayoutMetrics::default());
        let driven = self.driven();
        let nodes: Vec<Value> = view
            .nodes
            .iter()
            .map(|node| {
                let mut out = Map::new();
                out.insert("id".into(), Value::from(node.id.clone()));
                out.insert("title".into(), Value::from(node.title.clone()));
                if let Some(note) = &node.note {
                    out.insert("note".into(), Value::from(note.clone()));
                }
                if let Some(position) = &node.position {
                    out.insert("position".into(), numbers(position));
                }
                let dials: Vec<Value> = node.dials.iter().filter_map(|id| self.dial_json(id, &driven)).collect();
                out.insert("dials".into(), Value::from(dials));
                let missing: Vec<&String> = node.dials.iter().filter(|id| self.spec_for(id).is_none()).collect();
                if !missing.is_empty() {
                    out.insert("unknownDials".into(), json!(missing));
                }
                Value::Object(out)
            })
            .collect();
        Ok(json!({
            "canvas": self.spec.id,
            "source": if self.graph.is_some() { "graph.json" } else { "fallback" },
            "nodes": nodes,
            "wires": serde_json::to_value(&view.wires).unwrap_or(Value::Null),
        }))
    }

    /// Each layer's state and progress (3 decimals) with the dials it owns, the default layer first,
    /// then the look's order.
    pub fn layers_json(&self) -> Value {
        let order: Vec<&str> = self
            .look
            .as_ref()
            .and_then(|look| look.layers.as_ref())
            .map(|layers| layers.iter().map(|layer| layer.id.as_str()).collect())
            .unwrap_or_default();
        let mut ids: Vec<&String> = self.run.layer_status().keys().collect();
        ids.sort_by_key(|id| (order.iter().position(|o| *o == id.as_str()).map_or(0, |i| i + 1), (*id).clone()));
        let owned = self.run.state_owned_dials();
        let layers: Vec<Value> = ids
            .into_iter()
            .map(|id| {
                let status = &self.run.layer_status()[id];
                let dials: Vec<&String> = owned.iter().filter(|(_, layer)| *layer == id).map(|(dial, _)| dial).collect();
                json!({
                    "id": id,
                    "state": status.state,
                    "progress": from_f64((status.progress * 1000.0).round() / 1000.0),
                    "dials": dials,
                })
            })
            .collect();
        Value::from(layers)
    }

    /// `states.get`: inputs with their values, states, transitions and layers.
    pub fn states_json(&self, now: f64) -> Value {
        let look = self.look.as_ref();
        let inputs: Vec<Value> = look
            .and_then(|look| look.inputs.as_ref())
            .map(|inputs| {
                inputs
                    .iter()
                    .map(|input| {
                        let mut value = serde_json::to_value(input).unwrap_or(Value::Null);
                        if let Value::Object(out) = &mut value {
                            out.insert("value".into(), self.run.input_values().get(&input.id).cloned().unwrap_or(Value::Null));
                        }
                        value
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "canvas": self.spec.id,
            "time": from_f64((self.run.canvas_time(now) * 1000.0).round() / 1000.0),
            "moving": self.run.is_transitioning(),
            "inputs": inputs,
            "states": look.and_then(|look| look.states.as_ref()).map_or(json!([]), |states| json!(states)),
            "transitions": look.and_then(|look| look.transitions.as_ref()).map_or(json!([]), |list| json!(list)),
            "layers": self.layers_json(),
        })
    }

    /// The inputs as set now, for `inputs.set`.
    pub fn input_values(&self) -> &Map<String, Value> {
        self.run.input_values()
    }
}

/// `AppCommands.checkValues`: every problem, sorted by dial id, or none.
pub(crate) fn check_values_against(values: &Map<String, Value>, specs: &[DialSpec]) -> Result<(), CommandError> {
    let mut ids: Vec<&String> = values.keys().collect();
    ids.sort();
    let problems: Vec<String> = ids
        .into_iter()
        .filter_map(|id| specs.iter().find(|spec| &spec.id == id).and_then(|spec| eval::check(spec, &values[id])))
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(CommandError::new(format!("{}. Nothing was changed.", problems.join("; "))))
    }
}

/// Numbers as JSON, whole ones without a decimal point.
pub(crate) fn numbers(values: &[f64]) -> Value {
    Value::from(values.iter().map(|value| from_f64(*value)).collect::<Vec<_>>())
}
