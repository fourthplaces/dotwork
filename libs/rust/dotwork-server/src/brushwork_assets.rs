//! Canonical fill-missing hydration of a freshly lowered Brushwork Book from the session workspace.
//!
//! A `.pc` lowering is the sole authority for structure, hold placement, hold membership, nested
//! hierarchy (`Backplate` children and nested scene holds), `changes`, `look` presence, and the set
//! of multiplane `backplates`: deleting `Backplate`, `look`, or `changes` from `.pc` deletes them
//! cleanly and never resurrects stale values from derived `assets/book.json`.
//!
//! Only binary/sampled workspace assets (`assets/paintings/*.json` and legacy `paintings` map),
//! matching preset calibration for an **explicitly authored** `.pc` `look: "<preset>"`, and
//! `layeredManifest` metadata (filtered strictly to surviving ids) are filled in.
//!
//! A legacy Book read raw from `assets/book.json` (no `.pc`) is its own structure; hydrating it
//! from the same file changes nothing structural.
//!
//! Workspace `assets/...` URLs are left as-is (canonical, portable); live views rewrite them to
//! blob routes on their own.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::workspace_store::WorkspaceReader;

const BOOK_ASSET: &str = "assets/book.json";
const PAINTINGS_DIR: &str = "assets/paintings/";

/// Hydrate a freshly lowered Book (`serde_json::Value`) from `workspace` (fill-missing only).
pub fn hydrate<W: WorkspaceReader + ?Sized>(book: &mut Value, workspace: &W) {
    Hydration::load(workspace).apply(book);
}

/// Workspace Brushwork assets decoded once, applicable to any number of lowered payloads.
#[derive(Debug, Default)]
pub(crate) struct Hydration {
    paintings: Map<String, Value>,
    look: Option<Value>,
    layered_manifest: Option<Value>,
}

