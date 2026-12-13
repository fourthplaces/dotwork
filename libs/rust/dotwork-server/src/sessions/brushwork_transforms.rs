//! Edit groups for `brushwork.entity.transform` (`docs/brushwork-architecture.md`).
//!
//! Membership is never guessed. It comes only from an explicit generated `editGroup` whose root
//! names itself, as stored in `assets/book.json`: `layeredManifest.layers` for backplates, the
//! scene's holds for holds (same scene only; an `editGroup` authored on the lowered hold wins, as
//! in `brushwork_assets` hydration and the Studio preview). Sizes and positions always come from a fresh
//! lowering of the source, which also supplies the AST ids to edit. Only that metadata is decoded
//! from the stored Book; paintings are skipped, never copied.

use std::collections::BTreeMap;

use dotwork_paperclip::LoweredBook;
use dotwork_runtime::schema::book::BookHold;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::workspace_store::WorkspaceReader;

/// One planned `SetElementArg`: `(AST element id, arg, value)`.
pub(super) type ArgEdit = (String, &'static str, Value);

const CMD: &str = "brushwork.entity.transform";
/// Runtime defaults for a hold without `at` / `size`.
const ORIGIN: [f64; 2] = [0.0, 0.0];
const UNIT: f64 = 1.0;

/// Lower `pc/<path>` from the workspace with its AST provenance (no paintings).
pub(super) fn lower_source<W: WorkspaceReader + ?Sized>(
    workspace: &W,
    path: &str,
) -> Result<LoweredBook, String> {
    let mem = workspace
        .text_map_under("pc/")
        .into_iter()
        .fold(paperclip::MemoryFileLoader::default(), |m, (rel, src)| m.with_file(rel, src));
    let graph = paperclip::PcGraph::load(path, &mem)
        .map_err(|e| format!("{CMD}: cannot load `{path}`: {e}"))?;
    dotwork_paperclip::lower_book_with_source_map(&graph, None, &serde_json::Map::new())
        .map_err(|e| format!("{CMD}: cannot lower `{path}`: {e}"))
}

/// `editGroup` metadata of the stored `assets/book.json`.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct StoredGroups {
    layered_manifest: Manifest,
    scenes: Vec<StoredScene>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Manifest {
    layers: Vec<Tagged>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct StoredScene {
    name: Value,
    holds: BTreeMap<String, Tagged>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Tagged {
    id: Value,
    edit_group: Value,
}

impl StoredGroups {
    /// Unreadable or absent metadata means no groups: every edit stays single.
    pub(super) fn read<W: WorkspaceReader + ?Sized>(workspace: &W) -> Self {
        workspace
            .read_bytes("assets/book.json")
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

/// Resolve the book-level `Backplate` `id` to its AST id, plus sibling `size` edits. When the
/// manifest names it as the root of its own edit group, every attached sibling scales by the same
/// factor from its fresh lowered size. A non-root (e.g. an attached light) changes alone.
/// Everything but `size` stays as authored.
pub(super) fn backplate_resize(
    lowered: &LoweredBook,
    stored: &StoredGroups,
    path: &str,
    id: &str,
    size: f64,
) -> Result<(String, Vec<ArgEdit>), String> {
    if !(size.is_finite() && size > 0.0) {
        return Err(format!("{CMD}: backplate \"size\" must be a positive number."));
    }
    let plates = lowered.book.backplates.as_deref().unwrap_or_default();
    let find = |want: &str| {
        let mut hits = plates
            .iter()
            .zip(&lowered.backplate_source_ids)
            .filter(|(bp, _)| bp.id == want);
        match (hits.next(), hits.next()) {
            (Some((bp, src)), None) => Ok((src.clone(), bp.size)),
            (None, _) => Err(format!("{CMD}: backplate `{want}` not found in `{path}`.")),
            _ => Err(format!("{CMD}: backplate `{want}` is ambiguous in `{path}`.")),
        }
    };
    let (root_src, old) = find(id)?;
    let mut edits = Vec::new();
    let layers = &stored.layered_manifest.layers;
    let is_root = layers
        .iter()
        .any(|l| l.id.as_str() == Some(id) && l.edit_group.as_str() == Some(id));
    let mut siblings: Vec<&str> = layers
        .iter()
        .filter(|l| is_root && l.edit_group.as_str() == Some(id))
        .filter_map(|l| l.id.as_str())
        .filter(|sib| *sib != id)
        .collect();
    siblings.sort_unstable();
    siblings.dedup();
    if !siblings.is_empty() && !(old.is_finite() && old > 0.0) {
        return Err(format!("{CMD}: backplate `{id}` has no positive size to scale its group from."));
    }
    for sib in siblings {
        let (src, sib_size) = find(sib)?;
        edits.push((src, "size", json!(round(sib_size * size / old))));
    }
    Ok((root_src, edits))
}

/// Placement edits for the other members when `hold_id` is the explicit root (`editGroup`, authored
/// or else stored, naming itself) of a group held at the top level of scene `scene_idx`. Sizes multiply by the
/// root's scale; positions scale about the root's authored position, then follow its move. Depth
/// and everything else stay as authored. Empty when the hold is not a root, has no members, or
/// neither `at` nor `size` is given.
pub(super) fn hold_group_edits(
    lowered: &LoweredBook,
    stored: &StoredGroups,
    scene_idx: usize,
    hold_id: &str,
    at: Option<&Value>,
    size: Option<f64>,
) -> Result<Vec<ArgEdit>, String> {
    let scene = &lowered.book.scenes[scene_idx];
    let holds = scene.holds.as_ref().map(|kl| kl.0.as_slice()).unwrap_or_default();
    // Same scene pairing as `brushwork_assets` hydration: by name, else unnamed at the same index.
    let stored_holds = stored
        .scenes
        .iter()
        .enumerate()
        .find(|(i, s)| match scene.name.as_deref() {
            Some(name) => s.name.as_str() == Some(name),
            None => *i == scene_idx && s.name.is_null(),
        })
        .map(|(_, s)| &s.holds);
    // An authored `editGroup` wins; otherwise the stored link of the same hold. Both the member
    // and the root (`hold_id`, required below) exist in the fresh scene, so no link dangles.
    let in_group = |id: &str, h: &BookHold| {
        let group = match h.unknown.get("editGroup") {
            Some(authored) => authored.as_str(),
            None => stored_holds.and_then(|m| m.get(id)).and_then(|t| t.edit_group.as_str()),
        };
        group == Some(hold_id)
    };
    let Some((_, root)) = holds.iter().find(|(id, _)| id == hold_id) else {
        return Ok(Vec::new());
    };
    if (at.is_none() && size.is_none()) || !in_group(hold_id, root) {
        return Ok(Vec::new());
    }
    let members: Vec<&(String, BookHold)> = holds
        .iter()
        .filter(|(id, h)| id != hold_id && in_group(id, h))
        .collect();
    if members.is_empty() {
        return Ok(Vec::new());
    }
    let root_at = root.at.unwrap_or(ORIGIN);
    let new_at = match at {
        None => root_at,
        Some(v) => as_pair(v)
            .ok_or_else(|| format!("{CMD}: group root `{hold_id}` needs \"at\" as [x, y]."))?,
    };
    let k = match size {
        None => 1.0,
        Some(s) => {
            let old = root.size.unwrap_or(UNIT);
            if !(s.is_finite() && s > 0.0 && old.is_finite() && old > 0.0) {
                return Err(format!("{CMD}: group root `{hold_id}` needs positive sizes to scale."));
            }
            s / old
        }
    };
    let mut edits = Vec::new();
    for (id, m) in members {
        let src = lowered
            .hold_source_ids
            .get(&(scene_idx, id.clone()))
            .ok_or_else(|| {
                format!("{CMD}: group member `{id}` of `{hold_id}` is not authored in this scene.")
            })?;
        let m_at = m.at.unwrap_or(ORIGIN);
        let next = [0, 1].map(|i| round(new_at[i] + (m_at[i] - root_at[i]) * k));
        if next != m_at {
            edits.push((src.clone(), "at", json!(next)));
        }
        if size.is_some() {
            edits.push((src.clone(), "size", json!(round(m.size.unwrap_or(UNIT) * k))));
        }
    }
    Ok(edits)
}

fn as_pair(v: &Value) -> Option<[f64; 2]> {
    match v.as_array()?.as_slice() {
        [x, y] => Some([x.as_f64()?, y.as_f64()?]),
        _ => None,
    }
}

/// Keep written source readable (`1.4`, not `1.4000000000000001`).
fn round(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}
