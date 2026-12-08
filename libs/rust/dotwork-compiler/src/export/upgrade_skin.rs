//! `dotwork compile base.dotwork --upgrade-skin ./skins/v2` (docs/export-and-player-api.md, stress
//! test 10): the saved `config` of a bundle re-applied onto a newer skin, with a warning for
//! everything that didn't carry over as it was.
//!
//! The newer skin comes in as a freshly built bundle ([`crate::export::bundle_from_module_dir`]). Tuned
//! values, roles, the scene, layer states, locks, the seed, the transition override and slot inputs
//! carry over when the newer skin still has what they name. Each one that doesn't is dropped with a
//! warning; a number outside its param's new range is clamped with a warning; a sweet range that moved
//! and a public param that went away are warned about. The result is then compiled, so every stage
//! whose inputs changed runs again.

use dotwork_runtime::schema::{DotworkBundle, ParamSpec, ParamType, PressKind, SlotInputValue};
use serde_json::Value;

use crate::export::compile::{compile, CompileReport, Remix, Runners};
use crate::export::container::PackedBundle;
use crate::export::error::Result;

/// The upgraded bundle, what its compile ran, and every warning, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinUpgrade {
    pub bundle: PackedBundle,
    pub report: CompileReport,
    pub warnings: Vec<String>,
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn spec<'b>(bundle: &'b DotworkBundle, node: &str, param: &str) -> Option<&'b ParamSpec> {
    let node = bundle.skin.document.node(node)?;
    bundle.skin.modules.get(&node.module)?.param(param)
}

fn sweet(spec: &ParamSpec) -> Option<(f64, f64)> {
    let press = spec.press.as_ref()?;
    match (&press.policy, press.min, press.max) {
        (PressKind::SweetRange, Some(min), Some(max)) => Some((min, max)),
        _ => None,
    }
}

/// A tuned value as the newer param takes it: unchanged, clamped (with a warning), or dropped (with a
/// warning).
fn carry_value(spec: &ParamSpec, node: &str, param: &str, value: &Value, warnings: &mut Vec<String>) -> Option<Value> {
    let name = format!("\"{param}\" on node \"{node}\"");
    match &spec.kind {
        ParamType::Number => {
            let Some(n) = value.as_f64() else {
                warnings.push(format!("{name} is a number now; its tuned value {value} was dropped."));
                return None;
            };
            let low = spec.min.unwrap_or(f64::NEG_INFINITY);
            let high = spec.max.unwrap_or(f64::INFINITY);
            if n < low || n > high {
                let clamped = n.clamp(low, high);
                warnings.push(format!(
                    "{name} was tuned to {}, outside its new range [{}, {}]; it is now {}.",
                    number(n),
                    number(low),
                    number(high),
                    number(clamped)
                ));
                return serde_json::Number::from_f64(clamped).map(Value::Number);
            }
            Some(value.clone())
        }
        ParamType::Choice => {
            let options = spec.options.as_deref().unwrap_or(&[]);
            if value.as_str().is_some_and(|word| options.iter().any(|option| option == word)) {
                Some(value.clone())
            } else {
                warnings.push(format!("{name} has no choice {value} any more; the tuned value was dropped."));
                None
            }
        }
        ParamType::Bool if !value.is_boolean() => {
            warnings.push(format!("{name} is true or false now; its tuned value {value} was dropped."));
            None
        }
        ParamType::Color | ParamType::Seed if !value.is_string() => {
            warnings.push(format!("{name} takes text now; its tuned value {value} was dropped."));
            None
        }
        _ => Some(value.clone()),
    }
}

