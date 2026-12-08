//! Sub-skins (docs/skin-dsl-and-springs.md, sections 4.2 and 4.3). A `kind: "skin"` pass is
//! compile-time only: [`compose`] reads a skin's sub-skins through the caller's reader and flattens
//! them in, so neither the package a `.dotwork` carries nor its recipe has a `skin` pass left.
//!
//! - A skin pass's `ref` is a skin folder inside the skin's own: a relative path with no `.` or `..`
//!   step, read through the same reader. Sub-skins nest at most [`MAX_DEPTH`] deep, and a skin that
//!   comes back round into its own chain (by id) is refused.
//! - Each pass of a sub-skin becomes a pass, a document node and a module of its own, named
//!   `<skin pass>__<pass>` ([`SUB_SKIN_SEPARATOR`], `finish__print`): never a dot, which names a
//!   port, nor a slash, which names a node's param. Its module is the sub-skin's own lowering, the
//!   sub-skin's params by their own ids, so its WGSL compiles against the params it names; its entry
//!   and `uses` are read in the sub-skin's folder.
//! - What fills a slot of the skin pass (its `slots`, or an edge into it) feeds every pass that
//!   reads that slot in the sub-skin; what reads the skin pass's output reads the sub-skin's output.
//!   A sub-skin slot the skin pass doesn't fill, and that a pass reads, becomes a slot of the skin,
//!   named the same way.
//! - Only `expose`d params join the interface, on the sub-skin node the param reaches first (its
//!   output's). A `pin` holds on every sub-skin node with the param. A `$root` role adds the
//!   sub-skin's params of that role to the skin's role, starting at the value of the skin's param of
//!   that role and following it through the skin's scenes. Everything else of the sub-skin's (its
//!   other params, scenes, cues and drivers) stays inside it: its scenes remain its modules' presets.
//! - A sub-skin's `prepare` and `bake` stages (its `ml` passes, its passes at those stages) become
//!   the skin's ([`stages`]). A skin pass at an earlier stage than `live` mounts its sub-skin there:
//!   a sub-skin pass that would run later runs at the mount's stage, and the sub-skin must still hold
//!   (a `wgsl` pass mounted at `prepare` doesn't).
//! - The flattened skin needs every runtime its sub-skins do: it carries their declared
//!   `capabilities`, and its runtime class (the one it declares, else the widest its passes and
//!   sub-skins need) must run each sub-skin, so a `brushwork` sub-skin never quietly becomes part of
//!   a `sandboxed-gpu` skin. The flattened recipe is checked like any skin (its DAG across the
//!   sub-skins' edges, the stage order, the capabilities).
//!
//! Nothing here records a folder, so the same skin read from anywhere, through any reader, flattens
//! to the same package.

mod stages;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_runtime::schema::skin::{
    split_port, Capability, Edge, Pass, PassKind, Skin as Recipe, Slot, Stage, RECIPE_KEY, ROOT_ROLE_PREFIX, SKIN_FILE,
};
use dotwork_runtime::schema::{
    DocumentEdge, DocumentNode, ParamSpec, ParamTarget, PortRef, PublicRole, PublicSlot, RuntimeClass, Skin as Package,
    SlotSpec,
};
use serde_json::Map;

use crate::export::compile::ReadFile;
use crate::export::container::is_safe_entry_path;
use crate::export::error::{ExportError, Result};

/// Between a skin pass's id and the id of one of its sub-skin's passes, once flattened
/// (`finish__print`): the pass's id, its document node's and its module's (its shader key).
pub const SUB_SKIN_SEPARATOR: &str = "__";

/// How deep sub-skins may nest.
const MAX_DEPTH: usize = 8;

/// A skin with its sub-skins flattened in ([`compose`]).
pub(crate) struct Composed {
    /// The package skin, its flattened recipe at `unknown.recipe`.
    pub(crate) package: Package,
    /// What the flattened passes need: the skin's `runtimeClass`, else the widest its passes and
    /// sub-skins need.
    pub(crate) runtime_class: RuntimeClass,
    /// The folder each pass from a sub-skin reads its entry and `uses` in, by its flattened id (its
    /// shader key). Every other pass reads in the skin's own folder.
    pub(crate) folders: BTreeMap<String, PathBuf>,
}

