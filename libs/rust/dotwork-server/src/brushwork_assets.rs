//! Canonical fill-missing hydration of a freshly lowered Brushwork Book from the session workspace.
//!
//! A `.pc` lowering only carries what the source says. Session-sampled dot paintings
//! (`assets/book.json` + `assets/paintings/*.json`), calibrated `look` / `changes`, multiplane
//! `backplates`, the `layeredManifest`, and generated `editGroup` ownership links live in the
//! workspace. This fills them in **only where the fresh Book is missing them**: authored data
//! always wins, and hold placements / hold membership always come from the fresh lowering, so a
//! stale `at` / `size` is never restored and a removed hold is never resurrected.
//!
//! Workspace `assets/...` URLs are left as-is (canonical, portable); live views rewrite them to
//! blob routes on their own.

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
    changes: Option<Value>,
    backplates: Option<Value>,
    layered_manifest: Option<Value>,
    previous_scenes: Vec<Value>,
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
            out.look = prev.remove("look").filter(|v| !v.is_null());
            out.changes = prev.remove("changes").filter(Value::is_object);
            out.backplates = prev
                .remove("backplates")
                .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()));
            out.layered_manifest = prev.remove("layeredManifest").filter(Value::is_object);
            if let Some(Value::Array(scenes)) = prev.remove("scenes") {
                out.previous_scenes = scenes;
            }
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

    /// Fill what `book` is missing. Never overwrites authored values.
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
        if let Some(look) = &self.look {
            let fills = match obj.get("look") {
                None | Some(Value::Null) => true,
                // A preset name may be expanded by its calibrated object, but never by one
                // calibrated for a different preset (the author changed it).
                Some(Value::String(preset)) => {
                    look.is_object()
                        && look
                            .get("preset")
                            .and_then(Value::as_str)
                            .is_none_or(|p| p == preset.as_str())
                }
                _ => false,
            };
            if fills {
                obj.insert("look".to_string(), look.clone());
            }
        }
        if let Some(changes) = &self.changes {
            obj.entry("changes").or_insert_with(|| changes.clone());
        }
        if let Some(backplates) = &self.backplates {
            let missing = obj
                .get("backplates")
                .and_then(Value::as_array)
                .is_none_or(|a| a.is_empty());
            if missing {
                obj.insert("backplates".to_string(), backplates.clone());
            }
        }
        if let Some(manifest) = &self.layered_manifest {
            obj.entry("layeredManifest").or_insert_with(|| manifest.clone());
        }
        if let Some(scenes) = obj.get_mut("scenes").and_then(Value::as_array_mut) {
            self.carry_edit_groups(scenes);
        }
    }

    /// Re-attach generated `editGroup` links to holds that still exist in the same scene, only
    /// while the group's root hold also still exists there (no dangling links). Placement and
    /// membership are untouched.
    fn carry_edit_groups(&self, scenes: &mut [Value]) {
        for (idx, scene) in scenes.iter_mut().enumerate() {
            let previous = match scene.get("name").and_then(Value::as_str) {
                Some(name) => self
                    .previous_scenes
                    .iter()
                    .find(|s| s.get("name").and_then(Value::as_str) == Some(name)),
                None => self
                    .previous_scenes
                    .get(idx)
                    .filter(|s| s.get("name").is_none()),
            };
            let Some(prev_holds) = previous
                .and_then(|s| s.get("holds"))
                .and_then(Value::as_object)
            else {
                continue;
            };
            let Some(holds) = scene.get_mut("holds").and_then(Value::as_object_mut) else {
                continue;
            };
            let links: Vec<(String, Value)> = prev_holds
                .iter()
                .filter_map(|(id, hold)| {
                    let group = hold.get("editGroup")?;
                    let root = group.as_str()?;
                    (holds.contains_key(id) && holds.contains_key(root))
                        .then(|| (id.clone(), group.clone()))
                })
                .collect();
            for (id, group) in links {
                if let Some(hold) = holds.get_mut(&id).and_then(Value::as_object_mut) {
                    hold.entry("editGroup").or_insert(group);
                }
            }
        }
    }
}