impl Hydration {
    pub(crate) fn load<W: WorkspaceReader + ?Sized>(workspace: &W) -> Self {
        let mut out = Self::default();
        let previous = workspace
            .read_bytes(BOOK_ASSET)
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        if let Some(Value::Object(mut prev)) = previous {
            if let Some(Value::Object(map)) = prev.remove("paintings") {
                out.paintings = map;
            }
            // Calibrated look object is only used to expand a matching authored `.pc` `look: "<preset>"`.
            out.look = prev.remove("look").filter(Value::is_object);
            // `backplates` and `changes` are authored `.pc` structure: never resurrected from `assets/book.json`.
            out.layered_manifest = prev.remove("layeredManifest").filter(Value::is_object);
        }
        // Standalone painting files win over the copy embedded in `book.json`.
        for (rel, bytes) in workspace.bytes_map_under(PAINTINGS_DIR) {
            let key = rel
                .trim_start_matches('/')
                .strip_suffix(".json")
                .unwrap_or(&rel)
                .to_string();
            if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                out.paintings.insert(key, val);
            }
        }
        out
    }

    /// Fill what `book` is missing. Never overwrites authored values, never adds structure, and
    /// never carries shadow `editGroup` metadata.
    pub(crate) fn apply(&self, book: &mut Value) {
        let Some(obj) = book.as_object_mut() else {
            return;
        };
        if !self.paintings.is_empty() {
            let entry = obj
                .entry("paintings")
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(target) = entry.as_object_mut() {
                for (k, v) in &self.paintings {
                    target.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
        }
        if let Some(Value::Object(cal_look)) = &self.look {
            // Expand an explicitly authored `.pc` preset name (or fill missing calibrated keys
            // under an authored `.pc` look object with matching `preset`); never resurrect a
            // deleted `look` and never overwrite `.pc`-authored `style { ... }` overrides.
            let cal_preset = cal_look.get("preset").and_then(Value::as_str);
            match obj.get_mut("look") {
                Some(Value::String(preset)) if cal_preset == Some(preset.as_str()) => {
                    obj.insert("look".to_string(), Value::Object(cal_look.clone()));
                }
                Some(Value::Object(authored))
                    if cal_preset.is_some()
                        && authored.get("preset").and_then(Value::as_str) == cal_preset =>
                {
                    for (k, v) in cal_look {
                        authored.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
                _ => {}
            }
        }
        if let Some(manifest) = &self.layered_manifest {
            if !obj.contains_key("layeredManifest") {
                if let Some(filtered) = surviving_manifest(manifest, obj) {
                    obj.insert("layeredManifest".to_string(), filtered);
                }
            }
        }
    }
}

/// `manifest` with only the `layers` whose `id` names a backplate, entity or hold of `book`
/// (other manifest keys kept as written). A surviving plane's `parent` follows `book.backplates`.
/// `None` when the manifest listed layers and none survive.
fn surviving_manifest(manifest: &Value, book: &Map<String, Value>) -> Option<Value> {
    let mut out = manifest.as_object()?.clone();
    let Some(layers) = out.get("layers").and_then(Value::as_array) else {
        return Some(Value::Object(out));
    };
    if layers.is_empty() {
        return Some(Value::Object(out));
    }
    // Plane id -> its parent in the fresh Book.
    let plates: BTreeMap<&str, Option<&str>> = book
        .get("backplates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let id = p.get("id").and_then(Value::as_str)?;
            Some((id, p.get("parent").and_then(Value::as_str)))
        })
        .collect();
    let mut ids: BTreeSet<&str> = plates.keys().copied().collect();
    if let Some(entities) = book.get("entities").and_then(Value::as_object) {
        ids.extend(entities.keys().map(String::as_str));
    }
    fn held<'a>(holds: &'a Map<String, Value>, out: &mut BTreeSet<&'a str>) {
        for (id, hold) in holds {
            out.insert(id.as_str());
            if let Some(children) = hold.get("children").and_then(Value::as_object) {
                held(children, out);
            }
        }
    }
    for scene in book.get("scenes").and_then(Value::as_array).into_iter().flatten() {
        if let Some(holds) = scene.get("holds").and_then(Value::as_object) {
            held(holds, &mut ids);
        }
    }

    let kept: Vec<Value> = layers
        .iter()
        .filter_map(|layer| {
            let id = layer.get("id").and_then(Value::as_str)?;
            if !ids.contains(id) {
                return None;
            }
            let mut layer = layer.clone();
            if let (Some(parent), Some(obj)) = (plates.get(id), layer.as_object_mut()) {
                match parent {
                    Some(pid) => {
                        obj.insert("parent".to_string(), Value::String((*pid).to_string()));
                    }
                    None => {
                        obj.remove("parent");
                    }
                }
            }
            Some(layer)
        })
        .collect();
    if kept.is_empty() {
        return None;
    }
    out.insert("layers".to_string(), Value::Array(kept));
    Some(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hydration(prev: Value) -> Hydration {
        let mut h = Hydration::default();
        if let Value::Object(mut prev) = prev {
            if let Some(Value::Object(p)) = prev.remove("paintings") {
                h.paintings = p;
            }
            h.look = prev.remove("look").filter(Value::is_object);
            h.layered_manifest = prev.remove("layeredManifest").filter(Value::is_object);
        }
        h
    }

    fn stale_workspace_book() -> Value {
        json!({
            "paintings": { "sky_paint": { "x": [1], "y": [1] } },
            "backplates": [
                { "id": "sky", "depth": 0.9, "size": 1.0 },
                { "id": "old", "depth": 0.5, "size": 1.0 },
                { "id": "lamp", "depth": 0.45, "size": 1.0, "parent": "old" }
            ],
            "layeredManifest": {
                "version": 1,
                "source": "hero-peel",
                "layers": [
                    { "id": "sky", "role": "sky", "renderMode": "plane", "url": "assets/layers/sky.png" },
                    { "id": "old", "role": "mid", "renderMode": "plane" },
                    { "id": "lamp", "role": "light", "renderMode": "plane", "parent": "old" },
                    { "id": "tree", "role": "tree", "renderMode": "particles", "rig": "tree" },
                    { "role": "orphan-without-id" }
                ]
            }
        })
    }

    #[test]
    fn lowered_book_without_backplates_stays_without_them() {
        let h = hydration(stale_workspace_book());
        let mut book = json!({ "entities": {}, "scenes": [{ "name": "s", "holds": {} }] });
        h.apply(&mut book);
        assert!(book.get("backplates").is_none(), "deleted planes resurrected: {book}");
        assert!(book.get("layeredManifest").is_none(), "no surviving layer, no manifest: {book}");
        assert!(book["paintings"]["sky_paint"].is_object(), "sampled paintings still fill");
    }

    #[test]
    fn manifest_keeps_only_surviving_layers_with_fresh_parents_and_metadata() {
        let h = hydration(stale_workspace_book());
        // `lamp` survives, re-parented under `sky`; `old` was deleted; actor `tree` is still held.
        let mut book = json!({
            "backplates": [
                { "id": "sky", "depth": 0.9, "size": 1.0 },
                { "id": "lamp", "depth": 0.45, "size": 1.0, "parent": "sky" }
            ],
            "entities": { "tree": {} },
            "scenes": [{ "name": "s", "holds": { "tree": { "at": [0, 0] } } }]
        });
        h.apply(&mut book);
        assert_eq!(book["backplates"].as_array().map(Vec::len), Some(2), "fresh structure kept");
        let manifest = &book["layeredManifest"];
        assert_eq!(manifest["version"], json!(1));
        assert_eq!(manifest["source"], json!("hero-peel"), "legitimate metadata kept");
        let ids: Vec<&str> = manifest["layers"].as_array().unwrap().iter().filter_map(|l| l["id"].as_str()).collect();
        assert_eq!(ids, ["sky", "lamp", "tree"]);
        assert_eq!(manifest["layers"][0]["url"], json!("assets/layers/sky.png"));
        assert_eq!(manifest["layers"][1]["parent"], json!("sky"), "parent follows the fresh Book");
        assert_eq!(manifest["layers"][2]["rig"], json!("tree"));

        // A top-level plane drops a stale `parent`.
        let mut flat = json!({
            "backplates": [{ "id": "lamp", "depth": 0.45, "size": 1.0 }],
            "entities": {},
            "scenes": []
        });
        h.apply(&mut flat);
        assert!(flat["layeredManifest"]["layers"][0].get("parent").is_none(), "{flat}");
    }

    #[test]
    fn authored_manifest_and_legacy_raw_book_are_untouched() {
        let raw = stale_workspace_book();
        let h = hydration(raw.clone());
        let mut legacy = raw.clone();
        h.apply(&mut legacy);
        assert_eq!(legacy["backplates"], raw["backplates"]);
        assert_eq!(legacy["layeredManifest"], raw["layeredManifest"]);
    }

    #[test]
    fn deleted_look_and_changes_are_never_resurrected_from_book_json() {
        let h = hydration(json!({
            "look": { "preset": "gouache studio", "paper": 0.42 },
            "changes": { "wind": { "duration": 3.0 } }
        }));
        // When `.pc` omits `look` and `changes`, neither is resurrected.
        let mut omitted = json!({ "entities": {}, "scenes": [] });
        h.apply(&mut omitted);
        assert!(omitted.get("look").is_none(), "deleted look must not resurrect: {omitted}");
        assert!(omitted.get("changes").is_none(), "deleted changes must not resurrect: {omitted}");

        // When `.pc` authors a matching preset name, its calibrated object expands cleanly.
        let mut matching = json!({ "look": "gouache studio", "entities": {}, "scenes": [] });
        h.apply(&mut matching);
        assert_eq!(matching["look"]["paper"], json!(0.42));

        // When `.pc` authors a different preset name, the stale calibration is ignored.
        let mut changed = json!({ "look": "watercolour", "entities": {}, "scenes": [] });
        h.apply(&mut changed);
        assert_eq!(changed["look"], json!("watercolour"));
    }
}