/// Whether a skin has a sub-skin to flatten.
pub(crate) fn has_sub_skins(skin: &Recipe) -> bool {
    skin.passes.iter().any(|pass| pass.kind == PassKind::Skin)
}

/// A file's text, read through `read`.
pub(crate) fn read_text(read: ReadFile<'_>, path: &Path) -> Result<String> {
    String::from_utf8(read(path)?).map_err(|_| ExportError::io(path, "The file isn't UTF-8 text."))
}

/// The skin of the folder `dir` (read already) with every sub-skin flattened in. A skin with
/// problems is refused like any skin; a sub-skin that doesn't read or hold is refused with its `ref`
/// in front of what's wrong.
pub(crate) fn compose(dir: &Path, skin: Recipe, read: ReadFile<'_>) -> Result<Composed> {
    let problems = skin.validate().problems;
    if !problems.is_empty() {
        return Err(ExportError::Bundle(problems));
    }
    let flat = flatten(dir, skin, read, &mut Vec::new())?;
    Ok(Composed { runtime_class: flat.runtime_class, package: flat.package, folders: flat.folders })
}

/// One skin, its sub-skins flattened in.
struct Flat {
    /// The skin with no `skin` pass: its sub-skins' passes in their places, the edges, slots and
    /// output rewired to them.
    recipe: Recipe,
    /// Its lowering, with its sub-skins' merged in.
    package: Package,
    /// Where each of its params lands, by id: one of its own on every node it draws (its output's
    /// first); an exposed sub-skin param where it lands in the sub-skin.
    reach: BTreeMap<String, Vec<ParamTarget>>,
    /// The folder of each pass from a sub-skin, by flattened id.
    folders: BTreeMap<String, PathBuf>,
    /// What runs it ([`inline_class`]).
    runtime_class: RuntimeClass,
}

/// A sub-skin a skin mounts, as the skin's flattening checks it.
struct Mounted {
    /// `Pass "finish" (skins/print)`.
    name: String,
    runtime_class: RuntimeClass,
    /// What it declares, its own sub-skins' carried in.
    capabilities: Option<Vec<Capability>>,
}

fn refused(message: String) -> ExportError {
    ExportError::Refused(message)
}

/// Whether a pass is drawn by a document node of its own.
fn draws(pass: &Pass) -> bool {
    !matches!(pass.kind, PassKind::Ml | PassKind::Skin)
}

/// `skin` (from `dir`, valid) lowered, each of its skin passes flattened in. `chain` holds the ids
/// of the skins it is inside.
fn flatten(dir: &Path, skin: Recipe, read: ReadFile<'_>, chain: &mut Vec<String>) -> Result<Flat> {
    let package = skin.lower()?;
    let mut recipe = skin.clone();
    recipe.output = skin.output_port().map(|(pass, port)| format!("{pass}.{port}"));
    let mut flat = Flat {
        recipe,
        package,
        reach: own_reach(&skin),
        folders: BTreeMap::new(),
        runtime_class: skin.effective_runtime_class(),
    };
    chain.push(skin.id.clone());
    let mut outputs: BTreeMap<String, (String, PortRef)> = BTreeMap::new();
    let mut mounted: Vec<Mounted> = Vec::new();
    for pass in skin.passes.iter().filter(|pass| pass.kind == PassKind::Skin) {
        let reference = sub_skin_ref(pass)?;
        let sub_dir = dir.join(reference);
        let sub = load(&sub_dir, reference, &pass.effective_stage(), read, chain)?;
        mounted.push(Mounted {
            name: format!("Pass \"{}\" ({reference})", pass.id),
            runtime_class: sub.runtime_class.clone(),
            capabilities: sub.recipe.capabilities.clone(),
        });
        let output = merge(&mut flat, &skin, pass, sub, &sub_dir, reference)?;
        outputs.insert(pass.id.clone(), output);
    }
    chain.pop();
    rewire_outputs(&mut flat, &outputs);
    stages::connect_flattened(&mut flat.package, &flat.recipe);
    check_unique(&flat)?;
    if !mounted.is_empty() {
        inline_class(&mut flat, &skin, &mounted)?;
        carry_capabilities(&mut flat.recipe, &skin, &mounted);
        let problems = flat.recipe.validate().problems;
        if !problems.is_empty() {
            let id = &skin.id;
            return Err(ExportError::Bundle(
                problems.into_iter().map(|problem| format!("{id}, its sub-skins flattened: {problem}")).collect(),
            ));
        }
    }
    flat.package.unknown.remove(RECIPE_KEY);
    flat.package.recipe = Some(flat.recipe.to_value());
    Ok(flat)
}

