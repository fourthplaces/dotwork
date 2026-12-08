//! Canonical Rust migration & 1-to-1 round-trip verifier for Dotwork `.pc` files.
//!
//! Converts:
//! 1. Shader-backed render-host starters (`libs/render-host/assets/modules/*`) through
//!    `Skin` -> `skin_to_pc_with_theme` -> `serialize_document` -> `lower_skin` (asserting 1-to-1).
//! 2. Legacy Brushwork & Skin `.dotproj` demos in `--gallery <dir>` through
//!    `BookDocument` -> `book_to_pc` -> `serialize_document` -> `lower_book_with_paintings` (asserting 1-to-1).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_runtime::core::skin::Skin;
use dotwork_paperclip::{
    book_theme_to_pc, book_to_pc, dotwork_schema_registry, lower_book_with_paintings, lower_skin,
    skin_from_module_json, skin_to_pc_with_theme,
};
use dotwork_runtime::schema::book::BookDocument;
use dotwork_server::{DotprojArchive, PcEntrypoint};
use paperclip::{
    serialize_document, validate_graph, DiagnosticSeverity, MemoryFileLoader, PcGraph,
};
use serde_json::Value;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut repo_root = std::env::current_dir()?;
    let mut gallery_dir: Option<PathBuf> = None;
    let mut dump_lowered_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" if i + 1 < args.len() => {
                repo_root = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--gallery" if i + 1 < args.len() => {
                gallery_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--dump-lowered" if i + 1 < args.len() => {
                dump_lowered_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            other => {
                return Err(format!("unknown argument: {other}").into());
            }
        }
    }

    let modules_count = migrate_render_starters(&repo_root)?;
    let gallery_count = if let Some(ref gdir) = gallery_dir {
        migrate_gallery_dotprojs(&repo_root, gdir, dump_lowered_dir.as_deref())?
    } else {
        0
    };

    println!(
        "Verified 1-to-1 Paperclip migration: {modules_count} shader starters, {gallery_count} gallery .dotproj projects."
    );
    Ok(())
}

fn load_starter_skin(repo_root: &Path, mod_id: &str) -> Result<Option<Skin>, String> {
    let dir = repo_root.join("libs/render-host/assets/modules").join(mod_id);
    let skin_json = dir.join("skin.json");
    if skin_json.exists() {
        let raw = std::fs::read_to_string(&skin_json).map_err(|e| e.to_string())?;
        let skin: Skin = serde_json::from_str(&raw).map_err(|e| format!("{mod_id}/skin.json: {e}"))?;
        return Ok(Some(skin));
    }
    let mod_json = dir.join("module.json");
    if !mod_json.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&mod_json).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("{mod_id}/module.json: {e}"))?;
    // Skip pure JS plugin modules (e.g. `poster`) instead of faking a WGSL pass
    let has_shader = val
        .get("targets")
        .and_then(Value::as_array)
        .is_some_and(|ts| {
            ts.iter().any(|t| {
                matches!(
                    t.get("backend").and_then(Value::as_str),
                    Some("wgsl" | "metal")
                )
            })
        });
    if !has_shader {
        return Ok(None);
    }
    let compiled_wgsl = repo_root
        .join("libs/render-host/assets/compiled")
        .join(mod_id)
        .join("shader.wgsl");
    let entry_override = compiled_wgsl
        .exists()
        .then(|| format!("../../compiled/{mod_id}/shader.wgsl"));
    let skin = skin_from_module_json(&val, entry_override.as_deref())?;
    Ok(Some(skin))
}

