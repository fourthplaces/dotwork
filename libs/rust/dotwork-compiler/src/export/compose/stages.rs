//! A mounted sub-skin's pipeline stages (docs/skin-dsl-and-springs.md, sections 4.1 to 4.3).
//! [`mount_stages`] projects the `prepare` and `bake` stages of a sub-skin's lowering (its own
//! sub-skins already projected into it) into the skin that mounts it, beside the passes, nodes,
//! slots and params the rest of `compose` flattens. It reads only lowered stages and the mount's
//! wiring; it lowers nothing itself.
//!
//! - Each stage of the sub-skin becomes `<skin pass>__<stage>` ([`SUB_SKIN_SEPARATOR`]), with the
//!   tier it had, baking for its node flattened the same way. It keeps the runner it had: a stage
//!   that was run by its id (no `run`) is now run by that id by name.
//! - A stage a built-in runner runs once over the whole bundle (`dotwork/shaders`, `dotwork/poster`)
//!   stays one stage: the sub-skin's folds into the skin's, or is the skin's when it has none, and
//!   what ran after it runs after that one.
//! - What a sub-skin stage reads: a sub-skin slot the skin pass fills from a slot of the skin is read
//!   as that slot (whose cost estimate rises to the stage's tier when that is earlier); filled from
//!   another pass's output, the stage runs after that pass's stage, when it has one; not filled, it
//!   is the slot the sub-skin promotes, `<skin pass>__<slot>`. A param target names the flattened
//!   node.
//! - What depends on the skin pass: a stage of the skin that reads its output runs after the stage of
//!   the sub-skin's output pass, when it has one; a stage of the skin that bakes for the skin pass's
//!   node (an `ml` pass feeding it) bakes for the sub-skin node that reads what it makes, else the
//!   sub-skin's output node.
//! - Once every sub-skin is mounted and the outputs are rewired, [`connect_flattened`] follows the
//!   flattened recipe's edges: a stage runs after the stage of every pass whose output it reads
//!   directly, across mounts (one sub-skin's bake feeding another's stage) and whatever order the
//!   skin passes were written in. It only adds; it never adds a stage after itself or one that would
//!   close a loop.
//!
//! A projected stage id that is already the skin's is refused, never merged.

use std::collections::{BTreeMap, BTreeSet};

use dotwork_runtime::schema::skin::{split_port, Skin as Recipe};
use dotwork_runtime::schema::{
    CostEstimate, CostTier, ParamTarget, PortRef, Skin as Package, StageSpec, POSTER_RUNNER, SHADERS_RUNNER,
};
use serde_json::Map;

use super::SUB_SKIN_SEPARATOR;
use crate::export::compile::runner_name;
use crate::export::error::{ExportError, Result};

/// Built-in runners that run once over the whole bundle: one stage each, however many skins mount.
const SHARED_RUNNERS: [&str; 2] = [SHADERS_RUNNER, POSTER_RUNNER];

/// One sub-skin mounted in a skin, as `merge` knows it.
pub(crate) struct Mount<'a> {
    /// The skin pass's id: what the sub-skin's stage, node and promoted slot ids are prefixed with.
    pub(crate) pass: &'a str,
    /// The skin as authored, for the passes that read the skin pass's output.
    pub(crate) skin: &'a Recipe,
    /// The sub-skin's lowering, its own sub-skins already flattened in (its stages, its nodes, its
    /// output).
    pub(crate) sub: &'a Package,
    /// The sub-skin's output pass, as its recipe names it.
    pub(crate) sub_output: Option<&'a str>,
    /// What fills each sub-skin slot the skin pass fills, by sub-skin slot id: a slot of the skin, or
    /// a `"pass.port"` of the skin.
    pub(crate) fills: &'a BTreeMap<String, String>,
    /// The flattened passes and ports that read a sub-skin slot.
    pub(crate) readers: &'a dyn Fn(&str) -> Vec<PortRef>,
}