/// Where a runtime class sits among what passes need (as [`Recipe::effective_runtime_class`] picks
/// it): a player of a wider class runs a narrower class's passes too.
fn class_rank(class: &RuntimeClass) -> Option<u8> {
    match class {
        RuntimeClass::SandboxedGpu => Some(0),
        RuntimeClass::Brushwork => Some(1),
        RuntimeClass::WebFrame => Some(2),
        _ => None,
    }
}

/// Whether a skin of class `skin` runs a sub-skin of class `sub` inlined.
fn runs_in(sub: &RuntimeClass, skin: &RuntimeClass) -> bool {
    sub == skin || matches!((class_rank(sub), class_rank(skin)), (Some(sub), Some(skin)) if sub <= skin)
}

/// The flattened skin's runtime class: the one it declares, else the widest of what its flattened
/// passes and its sub-skins need. A sub-skin that class can't run is refused, never inlined into it
/// (a `brushwork` one in a `sandboxed-gpu` skin would lose its runtime and quietly become a GPU
/// skin). The recipe says the class when its passes alone wouldn't.
fn inline_class(flat: &mut Flat, skin: &Recipe, mounted: &[Mounted]) -> Result<()> {
    let class = match &skin.runtime_class {
        Some(declared) => declared.clone(),
        None => mounted.iter().fold(flat.recipe.effective_runtime_class(), |wide, sub| {
            if runs_in(&wide, &sub.runtime_class) {
                sub.runtime_class.clone()
            } else {
                wide
            }
        }),
    };
    if let Some(sub) = mounted.iter().find(|sub| !runs_in(&sub.runtime_class, &class)) {
        return Err(refused(format!(
            "{} is a {} sub-skin, which a {class} skin can't run; inlined, it would lose its runtime. Declare the \
             skin's runtimeClass \"{}\" (or leave it out), or mount a {class} sub-skin.",
            sub.name, sub.runtime_class, sub.runtime_class
        )));
    }
    if flat.recipe.effective_runtime_class() != class {
        flat.recipe.runtime_class = Some(class.clone());
    }
    flat.runtime_class = class;
    Ok(())
}

/// The flattened recipe's `capabilities`: when the skin or a sub-skin declares some, what each
/// declares (the skin's first) and what the flattened passes need, once each. Undeclared
/// everywhere, they stay undeclared ([`Recipe::needed_capabilities`] says them).
fn carry_capabilities(recipe: &mut Recipe, skin: &Recipe, mounted: &[Mounted]) {
    let declared: Vec<&Vec<Capability>> =
        skin.capabilities.iter().chain(mounted.iter().filter_map(|sub| sub.capabilities.as_ref())).collect();
    if declared.is_empty() {
        return;
    }
    let mut carried: Vec<Capability> = Vec::new();
    for capability in declared.into_iter().flatten().cloned().chain(recipe.needed_capabilities()) {
        if !carried.contains(&capability) {
            carried.push(capability);
        }
    }
    recipe.capabilities = Some(carried);
}

/// Where each of a skin's own params lands: on every node it draws, its output's first.
fn own_reach(skin: &Recipe) -> BTreeMap<String, Vec<ParamTarget>> {
    let output = skin.output_port().map(|(pass, _)| pass);
    let mut nodes: Vec<&str> = skin.passes.iter().filter(|pass| draws(pass)).map(|pass| pass.id.as_str()).collect();
    nodes.sort_by_key(|node| Some(*node) != output);
    skin.params
        .iter()
        .map(|param| {
            let targets = nodes.iter().map(|node| ParamTarget::new(*node, param.id.as_str())).collect();
            (param.id.clone(), targets)
        })
        .collect()
}