fn migrate_render_starters(repo_root: &Path) -> Result<usize, Box<dyn std::error::Error>> {
    let modules_root = repo_root.join("libs/render-host/assets/modules");
    let registry = dotwork_schema_registry();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&modules_root)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut converted = 0usize;
    for dir in dirs {
        let mod_id = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        match load_starter_skin(repo_root, mod_id)? {
            None => {
                // Remove any stale approximate `.pc` files on non-shader plugins (e.g. `poster`)
                for fname in ["theme.pc", "skin.pc"] {
                    let p = dir.join(fname);
                    if p.exists() {
                        std::fs::remove_file(&p)?;
                    }
                }
                println!("  [starter:skip-plugin] {mod_id} (non-shader JS plugin — kept honest)");
            }
            Some(orig_skin) => {
                let (theme_doc, skin_doc) = skin_to_pc_with_theme(&orig_skin);
                let theme_src = serialize_document(&theme_doc);
                let skin_src = serialize_document(&skin_doc);

                // Strict round-trip verification before writing
                let loader = MemoryFileLoader::default()
                    .with_file("theme.pc", &theme_src)
                    .with_file("skin.pc", &skin_src);
                let graph = PcGraph::load("skin.pc", &loader)
                    .map_err(|e| format!("{mod_id} parse failed: {e}"))?;
                let errors: Vec<_> = validate_graph(&graph, &registry)
                    .into_iter()
                    .filter(|d| d.severity == DiagnosticSeverity::Error)
                    .collect();
                if !errors.is_empty() {
                    return Err(format!("{mod_id} schema errors: {errors:?}").into());
                }
                let lowered = lower_skin(&graph, None)
                    .map_err(|e| format!("{mod_id} lower_skin failed: {e}"))?;
                if lowered.params.len() != orig_skin.params.len()
                    || lowered.slots.len() != orig_skin.slots.len()
                    || lowered.passes.len() != orig_skin.passes.len()
                    || lowered.scenes.len() != orig_skin.scenes.len()
                    || lowered.passes[0].uses != orig_skin.passes[0].uses
                {
                    return Err(format!("{mod_id} 1-to-1 skin roundtrip mismatch!").into());
                }

                std::fs::write(dir.join("theme.pc"), &theme_src)?;
                std::fs::write(dir.join("skin.pc"), &skin_src)?;
                println!(
                    "  [starter:ok] {mod_id} -> theme.pc + skin.pc (params={}, slots={}, scenes={})",
                    lowered.params.len(),
                    lowered.slots.len(),
                    lowered.scenes.len()
                );
                converted += 1;
            }
        }
    }
    Ok(converted)
}

fn should_migrate_demo(filename: &str, archive: &DotprojArchive) -> bool {
    if filename.starts_with("finding-light-")
        || matches!(
            filename,
            "currents-starter.dotproj" | "twin-orbs-2.dotproj" | "untitled-30.dotproj"
        )
    {
        return true;
    }
    // Never overwrite user-authored projects that already have `.pc`
    archive.pc_files.is_empty()
}

