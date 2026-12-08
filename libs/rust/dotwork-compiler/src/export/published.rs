//! `render-bundle/v2` from a `.dotwork` (docs/export-and-player-api.md, section 8.6): the form the
//! render host's `<render-canvas>`, `WasmRenderPlayer` and the native player's `from_published` read.
//!
//! A `render-bundle/v2` has no config: its document plays as written. So the bundle's saved taste is
//! written into the document: each tuned param into its node's `params`, each colour role into every
//! param the role targets. An image or mask slot's medium (its config fill, else its fallback) goes
//! into `slot_assets`, by slot id. Every compiled shader and every asset comes along (assets inline
//! as base64, under the same keys, so a SPIR-V asset reference still resolves), and the poster stays
//! the poster. What the format can't hold (a current scene, pinned layer states, the transition, locks,
//! the seed, text and JSON slot fills) is left out and named in [`Published::warnings`], never
//! silently dropped.
//!
//! Only a checked `sandboxed-gpu` bundle is exported: a `render-bundle/v2` runs no code.

use std::collections::BTreeMap;

use dotwork_runtime::schema::{
    BundledAsset, PublishedBundle, RuntimeClass, SlotInputValue, SlotKind, PUBLISHED_BUNDLE_SCHEMA,
};
use serde_json::{Map, Value};

use crate::export::assets::encode_base64;
use crate::export::container::PackedBundle;
use crate::export::error::{ExportError, Result};

/// A `render-bundle/v2` and what of the `.dotwork` it couldn't carry.
#[derive(Debug, Clone, PartialEq)]
pub struct Published {
    pub bundle: PublishedBundle,
    pub warnings: Vec<String>,
}

/// The `render-bundle/v2` for a packed `.dotwork`. See the module docs.
pub fn published_bundle(packed: &PackedBundle) -> Result<Published> {
    packed.check()?;
    let bundle = &packed.bundle;
    if bundle.runtime_class != RuntimeClass::SandboxedGpu {
        return Err(ExportError::Refused(format!(
            "A render-bundle/v2 plays sandboxed-gpu skins; this bundle is {}.",
            bundle.runtime_class
        )));
    }
    let config = &bundle.config;
    let mut warnings = Vec::new();
    let mut document = bundle.skin.document.clone();

    let mut set = |node_id: &str, param: &str, value: Value, warnings: &mut Vec<String>| {
        match document.nodes.iter_mut().find(|node| node.id == node_id) {
            Some(node) => {
                node.params.insert(param.to_string(), value);
            }
            None => warnings.push(format!("{node_id}.{param} is tuned, and the document has no node \"{node_id}\".")),
        }
    };
    for (node_id, values) in &config.params {
        for (param, value) in values {
            set(node_id, param, value.clone(), &mut warnings);
        }
    }
    for (role, colour) in &config.roles {
        let targets = bundle.skin.document.interface.roles.iter().find(|public| public.role == *role);
        match targets {
            Some(public) => {
                for target in &public.targets {
                    set(&target.node, &target.param, Value::from(colour.as_str()), &mut warnings);
                }
            }
            None => warnings.push(format!("Colour role \"{role}\" isn't in the public interface; {colour} was left out.")),
        }
    }

    if let Some(scene) = &config.scene {
        warnings.push(format!("The current scene \"{scene}\" was left out: a render-bundle/v2 starts at its document."));
    }
    for (node, layers) in &config.states {
        for (layer, state) in layers {
            warnings.push(format!("{node}'s layer \"{layer}\" pinned to \"{state}\" was left out."));
        }
    }
    if config.transition.is_some() {
        warnings.push("The transition override was left out.".to_string());
    }
    if !config.locks.is_empty() {
        warnings.push(format!("{} locked param(s) were left out: a render-bundle/v2 has no locks.", config.locks.len()));
    }
    if let Some(seed) = &config.seed {
        warnings.push(format!("The seed \"{seed}\" was left out: a render-bundle/v2 has no bundle seed."));
    }

    let asset_key = |hash: &str| -> Option<String> {
        if bundle.baked.assets.contains_key(hash) {
            return Some(hash.to_string());
        }
        bundle.baked.assets.iter().find(|(_, asset)| asset.hash == hash).map(|(key, _)| key.clone())
    };
    let mut slot_assets = BTreeMap::new();
    for slot in &bundle.skin.slots {
        let media = matches!(slot.kind, SlotKind::Image | SlotKind::Mask);
        let filled = match config.slots.get(&slot.id) {
            Some(SlotInputValue::Asset { hash }) => Some(asset_key(hash).ok_or_else(|| {
                ExportError::Container(format!("Slot \"{}\" holds asset {hash}, which isn't in baked.assets.", slot.id))
            })?),
            Some(SlotInputValue::Text { .. }) => {
                warnings.push(format!("Slot \"{}\"'s text was left out: a render-bundle/v2 carries media slots only.", slot.id));
                None
            }
            Some(SlotInputValue::Json { .. }) => {
                warnings.push(format!("Slot \"{}\"'s JSON was left out: a render-bundle/v2 carries media slots only.", slot.id));
                None
            }
            Some(SlotInputValue::Clear) | None => None,
        };
        let fallback = || slot.fallback.as_deref().filter(|_| media).and_then(asset_key);
        if let Some(key) = filled.or_else(fallback) {
            if media {
                slot_assets.insert(slot.id.clone(), key);
            } else {
                warnings.push(format!("Slot \"{}\" is {}, so its asset was left out of slot_assets.", slot.id, slot.kind));
            }
        }
    }

    let mut assets = BTreeMap::new();
    for (key, asset) in &bundle.baked.assets {
        assets.insert(
            key.clone(),
            BundledAsset {
                mime_type: asset.mime_type.clone(),
                data_base64: encode_base64(&packed.assets[key]),
                unknown: Map::new(),
            },
        );
    }
    Ok(Published {
        bundle: PublishedBundle {
            schema: PUBLISHED_BUNDLE_SCHEMA.to_string(),
            document,
            modules: bundle.skin.modules.clone(),
            shaders: bundle.baked.shaders.clone(),
            assets,
            slot_assets: if slot_assets.is_empty() { None } else { Some(slot_assets) },
            poster: bundle.baked.poster.clone(),
            unknown: Map::new(),
        },
        warnings,
    })
}