/// A skin pass's `ref`, when it is a sub-skin this build flattens: a folder inside the skin's own.
fn sub_skin_ref(pass: &Pass) -> Result<&str> {
    let name = format!("Pass \"{}\"", pass.id);
    let reference = pass.reference.as_deref().unwrap_or_default();
    if reference.ends_with(".dotwork") {
        return Err(refused(format!(
            "{name} refs \"{reference}\", a .dotwork; a composed sub-skin is a skin folder, for now."
        )));
    }
    if !is_safe_entry_path(reference) {
        return Err(refused(format!(
            "{name} refs \"{}\", which isn't a folder inside the skin's: a relative path with no . or .. step.",
            reference.escape_debug()
        )));
    }
    Ok(reference)
}

/// A sub-skin's folder: its `skin.json` read through `read`, checked, mounted at `stage` (the skin
/// pass's) and checked again when that moved a pass, and flattened in turn.
fn load(dir: &Path, reference: &str, stage: &Stage, read: ReadFile<'_>, chain: &mut Vec<String>) -> Result<Flat> {
    let text = read_text(read, &dir.join(SKIN_FILE))?;
    let skin = Recipe::from_json(&text)
        .map_err(|error| ExportError::Schema(format!("{reference}/{SKIN_FILE}: {error}")))?;
    let problems = skin.validate().problems;
    if !problems.is_empty() {
        return Err(ExportError::Bundle(problems.into_iter().map(|problem| format!("{reference}: {problem}")).collect()));
    }
    if chain.contains(&skin.id) {
        return Err(refused(format!("Sub-skins come back round: {} → {}.", chain.join(" → "), skin.id)));
    }
    if chain.len() > MAX_DEPTH {
        return Err(refused(format!("Sub-skin \"{reference}\" is nested more than {MAX_DEPTH} deep.")));
    }
    let (skin, moved) = mounted_at(skin, stage);
    if moved {
        let problems = skin.validate().problems;
        if !problems.is_empty() {
            return Err(ExportError::Bundle(
                problems.into_iter().map(|problem| format!("{reference} (mounted at the {stage} stage): {problem}")).collect(),
            ));
        }
    }
    flatten(dir, skin, read, chain)
}

/// A sub-skin as a skin pass at `stage` mounts it: each pass that would run later than the mount runs
/// at the mount's stage (a sub-skin mounted at `bake` bakes whole); earlier ones keep theirs, so the
/// stage order holds. Whether anything moved.
fn mounted_at(mut skin: Recipe, stage: &Stage) -> (Recipe, bool) {
    let Some(mount) = stage.rank() else { return (skin, false) };
    let mut moved = false;
    for pass in &mut skin.passes {
        if pass.effective_stage().rank().is_some_and(|own| own > mount) {
            pass.stage = Some(stage.clone());
            moved = true;
        }
    }
    (skin, moved)
}

/// A recipe's edges, with the one-pass shorthand spelled out: a lone pass that no edge feeds reads
/// every slot, each at the port of the slot's id (as the shader stage and the player read it).
fn spelled_out_edges(recipe: &Recipe) -> Vec<Edge> {
    let mut edges = recipe.edges.clone();
    if let [only] = recipe.passes.as_slice() {
        if !edges.iter().any(|edge| split_port(&edge.to).is_some_and(|(to, _)| to == only.id)) {
            edges.extend(recipe.slots.iter().map(|slot| Edge {
                from: slot.id.clone(),
                to: format!("{}.{}", only.id, slot.id),
                extra: Map::new(),
            }));
        }
    }
    edges
}

/// A node's param as its module declares it.
fn param_spec<'p>(package: &'p Package, target: &ParamTarget) -> Option<&'p ParamSpec> {
    let node = package.document.node(&target.node)?;
    package.modules.get(&node.module)?.param(&target.param)
}