/// Projects `mount.sub`'s stages into `package` (the skin's package as merged so far): its stages,
/// and the cost estimates of the skin's slots they now read.
pub(crate) fn mount_stages(package: &mut Package, mount: &Mount<'_>) -> Result<()> {
    let at = |id: &str| format!("{}{SUB_SKIN_SEPARATOR}{id}", mount.pass);
    let sub = &mount.sub.stages;
    let stages = &mut package.stages;

    // Each sub-skin stage's id in the skin. A shared stage is the skin's of that runner, adopted
    // (under its own id while that is free) when the skin has none.
    let mut renamed: BTreeMap<&str, String> = BTreeMap::new();
    for stage in sub {
        let id = if shared(stage) {
            let known = stages
                .iter()
                .find(|known| shared(known) && runner_name(known) == runner_name(stage))
                .map(|known| known.id.clone());
            match known {
                Some(known) => known,
                None => {
                    let id = if stages.iter().any(|known| known.id == stage.id) { at(&stage.id) } else { stage.id.clone() };
                    let adopted = StageSpec {
                        id: id.clone(),
                        after: Vec::new(),
                        slots: Vec::new(),
                        params: Vec::new(),
                        run: Some(runner_name(stage).to_string()),
                        ..stage.clone()
                    };
                    let index = stages.iter().take_while(|known| shared(known)).count();
                    stages.insert(index, adopted);
                    id
                }
            }
        } else {
            at(&stage.id)
        };
        renamed.insert(stage.id.as_str(), id);
    }

    let mut tiers: BTreeMap<String, CostTier> = BTreeMap::new();
    for stage in sub {
        let id = &renamed[stage.id.as_str()];
        let mut after: Vec<String> = Vec::new();
        for upstream in &stage.after {
            add(&mut after, renamed.get(upstream.as_str()).cloned().unwrap_or_else(|| at(upstream)));
        }
        let mut slots: Vec<String> = Vec::new();
        for slot in &stage.slots {
            match mount.fills.get(slot).map(|source| (source, split_port(source))) {
                None => add(&mut slots, at(slot)),
                Some((_, Some((from, _)))) => {
                    if stages.iter().any(|known| known.id == from) {
                        add(&mut after, from.to_string());
                    }
                }
                Some((source, None)) => {
                    add(&mut slots, source.clone());
                    raise(&mut tiers, source, &stage.tier);
                }
            }
        }
        let params: Vec<ParamTarget> =
            stage.params.iter().map(|target| ParamTarget { node: at(&target.node), ..target.clone() }).collect();

        if shared(stage) {
            if let Some(known) = stages.iter_mut().find(|known| known.id == *id) {
                for upstream in after.into_iter().filter(|upstream| upstream != id) {
                    add(&mut known.after, upstream);
                }
                for slot in slots {
                    add(&mut known.slots, slot);
                }
                for target in params {
                    if !known.params.contains(&target) {
                        known.params.push(target);
                    }
                }
            }
            continue;
        }
        if stages.iter().any(|known| known.id == *id) {
            return Err(ExportError::Refused(format!(
                "Stage \"{id}\" is in the skin twice once its sub-skins are flattened; rename a pass."
            )));
        }
        stages.push(StageSpec {
            id: id.clone(),
            tier: stage.tier.clone(),
            node: stage.node.as_deref().map(at),
            after,
            slots,
            params,
            run: Some(runner_name(stage).to_string()),
            unknown: stage.unknown.clone(),
        });
    }

    // The skin's stages that read the skin pass's output run after the sub-skin's output stage.
    let output_stage = mount
        .sub_output
        .filter(|output| sub.iter().any(|stage| stage.id == *output && !shared(stage)))
        .map(|output| renamed[output].clone());
    if let Some(output_stage) = output_stage {
        for reader in readers_of_output(mount.skin, mount.pass) {
            if let Some(known) = stages.iter_mut().find(|known| known.id == reader) {
                add(&mut known.after, output_stage.clone());
            }
        }
    }

    // The skin's stages that baked for the skin pass's node bake for the sub-skin node reading them.
    let nodes: Vec<String> = mount.sub.document.nodes.iter().map(|node| at(&node.id)).collect();
    let stage_nodes: BTreeMap<String, String> = sub
        .iter()
        .filter_map(|stage| Some((renamed[stage.id.as_str()].clone(), at(stage.node.as_deref()?))))
        .collect();
    let node_at = |port: PortRef| {
        if nodes.contains(&port.node) {
            Some(port.node)
        } else {
            stage_nodes.get(&port.node).cloned()
        }
    };
    let fallback = at(&mount.sub.document.output.node);
    for known in stages.iter_mut().filter(|known| known.node.as_deref() == Some(mount.pass)) {
        let node = mount
            .fills
            .iter()
            .filter(|(_, source)| split_port(source.as_str()).is_some_and(|(from, _)| from == known.id))
            .flat_map(|(slot, _)| (mount.readers)(slot.as_str()))
            .find_map(&node_at)
            .unwrap_or_else(|| fallback.clone());
        known.node = Some(node);
    }

    // The skin's slots a sub-skin stage reads now cost at least that stage's tier.
    for (slot, tier) in tiers {
        let Some(spec) = package.slots.iter_mut().find(|spec| spec.id == slot) else { continue };
        if spec.cost_estimate.as_ref().map_or(true, |estimate| rank(&tier) < rank(&estimate.tier)) {
            spec.cost_estimate = Some(CostEstimate { tier, ms: None, unknown: Map::new() });
        }
    }
    Ok(())
}