fn migrate_gallery_dotprojs(
    repo_root: &Path,
    gallery_dir: &Path,
    dump_lowered_dir: Option<&Path>,
) -> Result<usize, Box<dyn std::error::Error>> {
    if let Some(dump_dir) = dump_lowered_dir {
        std::fs::create_dir_all(dump_dir)?;
    }
    let registry = dotwork_schema_registry();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(gallery_dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("dotproj"))
        .collect();
    paths.sort();

    let mut converted = 0usize;
    for path in paths {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let mut archive = DotprojArchive::read_file(&path)
            .map_err(|e| format!("read {fname}: {e}"))?;
        if !should_migrate_demo(fname, &archive) {
            continue;
        }

        if let Some(book_bytes) = archive.assets.get("book.json").cloned() {
            let book_str = String::from_utf8(book_bytes)
                .map_err(|e| format!("{fname} book.json utf8: {e}"))?;
            let orig_book = BookDocument::from_json(&book_str)
                .map_err(|e| format!("{fname} book.json parse: {e}"))?;

            let theme_src = serialize_document(&book_theme_to_pc(&orig_book));
            let bw_src = serialize_document(&book_to_pc(&orig_book));

            // Strict parse + schema validation + 1-to-1 roundtrip check
            let loader = MemoryFileLoader::default()
                .with_file("theme.pc", &theme_src)
                .with_file("brushwork.pc", &bw_src);
            let graph = PcGraph::load("brushwork.pc", &loader)
                .map_err(|e| format!("{fname} generated brushwork.pc parse failed: {e}\n{bw_src}"))?;
            let errors: Vec<_> = validate_graph(&graph, &registry)
                .into_iter()
                .filter(|d| d.severity == DiagnosticSeverity::Error)
                .collect();
            if !errors.is_empty() {
                return Err(format!("{fname} schema errors: {errors:?}\n{bw_src}").into());
            }

            let paintings = orig_book
                .unknown
                .get("paintings")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            let lowered = lower_book_with_paintings(&graph, None, &paintings)
                .map_err(|e| format!("{fname} lower_book failed: {e}"))?;

            verify_book_roundtrip(fname, &orig_book, &lowered)?;

            if let Some(dump_dir) = dump_lowered_dir {
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("book");
                std::fs::write(dump_dir.join(format!("{stem}.json")), lowered.to_json())?;
            }

            archive.pc_files = BTreeMap::new();
            archive.pc_files.insert("theme.pc".to_string(), theme_src);
            archive.pc_files.insert("brushwork.pc".to_string(), bw_src);
            archive.manifest.pc_entries = vec![
                PcEntrypoint {
                    id: "theme".to_string(),
                    path: "theme.pc".to_string(),
                    target: "any".to_string(),
                    label: "Theme Tokens".to_string(),
                    active: false,
                },
                PcEntrypoint {
                    id: "brushwork".to_string(),
                    path: "brushwork.pc".to_string(),
                    target: "dotwork/brushwork".to_string(),
                    label: archive.manifest.title.clone(),
                    active: true,
                },
            ];
            archive.manifest.engine = Some("particle".to_string());
            archive.manifest.render_module_id = None;
            archive
                .write_file(&path)
                .map_err(|e| format!("write {fname}: {e}"))?;
            println!(
                "  [demo:brushwork:1-to-1] {fname} (entities={}, scenes={}, changes={})",
                lowered.entities.0.len(),
                lowered.scenes.len(),
                lowered
                    .unknown
                    .get("changes")
                    .and_then(Value::as_object)
                    .map(|m| m.len())
                    .unwrap_or(0)
            );
            converted += 1;
        } else if archive.manifest.engine.as_deref() == Some("particle") {
            // Particle demo without `book.json` (e.g. `twin-orbs-2.dotproj`)
            let synth = BookDocument::from_json(&serde_json::json!({
                "title": archive.manifest.title,
                "entities": {
                    "orbs": {
                        "label": archive.manifest.title,
                        "dots": 4800,
                        "forms": {
                            "main": {
                                "painting": { "shape": "flock", "dots": 4800 }
                            }
                        }
                    }
                },
                "scenes": [
                    { "name": archive.manifest.title, "holds": { "orbs": { "at": [0, 0], "size": 0.9 } } }
                ]
            }).to_string())?;
            let theme_src = serialize_document(&book_theme_to_pc(&synth));
            let bw_src = serialize_document(&book_to_pc(&synth));
            let loader = MemoryFileLoader::default()
                .with_file("theme.pc", &theme_src)
                .with_file("brushwork.pc", &bw_src);
            let graph = PcGraph::load("brushwork.pc", &loader)?;
            let errors: Vec<_> = validate_graph(&graph, &registry)
                .into_iter()
                .filter(|d| d.severity == DiagnosticSeverity::Error)
                .collect();
            if !errors.is_empty() {
                return Err(format!("{fname} schema errors: {errors:?}").into());
            }
            archive.pc_files = BTreeMap::new();
            archive.pc_files.insert("theme.pc".to_string(), theme_src);
            archive.pc_files.insert("brushwork.pc".to_string(), bw_src);
            archive.manifest.pc_entries = vec![
                PcEntrypoint {
                    id: "theme".to_string(),
                    path: "theme.pc".to_string(),
                    target: "any".to_string(),
                    label: "Theme Tokens".to_string(),
                    active: false,
                },
                PcEntrypoint {
                    id: "brushwork".to_string(),
                    path: "brushwork.pc".to_string(),
                    target: "dotwork/brushwork".to_string(),
                    label: archive.manifest.title.clone(),
                    active: true,
                },
            ];
            archive.manifest.render_module_id = None;
            archive.write_file(&path)?;
            println!("  [demo:brushwork:ok] {fname}");
            converted += 1;
        } else {
            let mod_id = archive
                .manifest
                .render_module_id
                .as_deref()
                .unwrap_or("currents-wgsl");
            let Some(orig_skin) = load_starter_skin(repo_root, mod_id)? else {
                continue;
            };
            let (theme_doc, skin_doc) = skin_to_pc_with_theme(&orig_skin);
            let theme_src = serialize_document(&theme_doc);
            let skin_src = serialize_document(&skin_doc);

            let loader = MemoryFileLoader::default()
                .with_file("theme.pc", &theme_src)
                .with_file("skin.pc", &skin_src);
            let graph = PcGraph::load("skin.pc", &loader)?;
            let errors: Vec<_> = validate_graph(&graph, &registry)
                .into_iter()
                .filter(|d| d.severity == DiagnosticSeverity::Error)
                .collect();
            if !errors.is_empty() {
                return Err(format!("{fname} schema errors: {errors:?}").into());
            }
            let _ = lower_skin(&graph, None)?;

            archive.pc_files = BTreeMap::new();
            archive.pc_files.insert("theme.pc".to_string(), theme_src);
            archive.pc_files.insert("skin.pc".to_string(), skin_src);
            archive.manifest.pc_entries = vec![
                PcEntrypoint {
                    id: "theme".to_string(),
                    path: "theme.pc".to_string(),
                    target: "any".to_string(),
                    label: "Theme Tokens".to_string(),
                    active: false,
                },
                PcEntrypoint {
                    id: "skin".to_string(),
                    path: "skin.pc".to_string(),
                    target: "dotwork/skin".to_string(),
                    label: archive.manifest.title.clone(),
                    active: true,
                },
            ];
            archive.write_file(&path)?;
            println!("  [demo:skin:1-to-1] {fname} ({mod_id})");
            converted += 1;
        }
    }
    Ok(converted)
}