/// Flattens `sub` (the sub-skin from `dir`) into `flat` in the place of the skin pass `pass`.
/// Returns the sub-skin's output as the recipe names it and as the document does, for what read the
/// skin pass's ([`rewire_outputs`]).
fn merge(flat: &mut Flat, skin: &Recipe, pass: &Pass, sub: Flat, dir: &Path, reference: &str) -> Result<(String, PortRef)> {
    let name = format!("Pass \"{}\" ({reference})", pass.id);
    let at = |id: &str| format!("{}{SUB_SKIN_SEPARATOR}{id}", pass.id);
    let target_at = |target: &ParamTarget| ParamTarget::new(at(&target.node), target.param.as_str());
    let port_at = |port: &PortRef| PortRef::new(at(&port.node), port.port.as_str());
    let reached = |param: &str, verb: &str| -> Result<Vec<ParamTarget>> {
        match sub.reach.get(param).filter(|targets| !targets.is_empty()) {
            Some(targets) => Ok(targets.iter().map(target_at).collect()),
            None => Err(refused(format!("{name} {verb} \"{param}\", which the sub-skin has no param of."))),
        }
    };

    // What fills each sub-skin slot: the skin pass's `slots`, or an edge into it.
    let mut fills: BTreeMap<String, String> = pass.slots.clone();
    for edge in &skin.edges {
        if let Some((_, port)) = split_port(&edge.to).filter(|(to, _)| *to == pass.id) {
            fills.insert(port.to_string(), edge.from.clone());
        }
    }
    if let Some(slot) = fills.keys().find(|slot| sub.recipe.slot(slot).is_none()) {
        return Err(refused(format!("{name} fills slot \"{slot}\", which the sub-skin doesn't have.")));
    }
    let edges = spelled_out_edges(&sub.recipe);
    // Every flattened pass and port that reads a sub-skin slot.
    let readers = |slot: &str| -> Vec<PortRef> {
        edges
            .iter()
            .filter(|edge| edge.from == slot)
            .filter_map(|edge| split_port(&edge.to))
            .map(|(to, port)| PortRef::new(at(to), port))
            .collect()
    };
    // The readers the document wires: the ones drawn by a node (an `ml` pass is a stage, not a node).
    let sub_nodes: BTreeSet<String> = sub.package.document.nodes.iter().map(|node| at(&node.id)).collect();
    let node_readers =
        |slot: &str| -> Vec<PortRef> { readers(slot).into_iter().filter(|port| sub_nodes.contains(&port.node)).collect() };
    // A sub-skin slot the skin pass doesn't fill, and that a pass reads, is the skin's now.
    let promoted = |slot: &str| !fills.contains_key(slot) && !readers(slot).is_empty();
    // Where a skin slot read by the skin pass lands: its first reader, else the sub-skin's output node.
    let first_reader = |slot: &str| {
        node_readers(slot).into_iter().next().unwrap_or_else(|| PortRef::new(at(&sub.package.document.output.node), slot))
    };

    // The recipe: the sub-skin's passes where the skin pass was, its edges and slots the skin's.
    let recipe = &mut flat.recipe;
    let Some(index) = recipe.passes.iter().position(|known| known.id == pass.id) else {
        return Err(refused(format!("{name} isn't in the skin.")));
    };
    let passes: Vec<Pass> = sub.recipe.passes.iter().map(|inner| Pass { id: at(&inner.id), ..inner.clone() }).collect();
    recipe.passes.splice(index..=index, passes);
    recipe.edges.retain(|edge| !split_port(&edge.to).is_some_and(|(to, _)| to == pass.id));
    for edge in &edges {
        let Some((to, port)) = split_port(&edge.to) else { continue };
        let from = match split_port(&edge.from) {
            Some((inner, out)) => format!("{}.{out}", at(inner)),
            None => fills.get(&edge.from).cloned().unwrap_or_else(|| at(&edge.from)),
        };
        recipe.edges.push(Edge { from, to: format!("{}.{port}", at(to)), extra: edge.extra.clone() });
    }
    for slot in sub.recipe.slots.iter().filter(|slot| promoted(&slot.id)) {
        recipe.slots.push(Slot { id: at(&slot.id), ..slot.clone() });
    }

    // The package: the skin pass's node becomes the sub-skin's nodes, each with a module of its own.
    let package = &mut flat.package;
    let Some(index) = package.document.nodes.iter().position(|node| node.id == pass.id) else {
        return Err(refused(format!("{name} has no node in the skin's document.")));
    };
    let mut nodes = Vec::new();
    for node in &sub.package.document.nodes {
        let id = at(&node.id);
        let Some(module) = sub.package.modules.get(&node.module) else {
            return Err(refused(format!("{name}: the sub-skin's node \"{}\" has no module.", node.id)));
        };
        let mut module = module.clone();
        module.id = id.clone();
        if package.modules.insert(id.clone(), module).is_some() {
            return Err(refused(format!("{name}: module \"{id}\" is in the skin twice once flattened; rename a pass.")));
        }
        nodes.push(DocumentNode { id: id.clone(), module: id, ..node.clone() });
    }
    package.document.nodes.splice(index..=index, nodes);

    // Edges into the skin pass feed each reader of that slot; the sub-skin's own edges come along.
    let mut document_edges = Vec::new();
    for edge in std::mem::take(&mut package.document.edges) {
        if edge.to.node != pass.id {
            document_edges.push(edge);
            continue;
        }
        for to in node_readers(&edge.to.port) {
            document_edges.push(DocumentEdge { from: edge.from.clone(), to, unknown: edge.unknown.clone() });
        }
    }
    for edge in &sub.package.document.edges {
        document_edges.push(DocumentEdge { from: port_at(&edge.from), to: port_at(&edge.to), unknown: edge.unknown.clone() });
    }
    package.document.edges = document_edges;

    // Slots: the skin's own land where the sub-skin reads them; the sub-skin's unfilled ones join.
    for spec in &mut package.slots {
        if let Some(target) = spec.target.as_mut().filter(|target| target.node == pass.id) {
            *target = first_reader(&target.port);
        }
    }
    for public in &mut package.document.interface.slots {
        if public.target.node == pass.id {
            public.target = first_reader(&public.target.port);
        }
    }
    for spec in sub.package.slots.iter().filter(|spec| promoted(&spec.id)) {
        package.slots.push(SlotSpec { id: at(&spec.id), target: spec.target.as_ref().map(port_at), ..spec.clone() });
    }
    for public in sub.package.document.interface.slots.iter().filter(|public| promoted(&public.id)) {
        package
            .document
            .interface
            .slots
            .push(PublicSlot { id: at(&public.id), target: port_at(&public.target), ..public.clone() });
    }

    // The sub-skin's prepare and bake stages are the skin's, wired to what fills its slots.
    stages::mount_stages(
        package,
        &stages::Mount {
            pass: &pass.id,
            skin,
            sub: &sub.package,
            sub_output: sub.recipe.output_port().map(|(output, _)| output),
            fills: &fills,
            readers: &readers,
        },
    )?;

    // Roles: each `$root` binding adds the sub-skin's role targets to the skin's role, set to the
    // skin's param of that role now and in each of the skin's scenes.
    for (role, binding) in &pass.roles {
        let Some(root) = binding.strip_prefix(ROOT_ROLE_PREFIX) else { continue };
        let targets: Vec<ParamTarget> = sub
            .package
            .document
            .interface
            .roles
            .iter()
            .find(|known| &known.role == role)
            .map(|known| known.targets.iter().map(target_at).collect())
            .unwrap_or_default();
        if targets.is_empty() {
            return Err(refused(format!("{name} binds role \"{role}\", which no param of the sub-skin has.")));
        }
        if let Some(source) = skin.params.iter().find(|param| param.role.as_deref() == Some(root)) {
            for target in &targets {
                let kind = param_spec(package, target).map(|spec| spec.kind.as_str().to_string()).unwrap_or_default();
                if kind != source.kind.as_str() {
                    return Err(refused(format!(
                        "{name} binds role \"{role}\" to \"{binding}\", but the sub-skin's \"{}\" is a {kind} and the \
                         skin's \"{}\" is a {}.",
                        target.param, source.id, source.kind
                    )));
                }
                if let Some(node) = package.document.nodes.iter_mut().find(|node| node.id == target.node) {
                    node.params.insert(target.param.clone(), source.default.clone());
                }
            }
            if skin.scenes.iter().any(|scene| scene.params.contains_key(&source.id)) {
                for scene in &skin.scenes {
                    let value = scene.params.get(&source.id).unwrap_or(&source.default);
                    let Some(lowered) = package.document.scenes.iter_mut().find(|lowered| lowered.id == scene.id) else {
                        continue;
                    };
                    for target in &targets {
                        lowered.body.params.entry(target.node.clone()).or_default().insert(target.param.clone(), value.clone());
                    }
                }
            }
        }
        match package.document.interface.roles.iter_mut().find(|known| known.role == root) {
            Some(known) => known.targets.extend(targets),
            None => package.document.interface.roles.push(PublicRole { role: root.to_string(), targets, unknown: Map::new() }),
        }
    }

    // Pins hold on every sub-skin node with the param, over a role's value.
    for (param, value) in &pass.pin {
        for target in reached(param, "pins")? {
            if let Some(node) = package.document.nodes.iter_mut().find(|node| node.id == target.node) {
                node.params.insert(target.param, value.clone());
            }
        }
    }

    // Exposed params: public on the node they reach first, by the id the skin gives them.
    for (param, exposed) in &pass.expose {
        let targets = reached(param, "exposes")?;
        let label = param_spec(package, &targets[0]).and_then(|spec| spec.label.clone());
        if let Some(public) = package.document.interface.params.iter_mut().find(|public| public.id == exposed.id()) {
            public.target = targets[0].clone();
            public.label = public.label.take().or(label);
        }
        flat.reach.insert(exposed.id().to_string(), targets);
    }

    for inner in &sub.recipe.passes {
        let folder = sub.folders.get(&inner.id).cloned().unwrap_or_else(|| dir.to_path_buf());
        flat.folders.insert(at(&inner.id), folder);
    }
    let Some((out_pass, out_port)) = sub.recipe.output_port() else {
        return Err(refused(format!("{name}: the sub-skin has no output.")));
    };
    Ok((format!("{}.{out_port}", at(out_pass)), port_at(&sub.package.document.output)))
}