/// The last step of flattening, after every mount and the outputs rewired: each stage of `package`
/// runs after the stage of each pass whose output it reads directly in `recipe` (the flattened skin:
/// its edges, and any binding left on a pass), as a skin's own lowering orders its passes. That
/// reaches across mounts in any authored order: a sub-skin stage filled from another skin pass's
/// output follows the stage that output now comes from. Only stages of passes are joined (never a
/// shared runner's), in the recipe's order, so the result is the same every time; what a stage
/// already runs after stays. A stage never runs after itself (a feedback pass reads its own last
/// frame, not a stage), and a link that would close a loop is left out.
pub(super) fn connect_flattened(package: &mut Package, recipe: &Recipe) {
    let mut reads: Vec<(&str, &str)> = Vec::new();
    for edge in &recipe.edges {
        if let (Some((from, _)), Some((to, _))) = (split_port(&edge.from), split_port(&edge.to)) {
            reads.push((from, to));
        }
    }
    for pass in &recipe.passes {
        for source in pass.slots.values() {
            if let Some((from, _)) = split_port(source) {
                reads.push((from, pass.id.as_str()));
            }
        }
    }
    let stages = &mut package.stages;
    let staged = |stages: &[StageSpec], id: &str| stages.iter().any(|stage| stage.id == id && !shared(stage));
    for (from, to) in reads {
        if from == to || !staged(stages.as_slice(), from) || !staged(stages.as_slice(), to) {
            continue;
        }
        if runs_after(stages.as_slice(), from, to) {
            continue;
        }
        if let Some(stage) = stages.iter_mut().find(|stage| stage.id == to) {
            add(&mut stage.after, from.to_string());
        }
    }
}

/// Whether the stage `id` runs after `upstream`, directly or through the stages it runs after.
fn runs_after(stages: &[StageSpec], id: &str, upstream: &str) -> bool {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut todo: Vec<&str> = vec![id];
    while let Some(next) = todo.pop() {
        if !seen.insert(next) {
            continue;
        }
        let Some(stage) = stages.iter().find(|stage| stage.id == next) else { continue };
        for after in &stage.after {
            if after == upstream {
                return true;
            }
            todo.push(after.as_str());
        }
    }
    false
}

/// Whether a built-in runner runs the stage once over the whole bundle.
fn shared(stage: &StageSpec) -> bool {
    stage.node.is_none() && SHARED_RUNNERS.contains(&runner_name(stage))
}

/// The passes of `skin` that read an output of `pass`: by an edge, or a skin pass's slot binding.
fn readers_of_output<'s>(skin: &'s Recipe, pass: &str) -> Vec<&'s str> {
    let from_pass = |source: &str| split_port(source).is_some_and(|(from, _)| from == pass);
    let mut out: Vec<&str> = Vec::new();
    for edge in skin.edges.iter().filter(|edge| from_pass(&edge.from)) {
        if let Some((to, _)) = split_port(&edge.to) {
            out.push(to);
        }
    }
    for reader in skin.passes.iter().filter(|reader| reader.slots.values().any(|source| from_pass(source))) {
        out.push(reader.id.as_str());
    }
    out
}

/// Pipeline order: the earlier the tier, the more a change to what it reads costs.
fn rank(tier: &CostTier) -> u8 {
    match tier {
        CostTier::Prepare => 0,
        CostTier::Rebake => 1,
        CostTier::Live => 2,
        _ => 3,
    }
}

/// Keeps the earliest tier that reads each slot.
fn raise(tiers: &mut BTreeMap<String, CostTier>, slot: &str, tier: &CostTier) {
    if tiers.get(slot).map_or(true, |known| rank(tier) < rank(known)) {
        tiers.insert(slot.to_string(), tier.clone());
    }
}

fn add(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}