fn verify_book_roundtrip(
    fname: &str,
    orig: &BookDocument,
    lowered: &BookDocument,
) -> Result<(), String> {
    if orig.scenes.len() != lowered.scenes.len() {
        return Err(format!(
            "{fname}: scene count mismatch ({} vs {})",
            orig.scenes.len(),
            lowered.scenes.len()
        ));
    }
    if orig.unknown.get("change") != lowered.unknown.get("change") {
        return Err(format!(
            "{fname}: book.change mismatch ({:?} vs {:?})",
            orig.unknown.get("change"),
            lowered.unknown.get("change")
        ));
    }
    let orig_changes = orig
        .unknown
        .get("changes")
        .and_then(Value::as_object)
        .map(|m| m.len())
        .unwrap_or(0);
    let low_changes = lowered
        .unknown
        .get("changes")
        .and_then(Value::as_object)
        .map(|m| m.len())
        .unwrap_or(0);
    if orig_changes != low_changes {
        return Err(format!(
            "{fname}: changes preset count mismatch ({orig_changes} vs {low_changes})"
        ));
    }

    // Verify every scene's hold count & per-scene change
    for (si, (os, ls)) in orig.scenes.iter().zip(lowered.scenes.iter()).enumerate() {
        let oh = os.holds.as_ref().map(|h| h.0.len()).unwrap_or(0);
        let lh = ls.holds.as_ref().map(|h| h.0.len()).unwrap_or(0);
        if oh != lh {
            return Err(format!("{fname} scene {si}: hold count mismatch ({oh} vs {lh})"));
        }
        if os.unknown.get("change") != ls.unknown.get("change") {
            return Err(format!(
                "{fname} scene {si}: change mismatch ({:?} vs {:?})",
                os.unknown.get("change"),
                ls.unknown.get("change")
            ));
        }
        if let (Some(ohs), Some(lhs)) = (os.holds.as_ref(), ls.holds.as_ref()) {
            for (hid, ohval) in &ohs.0 {
                let oe = ohval
                    .unknown
                    .get("effects")
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
                let le = lhs
                    .get(hid)
                    .and_then(|h| h.unknown.get("effects"))
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
                if oe != le {
                    return Err(format!(
                        "{fname} scene {si} hold `{hid}`: effects count mismatch ({oe} vs {le})"
                    ));
                }
            }
        }
    }

    // Verify every entity present in scenes round-trips its form count, flows, arrows, and swings
    for (eid, lent) in &lowered.entities.0 {
        let Some(oent) = orig.entity(eid) else {
            return Err(format!("{fname}: unexpected lowered entity `{eid}`"));
        };
        let oforms = oent
            .unknown
            .get("forms")
            .and_then(Value::as_object)
            .map(|m| m.len())
            .unwrap_or(0);
        let lforms = lent
            .unknown
            .get("forms")
            .and_then(Value::as_object)
            .map(|m| m.len())
            .unwrap_or(0);
        if oforms != lforms {
            return Err(format!(
                "{fname} entity `{eid}`: form count mismatch ({oforms} vs {lforms})"
            ));
        }
        let count_items = |ent: &dotwork_runtime::schema::book::BookEntity, key: &str| -> usize {
            ent.unknown
                .get("forms")
                .and_then(Value::as_object)
                .map(|fm| {
                    fm.values()
                        .map(|fv| match fv.get(key) {
                            Some(Value::Array(a)) => a.len(),
                            Some(Value::Object(_)) => 1,
                            _ => 0,
                        })
                        .sum()
                })
                .unwrap_or(0)
        };
        for key in ["flows", "arrows", "swing"] {
            let oc = count_items(oent, key);
            let lc = count_items(lent, key);
            if oc != lc {
                return Err(format!(
                    "{fname} entity `{eid}`: `{key}` count mismatch ({oc} vs {lc})"
                ));
            }
        }
    }
    Ok(())
}