/// Points what read a skin pass's output (an edge, the skin's output) at its sub-skin's output.
fn rewire_outputs(flat: &mut Flat, outputs: &BTreeMap<String, (String, PortRef)>) {
    let source = |text: &str| split_port(text).and_then(|(pass, _)| outputs.get(pass)).map(|(to, _)| to.clone());
    for edge in &mut flat.recipe.edges {
        if let Some(to) = source(&edge.from) {
            edge.from = to;
        }
    }
    if let Some(to) = flat.recipe.output.as_deref().and_then(source) {
        flat.recipe.output = Some(to);
    }
    let port = |port: &PortRef| outputs.get(&port.node).map(|(_, to)| to.clone());
    for edge in &mut flat.package.document.edges {
        if let Some(to) = port(&edge.from) {
            edge.from = to;
        }
    }
    if let Some(to) = port(&flat.package.document.output) {
        flat.package.document.output = to;
    }
}

/// A pass, node or slot id that two things have once flattened (a pass named like a sub-skin's
/// flattened one) is refused, never merged.
fn check_unique(flat: &Flat) -> Result<()> {
    let lists: [(&str, Vec<&str>); 3] = [
        ("Pass", flat.recipe.passes.iter().map(|pass| pass.id.as_str()).collect()),
        ("Node", flat.package.document.nodes.iter().map(|node| node.id.as_str()).collect()),
        ("Slot", flat.recipe.slots.iter().map(|slot| slot.id.as_str()).collect()),
    ];
    for (what, ids) in lists {
        let mut seen = BTreeSet::new();
        if let Some(id) = ids.into_iter().find(|id| !seen.insert(*id)) {
            return Err(refused(format!(
                "{what} \"{id}\" is in the skin twice once its sub-skins are flattened; rename one."
            )));
        }
    }
    Ok(())
}