/// Re-applies `base`'s config onto `fresh` (the newer skin, built) and compiles the result.
pub fn upgrade_skin(base: &PackedBundle, fresh: &PackedBundle, runners: &Runners<'_>) -> Result<SkinUpgrade> {
    let old = &base.bundle;
    let mut packed = fresh.clone();
    let mut warnings = Vec::new();

    for public in &old.skin.document.interface.params {
        if !packed.bundle.skin.document.interface.params.iter().any(|param| param.id == public.id) {
            warnings.push(format!("Public param \"{}\" is gone from the skin.", public.id));
        }
    }
    for node in &old.skin.document.nodes {
        let Some(old_module) = old.skin.modules.get(&node.module) else { continue };
        for old_spec in &old_module.params {
            let Some(new_spec) = spec(&packed.bundle, &node.id, &old_spec.id) else { continue };
            if let (Some(before), after) = (sweet(old_spec), sweet(new_spec)) {
                if Some(before) != after {
                    let after = after.map_or("none".to_string(), |(min, max)| format!("[{}, {}]", number(min), number(max)));
                    warnings.push(format!(
                        "The sweet range of \"{}\" on node \"{}\" moved from [{}, {}] to {after}.",
                        old_spec.id,
                        node.id,
                        number(before.0),
                        number(before.1)
                    ));
                }
            }
        }
    }

    let config = &old.config;
    for (node, values) in &config.params {
        if packed.bundle.skin.document.node(node).is_none() {
            warnings.push(format!("Node \"{node}\" is gone from the skin; its tuned values were dropped."));
            continue;
        }
        for (param, value) in values {
            let Some(new_spec) = spec(&packed.bundle, node, param).cloned() else {
                warnings.push(format!("\"{param}\" on node \"{node}\" is gone; its tuned value {value} was dropped."));
                continue;
            };
            if let Some(value) = carry_value(&new_spec, node, param, value, &mut warnings) {
                packed.bundle.config.params.entry(node.clone()).or_default().insert(param.clone(), value);
            }
        }
    }
    let roles: Vec<String> = packed.bundle.skin.document.interface.roles.iter().map(|role| role.role.clone()).collect();
    for (role, colour) in &config.roles {
        if roles.contains(role) {
            packed.bundle.config.roles.insert(role.clone(), colour.clone());
        } else {
            warnings.push(format!("Colour role \"{role}\" is gone; {colour} was dropped."));
        }
    }
    if let Some(scene) = &config.scene {
        if packed.bundle.skin.document.scenes.iter().any(|known| &known.id == scene) {
            packed.bundle.config.scene = Some(scene.clone());
        } else {
            warnings.push(format!("Scene \"{scene}\" is gone; the skin starts in its first scene."));
        }
    }
    for (node, layers) in &config.states {
        for (layer, state) in layers {
            let module = packed.bundle.skin.document.node(node).and_then(|found| packed.bundle.skin.modules.get(&found.module));
            let known = module.is_some_and(|module| {
                module.layers.iter().flatten().any(|known| &known.id == layer)
                    && module.states.iter().flatten().any(|spec| {
                        &spec.id == state && spec.layer.as_deref().map_or(true, |owner| owner == layer)
                    })
            });
            if known {
                packed.bundle.config.states.entry(node.clone()).or_default().insert(layer.clone(), state.clone());
            } else {
                warnings.push(format!("State \"{state}\" of layer \"{layer}\" on node \"{node}\" is gone; it was dropped."));
            }
        }
    }
    for lock in &config.locks {
        if spec(&packed.bundle, &lock.node, &lock.param).is_some() {
            packed.bundle.config.locks.push(lock.clone());
        } else {
            warnings.push(format!("The lock on \"{}\" of node \"{}\" was dropped: the param is gone.", lock.param, lock.node));
        }
    }
    packed.bundle.config.seed = config.seed.clone();
    packed.bundle.config.transition = config.transition.clone();
    packed.bundle.config.unknown = config.unknown.clone();
    for (slot, input) in &config.slots {
        if !packed.bundle.skin.slots.iter().any(|spec| &spec.id == slot) {
            warnings.push(format!("Slot \"{slot}\" is gone; what filled it was dropped."));
            continue;
        }
        if let SlotInputValue::Asset { hash } = input {
            let (Some(asset), Some(bytes)) = (old.baked.assets.get(hash), base.assets.get(hash)) else {
                warnings.push(format!("Slot \"{slot}\"'s asset \"{hash}\" isn't in the bundle; it was dropped."));
                continue;
            };
            let key = packed.add_asset(&asset.mime_type, bytes.clone(), asset.preload.clone(), asset.scene.clone());
            packed.bundle.config.slots.insert(slot.clone(), SlotInputValue::Asset { hash: key });
        } else {
            packed.bundle.config.slots.insert(slot.clone(), input.clone());
        }
    }
    let (bundle, report) = compile(&packed, &Remix::default(), runners)?;
    Ok(SkinUpgrade { bundle, report, warnings })
}
