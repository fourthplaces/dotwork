//! Seeded multi-file History Engine, PatchTape, ActiveSourceMux, Element Time Machine &
//! Detach/Fork/Upstream Graft Fuzzer + Latency Benchmark Suite.
//!
//! Run with default seeds:
//!   RUSTC_WRAPPER='' cargo test -p dotwork-server --test history_fuzz -- --nocapture
//! Scale up seeds for deep torture testing:
//!   FUZZ_SEEDS=300 RUSTC_WRAPPER='' cargo test -p dotwork-server --test history_fuzz --release -- --nocapture

use std::collections::BTreeSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use dotwork_server::history_engine::{
    apply_prepared_commit, build_patch_tape, filter_beats_for_element, load_workspace_pc_graph,
    prepare_commit, ActiveGraphSource, BeatKind, BeatNote, CommitCompatibility, CommitScope,
    GraphHistoryStore, HtmlCompileCache, PatchTapeStep, SurfaceSnap,
};
use dotwork_server::history_targets::{HtmlTargetAdapter, UniversalMux};
use dotwork_server::workspace_store::{
    DocOp, ProjectMetaState, RetentionPolicy, WorkspaceReader, WorkspaceTransaction,
};
use paperclip::graft::GraftStrategy;
use paperclip::{validate_graph, DiagnosticSeverity, TargetSchemaRegistry};
use paperclip_html::PatchedHtmlState;

// ═════════════════════════════════════════════════════════════════════════════
// Deterministic Seeded PRNG (SplitMix64 — matching paperclip/tests/graph_fuzz.rs)
// ═════════════════════════════════════════════════════════════════════════════

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9e3779b97f4a7c15))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() as usize) % n
        }
    }
    fn hex_color(&mut self) -> String {
        format!("#{:06x}", (self.next_u64() & 0xffffff) as u32)
    }
    fn pick<T: Copy>(&mut self, slice: &[T]) -> T {
        slice[self.range(slice.len())]
    }
}

fn fuzz_seeds(default_seeds: u64) -> u64 {
    std::env::var("FUZZ_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default_seeds)
}

fn temp_test_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "dotwork-history-fuzz-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

// ═════════════════════════════════════════════════════════════════════════════
// Randomized Multi-File Paperclip Project Generator
// ═════════════════════════════════════════════════════════════════════════════

fn gen_theme_pc(
    accent: &str,
    bg: &str,
    fg: &str,
    pad_px: u32,
    radius_px: u32,
    include_pill_mixin: bool,
    include_accent_token: bool,
) -> String {
    let accent_line = if include_accent_token {
        format!("public token accent = {accent}\n")
    } else {
        String::new()
    };
    let pill_mixin = if include_pill_mixin {
        format!(
            r#"
public style pillSurface {{
  border-radius: {radius_px}px
  padding: {pad_px}px
}}
"#
        )
    } else {
        String::new()
    };
    format!(
        r#"target html
public token bg = {bg}
public token fg = {fg}
{accent_line}
public style cardSurface {{
  background: var(bg)
  color: var(fg)
  padding: {pad_px}px
}}
{pill_mixin}
"#
    )
}

fn gen_button_pc(
    theme_rel: &str,
    use_accent_token: bool,
    use_pill_mixin: bool,
    fallback_bg: &str,
    font_weight: u32,
    border_px: u32,
    include_loading_variant: bool,
) -> String {
    let bg_expr = if use_accent_token {
        "var(th.accent)".to_string()
    } else {
        fallback_bg.to_string()
    };
    let extends_clause = if use_pill_mixin {
        " extends th.pillSurface"
    } else {
        ""
    };
    let variant_decl = if include_loading_variant {
        "  variant loading\n"
    } else {
        ""
    };
    let variant_style = if include_loading_variant {
        "    style variant loading {\n      opacity: 0.5\n    }\n"
    } else {
        ""
    };
    format!(
        r#"target html
import "{theme_rel}" as th

public component ActionButton {{
  prop label = "Go"
{variant_decl}  render button btnRoot {{
    style{extends_clause} {{
      background: {bg_expr}
      color: var(th.fg)
      font-weight: {font_weight}
      border: {border_px}px solid #ffffff
    }}
{variant_style}    span btnText {{
      text label
    }}
  }}
}}
"#
    )
}

fn gen_home_pc(
    theme_rel: &str,
    button_rel: &str,
    extra_import: Option<(&str, &str)>,
    heading: &str,
    btn_label: &str,
    extra_children: usize,
    gap_px: u32,
    frame_w: u32,
) -> String {
    let imp_extra = extra_import
        .map(|(p, alias)| format!("import \"{p}\" as {alias}\n"))
        .unwrap_or_default();
    let use_extra = extra_import
        .map(|(_, alias)| format!("      {alias}.ExtraChip()\n"))
        .unwrap_or_default();
    let mut extras = String::new();
    for i in 0..extra_children {
        extras.push_str(&format!(
            "      div item_{i} {{\n        text \"Row {i}\"\n      }}\n"
        ));
    }
    format!(
        r#"target html
import "{theme_rel}" as th
import "{button_rel}" as btn
{imp_extra}
/**
 * @frame(x: 0, y: 0, width: {frame_w}, height: 640)
 */
public component HomePage {{
  render div pageRoot {{
    style extends th.cardSurface {{
      display: flex
      flex-direction: column
      gap: {gap_px}px
    }}
    h1 heroTitle {{
      text "{heading}"
    }}
    div actionsRow {{
      btn.ActionButton primaryCta(label: "{btn_label}")
{use_extra}{extras}    }}
  }}
}}
"#
    )
}

fn gen_settings_pc(theme_rel: &str, button_rel: &str, title: &str) -> String {
    format!(
        r#"target html
import "{theme_rel}" as th
import "{button_rel}" as btn

public component SettingsPage {{
  render div settingsRoot {{
    style extends th.cardSurface {{
      display: flex
      flex-direction: column
      gap: 12px
    }}
    h2 settingsTitle {{
      text "{title}"
    }}
    btn.ActionButton saveBtn(label: "Save Changes")
  }}
}}
"#
    )
}

fn gen_extra_chip_pc(color: &str, text: &str) -> String {
    format!(
        r#"target html
public component ExtraChip {{
  render span chipRoot {{
    style {{
      background: {color}
      padding: 4px
    }}
    text "{text}"
  }}
}}
"#
    )
}

fn seed_base_project(rng: &mut Rng) -> GraphHistoryStore {
    let mut store = GraphHistoryStore::new(ProjectMetaState {
        engine: Some("html".to_string()),
        ..ProjectMetaState::default()
    });
    let accent = rng.hex_color();
    store
        .seed_text(
            "pc/tokens/theme.pc",
            &gen_theme_pc(&accent, "#111218", "#f8fafc", 12, 8, true, true),
        )
        .unwrap();
    store
        .seed_text(
            "pc/ui/button.pc",
            &gen_button_pc("../tokens/theme.pc", true, true, "#f59e0b", 600, 1, false),
        )
        .unwrap();
    store
        .seed_text(
            "pc/pages/home.pc",
            &gen_home_pc(
                "../tokens/theme.pc",
                "../ui/button.pc",
                None,
                "Welcome",
                "Buy Now",
                1,
                16,
                960,
            ),
        )
        .unwrap();
    store
        .seed_text(
            "pc/pages/settings.pc",
            &gen_settings_pc("../tokens/theme.pc", "../ui/button.pc", "Settings"),
        )
        .unwrap();
    store
        .seed_blob("assets/hero.png", &[0x89, 0x50, 0x4e, 0x47, 1, 2, 3, 4])
        .unwrap();
    store
        .seed_blob("sources/inspo.png", &[0x89, 0x50, 0x4e, 0x47, 9, 9, 9, 9])
        .unwrap();
    store
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 1 — Op-Log ↔ Merkle Keyframe Parity, Persistence Round-Trip & Compaction
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn fuzz_history_store_op_log_merkle_parity_persistence_and_compaction() {
    let seeds = fuzz_seeds(100);
    let steps_per_seed = 30usize;
    let mut total_beats_checked = 0usize;
    let mut total_moves = 0usize;

    for seed in 0..seeds {
        let mut rng = Rng::new(seed);
        let mut store = seed_base_project(&mut rng);
        let mut active_extras: Vec<String> = Vec::new();
        let mut bookmarked_ids: BTreeSet<String> = BTreeSet::new();
        let mut commented_ids: BTreeSet<String> = BTreeSet::new();

        for step in 0..steps_per_seed {
            let roll = rng.range(100);
            if roll < 22 {
                // Edit theme tokens
                let mut tx = WorkspaceTransaction::new("user", "user", format!("Theme tweak {step}"));
                let col = rng.hex_color();
                let pad = (rng.range(20) + 4) as u32;
                let rad = (rng.range(16) + 2) as u32;
                tx.ops.push(DocOp::PutText {
                    path: "pc/tokens/theme.pc".to_string(),
                    content: gen_theme_pc(&col, "#0f172a", "#f8fafc", pad, rad, true, true),
                    media_type: None,
                    retention: None,
                });
                let coalesce = if roll < 8 { Some("drag:theme") } else { None };
                store
                    .commit_tx(tx, BeatKind::Edit, true, coalesce)
                    .expect("theme edit");
            } else if roll < 42 {
                // Edit home page + binary asset together
                let mut tx = WorkspaceTransaction::new("Claude", "ai", format!("AI layout {step}"));
                let heading = format!("Headline {seed}-{step}");
                let cta = format!("Action {step}");
                let extra_rows = rng.range(4);
                let gap = (rng.range(24) + 6) as u32;
                tx.ops.push(DocOp::PutText {
                    path: "pc/pages/home.pc".to_string(),
                    content: gen_home_pc(
                        "../tokens/theme.pc",
                        "../ui/button.pc",
                        None,
                        &heading,
                        &cta,
                        extra_rows,
                        gap,
                        900 + (rng.range(4) * 80) as u32,
                    ),
                    media_type: None,
                    retention: None,
                });
                tx.ops.push(DocOp::PutBlob {
                    path: format!("assets/banner_{}.png", step % 3),
                    bytes: vec![0x89, 0x50, (seed as u8), (step as u8)],
                    media_type: Some("image/png".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
                let out = store
                    .commit_tx(tx, BeatKind::AiTurn, true, None)
                    .expect("home edit");
                if let Some(bid) = out.beat_id {
                    if step % 7 == 0 {
                        store.bookmark_beat(&bid, true, Some(format!("Keeper {step}")));
                        bookmarked_ids.insert(bid.clone());
                    }
                    if step % 9 == 0 {
                        store.add_beat_note(
                            &bid,
                            BeatNote {
                                id: format!("n-{step}"),
                                author: "user".to_string(),
                                at_ms: step as u64,
                                text: "Love this spacing!".to_string(),
                                source_id: Some("heroTitle".to_string()),
                                path: Some("pc/pages/home.pc".to_string()),
                            },
                        );
                        commented_ids.insert(bid.clone());
                    }
                    if step % 5 == 0 {
                        store.attach_surface_snap(
                            &bid,
                            &[0x89, 0x50, 0x4e, 0x47, step as u8],
                            Some(b"{\"heroTitle\":{\"x\":0,\"y\":0,\"width\":100,\"height\":40}}"),
                            SurfaceSnap {
                                target_id: "swiftui".to_string(),
                                canvas_path: "pc/pages/home.pc".to_string(),
                                component: Some("HomePage".to_string()),
                                png_sha256: String::new(),
                                rects_sha256: None,
                                width: 393,
                                height: 852,
                                scale: 2.0,
                                color_scheme: "dark".to_string(),
                            },
                        );
                    }
                }
            } else if roll < 58 {
                // Add a brand-new component file
                let extra_path = format!("pc/ui/extra_{step}.pc");
                let mut tx = WorkspaceTransaction::new("user", "user", format!("Add {extra_path}"));
                tx.ops.push(DocOp::PutText {
                    path: extra_path.clone(),
                    content: gen_extra_chip_pc(&rng.hex_color(), &format!("Chip {step}")),
                    media_type: None,
                    retention: None,
                });
                store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
                active_extras.push(extra_path);
            } else if roll < 72 && !active_extras.is_empty() {
                // Move/rename an existing extra file!
                let idx = rng.range(active_extras.len());
                let from = active_extras[idx].clone();
                if store.live_view().exists(&from) {
                    let to = format!("pc/ui/moved_{step}.pc");
                    let mut tx = WorkspaceTransaction::new("user", "user", format!("Move {from} -> {to}"));
                    tx.ops.push(DocOp::Move {
                        from: from.clone(),
                        to: to.clone(),
                    });
                    store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
                    active_extras[idx] = to;
                    total_moves += 1;
                }
            } else if roll < 82 && !active_extras.is_empty() {
                // Delete an extra file
                let idx = rng.range(active_extras.len());
                let path = active_extras.remove(idx);
                if store.live_view().exists(&path) {
                    let mut tx = WorkspaceTransaction::new("user", "user", format!("Delete {path}"));
                    tx.ops.push(DocOp::Delete { path });
                    store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
                }
            } else if roll < 90 {
                // Undo or Redo (must NEVER truncate `store.beats()`!)
                let prev_beat_count = store.beats().len();
                if rng.range(2) == 0 {
                    let _ = store.undo();
                } else {
                    let _ = store.redo();
                }
                assert_eq!(
                    store.beats().len(),
                    prev_beat_count,
                    "seed={seed} step={step}: Undo/Redo must NEVER truncate append-only beats!"
                );
            } else {
                // Broken syntax beat (`render_ok: false`)
                let mut tx = WorkspaceTransaction::new("fs-watch", "external", "Partial syntax save");
                tx.ops.push(DocOp::PutText {
                    path: "pc/ui/broken.pc".to_string(),
                    content: "target html\npublic component {{{".to_string(),
                    media_type: None,
                    retention: None,
                });
                store.commit_tx(tx, BeatKind::Edit, false, None).unwrap();
            }
        }

        // INVARIANT 1: O(1) `tree_sha256` projection == byte-for-byte `replay_ops_to_beat` for EVERY beat!
        for beat in store.beats() {
            let projected = store
                .project_beat(&beat.id)
                .unwrap_or_else(|| panic!("seed={seed}: missing tree for beat {}", beat.id));
            let replayed = store
                .replay_ops_to_beat(&beat.id)
                .unwrap_or_else(|e| panic!("seed={seed}: replay failed for {}: {e}", beat.id));
            assert_eq!(
                projected.tree_snapshot(),
                &replayed,
                "seed={seed} beat={}: O(1) tree_sha256 MUST equal op-log replay byte-for-byte",
                beat.id
            );
            // Immutable source must never disappear
            assert!(
                projected.exists("sources/inspo.png"),
                "seed={seed}: immutable source vanished at beat {}",
                beat.id
            );
            total_beats_checked += 1;
        }

        // INVARIANT 2: Persistence round-trip (save_to_dir -> load_from_dir) is 100% lossless!
        if seed < 25 {
            let dir = temp_test_dir(&format!("persist-{seed}"));
            store.save_to_dir(&dir).expect("save_to_dir");
            let reloaded = GraphHistoryStore::load_from_dir(&dir).expect("load_from_dir");
            assert_eq!(reloaded.beats(), store.beats(), "seed={seed}: beats mismatch after reload");
            assert_eq!(reloaded.live_beat_id(), store.live_beat_id());
            assert_eq!(reloaded.live_tree_sha256(), store.live_tree_sha256());
            for beat in reloaded.beats() {
                let tv = reloaded.project_beat(&beat.id).unwrap();
                for (path, doc) in &tv.tree_snapshot().docs {
                    assert!(
                        reloaded.blob_store().get(&doc.sha256).is_some(),
                        "seed={seed}: missing blob for {path} after reload"
                    );
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }

        // INVARIANT 3: Aggressive compaction protects sacred bookmarks, comments, Initial, & Live HEAD
        let live_before = store.live_beat_id().to_string();
        let report = store.compact(4);
        assert!(store.get_beat("b-1").is_some(), "Initial beat must survive compaction");
        assert!(store.get_beat(&live_before).is_some(), "Live HEAD must survive compaction");
        for bid in &bookmarked_ids {
            assert!(
                store.get_beat(bid).is_some(),
                "seed={seed}: bookmarked beat {bid} was illegally compacted!"
            );
        }
        for bid in &commented_ids {
            assert!(
                store.get_beat(bid).is_some(),
                "seed={seed}: commented beat {bid} was illegally compacted!"
            );
        }
        // Every surviving beat must still resolve all of its trees & blobs with zero dangling hashes!
        for beat in store.beats() {
            let tv = store.project_beat(&beat.id).expect("surviving tree exists");
            for (path, doc) in &tv.tree_snapshot().docs {
                assert!(
                    store.blob_store().get(&doc.sha256).is_some(),
                    "seed={seed}: dangling blob {path} after compaction ({report:?})"
                );
            }
            for snap in &beat.surface_snaps {
                assert!(store.blob_store().get(&snap.png_sha256).is_some());
            }
        }
    }

    assert!(total_beats_checked > 1500, "checked {total_beats_checked} beats");
    assert!(total_moves > 100, "exercised {total_moves} file moves");
    println!(
        "[history_fuzz] parity+persist+compact OK: seeds={seeds}, beats_verified={total_beats_checked}, file_moves={total_moves}"
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 2 — Bidirectional HtmlPatch Tape & ActiveSourceMux Mathematical Exactness
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn fuzz_bidirectional_patch_tape_and_active_source_mux_exactness() {
    let seeds = fuzz_seeds(60);
    let steps_per_seed = 20usize;
    let mut forward_steps_verified = 0usize;
    let mut backward_steps_verified = 0usize;
    let mut mux_jumps_verified = 0usize;

    let headings = ["Craft Stories", "Ship Faster", "Visual Studio", "Live Canvas", "Zero Drift"];
    let ctas = ["Launch", "Start Free", "Buy Now", "Explore", "Open"];

    for seed in 0..seeds {
        let mut rng = Rng::new(seed.wrapping_add(10_000));
        let mut store = seed_base_project(&mut rng);
        let mut has_extra_imported = false;

        for step in 0..steps_per_seed {
            let choice = rng.range(5);
            let mut tx = WorkspaceTransaction::new("user", "user", format!("Step {step}"));
            match choice {
                0 => {
                    // Mutate theme tokens & mixins (affects CSSOM + `:root` tokens!)
                    tx.ops.push(DocOp::PutText {
                        path: "pc/tokens/theme.pc".to_string(),
                        content: gen_theme_pc(
                            &rng.hex_color(),
                            &rng.hex_color(),
                            "#ffffff",
                            (rng.range(20) + 4) as u32,
                            (rng.range(18) + 2) as u32,
                            true,
                            true,
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                1 => {
                    // Mutate imported `ActionButton` component (propagates into `HomePage` DOM/CSS!)
                    tx.ops.push(DocOp::PutText {
                        path: "pc/ui/button.pc".to_string(),
                        content: gen_button_pc(
                            "../tokens/theme.pc",
                            rng.range(2) == 0,
                            rng.range(2) == 0,
                            &rng.hex_color(),
                            rng.pick(&[400, 500, 600, 700]),
                            (rng.range(3) + 1) as u32,
                            false,
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                2 => {
                    // Toggle adding/removing a brand-new imported file `pc/ui/extra.pc`!
                    if !has_extra_imported {
                        tx.ops.push(DocOp::PutText {
                            path: "pc/ui/extra.pc".to_string(),
                            content: gen_extra_chip_pc(&rng.hex_color(), &format!("New {step}")),
                            media_type: None,
                            retention: None,
                        });
                        tx.ops.push(DocOp::PutText {
                            path: "pc/pages/home.pc".to_string(),
                            content: gen_home_pc(
                                "../tokens/theme.pc",
                                "../ui/button.pc",
                                Some(("../ui/extra.pc", "ex")),
                                rng.pick(&headings),
                                rng.pick(&ctas),
                                rng.range(4),
                                (rng.range(20) + 8) as u32,
                                800 + (rng.range(4) * 100) as u32,
                            ),
                            media_type: None,
                            retention: None,
                        });
                        has_extra_imported = true;
                    } else {
                        tx.ops.push(DocOp::PutText {
                            path: "pc/pages/home.pc".to_string(),
                            content: gen_home_pc(
                                "../tokens/theme.pc",
                                "../ui/button.pc",
                                None,
                                rng.pick(&headings),
                                rng.pick(&ctas),
                                rng.range(4),
                                (rng.range(20) + 8) as u32,
                                800 + (rng.range(4) * 100) as u32,
                            ),
                            media_type: None,
                            retention: None,
                        });
                        tx.ops.push(DocOp::Delete {
                            path: "pc/ui/extra.pc".to_string(),
                        });
                        has_extra_imported = false;
                    }
                }
                _ => {
                    // Mutate `home.pc` directly (children count, text, frame bounds, styles)
                    let imp = if has_extra_imported {
                        Some(("../ui/extra.pc", "ex"))
                    } else {
                        None
                    };
                    tx.ops.push(DocOp::PutText {
                        path: "pc/pages/home.pc".to_string(),
                        content: gen_home_pc(
                            "../tokens/theme.pc",
                            "../ui/button.pc",
                            imp,
                            rng.pick(&headings),
                            rng.pick(&ctas),
                            rng.range(5),
                            (rng.range(24) + 4) as u32,
                            720 + (rng.range(5) * 80) as u32,
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
            }
            store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
        }

        // Build bidirectional PatchTape across ALL beats
        let beat_ids: Vec<String> = store.beats().iter().map(|b| b.id.clone()).collect();
        let mut cache = HtmlCompileCache::new();
        let tape = build_patch_tape(&store, &mut cache, "pages/home.pc", &beat_ids)
            .expect("build_patch_tape");

        // Fresh reference states for every beat
        let fresh_states: Vec<PatchedHtmlState> = beat_ids
            .iter()
            .map(|bid| {
                let beat = store.get_beat(bid).unwrap();
                let view = store.project_beat(bid).unwrap();
                let out = cache
                    .compile_tree(&view, &beat.tree_sha256, "pages/home.pc")
                    .expect("fresh compile");
                PatchedHtmlState::from_output(&out)
            })
            .collect();

        // 1. FORWARD TAPE REPLAY (Beat 0 -> Beat N): EVERY SINGLE STEP MUST MATCH FRESH COMPILE!
        let mut dom = PatchedHtmlState::from_output(tape.initial_output.as_ref().unwrap());
        assert_eq!(dom, fresh_states[0], "seed={seed}: initial state parity");
        for (i, step) in tape.steps.iter().enumerate() {
            match step {
                PatchTapeStep::Incremental { fwd, .. } => {
                    dom.apply_patches(fwd)
                        .unwrap_or_else(|e| panic!("seed={seed} fwd step {i}: {e}"));
                }
                PatchTapeStep::Snapshot { to_output, .. } => {
                    dom = PatchedHtmlState::from_output(to_output.as_ref().unwrap());
                }
            }
            assert_eq!(
                dom,
                fresh_states[i + 1],
                "seed={seed}: forward tape diverged at beat index {}",
                i + 1
            );
            forward_steps_verified += 1;
        }

        // 2. BACKWARD TAPE REPLAY (Beat N -> Beat 0): EVERY SINGLE REVERSE STEP MUST MATCH FRESH!
        for (i, step) in tape.steps.iter().enumerate().rev() {
            match step {
                PatchTapeStep::Incremental { rev, .. } => {
                    dom.apply_patches(rev)
                        .unwrap_or_else(|e| panic!("seed={seed} rev step {i}: {e}"));
                }
                PatchTapeStep::Snapshot { from_output, .. } => {
                    dom = PatchedHtmlState::from_output(from_output.as_ref().unwrap());
                }
            }
            assert_eq!(
                dom,
                fresh_states[i],
                "seed={seed}: backward tape diverged at beat index {i}"
            );
            backward_steps_verified += 1;
        }

        // 3. UNIVERSAL MUX TORTURE: random Draft jumps + background Live commits + Committed swap-back!
        let live_tree_before = store.live_tree_sha256().to_string();
        let mut html_adapter = HtmlTargetAdapter::new();
        let mut mux =
            UniversalMux::attach_live("viewer-fuzz", &store, &mut html_adapter, "pages/home.pc")
                .unwrap();
        let mut mux_dom = mux.displayed_state.dom.clone();

        for jump in 0..25 {
            if jump == 12 {
                // Simulate an external agent advancing `Committed` while user is viewing a Draft!
                let draft_before_bg = mux_dom.clone();
                let mut bg_tx = WorkspaceTransaction::new("Claude", "ai", "Background agent edit");
                bg_tx.ops.push(DocOp::PutText {
                    path: "pc/tokens/theme.pc".to_string(),
                    content: gen_theme_pc("#22c55e", "#09090b", "#fafafa", 18, 12, true, true),
                    media_type: None,
                    retention: None,
                });
                store.commit_tx(bg_tx, BeatKind::AiTurn, true, None).unwrap();
                let maybe_patches = mux.on_live_advanced(&store, &mut html_adapter).unwrap();
                if matches!(mux.source, ActiveGraphSource::Draft { .. }) {
                    assert!(
                        maybe_patches.is_none(),
                        "Background live edit must NEVER yank Draft playhead!"
                    );
                    assert!(mux.live_updates_behind >= 1);
                    assert_eq!(mux_dom, draft_before_bg);
                } else if let Some(p) = maybe_patches {
                    mux_dom.apply_patches(&p.html_patches).unwrap();
                }
                continue;
            }

            if rng.range(4) == 0 {
                // Swap back to Committed (Blink-Compare / Exit)
                let patch = mux.switch_to_committed(&store, &mut html_adapter).unwrap();
                mux_dom.apply_patches(&patch.html_patches).unwrap();
                let expected = PatchedHtmlState::from_output(
                    &cache
                        .compile_tree(&store.live_view(), store.live_tree_sha256(), "pages/home.pc")
                        .unwrap(),
                );
                assert_eq!(mux_dom, expected, "seed={seed}: Committed swap-back diverged!");
                assert_eq!(mux.live_updates_behind, 0);
            } else {
                // Random jump to ANY historical beat `T`
                let target_idx = rng.range(beat_ids.len());
                let target_bid = &beat_ids[target_idx];
                let patch = mux.switch_to_draft(&store, &mut html_adapter, target_bid).unwrap();
                mux_dom.apply_patches(&patch.html_patches).unwrap();
                assert_eq!(
                    mux_dom, fresh_states[target_idx],
                    "seed={seed}: Mux jump to {target_bid} diverged!"
                );
                // Before background edit at jump==12, Committed MUST remain 100% untouched!
                if jump < 12 {
                    assert_eq!(
                        store.live_tree_sha256(),
                        live_tree_before,
                        "Scrubbing Draft mutated Committed!"
                    );
                }
            }
            mux_jumps_verified += 1;
        }
    }

    println!(
        "[history_fuzz] patch_tape+mux OK: seeds={seeds}, fwd={forward_steps_verified}, rev={backward_steps_verified}, mux_jumps={mux_jumps_verified}"
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 3 — Element Time Machine + Detach / Fork / Upstream Isolation Fuzzer
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn fuzz_element_time_machine_detach_fork_and_upstream_isolation() {
    let seeds = fuzz_seeds(40);
    let schemas = TargetSchemaRegistry::default();
    let mut detach_verified = 0usize;
    let mut fork_verified = 0usize;
    let mut upstream_verified = 0usize;

    for seed in 0..seeds {
        let mut rng = Rng::new(seed.wrapping_add(99_000));
        let mut store = seed_base_project(&mut rng);

        // Beat #2: Distinct warm button look (uses `th.accent` + `th.pillSurface` + loading variant!)
        let warm_color = rng.hex_color();
        let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Warm amber button pass");
        tx2.ops.push(DocOp::PutText {
            path: "pc/tokens/theme.pc".to_string(),
            content: gen_theme_pc(&warm_color, "#111218", "#f8fafc", 14, 20, true, true),
            media_type: None,
            retention: None,
        });
        tx2.ops.push(DocOp::PutText {
            path: "pc/ui/button.pc".to_string(),
            content: gen_button_pc("../tokens/theme.pc", true, true, "#f59e0b", 700, 2, true),
            media_type: None,
            retention: None,
        });
        let warm_beat_id = store
            .commit_tx(tx2, BeatKind::AiTurn, true, None)
            .unwrap()
            .beat_id
            .unwrap();

        // Beat #3: Unrelated edit ONLY to `settings.pc` (must be filtered OUT of HomePage button timeline!)
        let mut tx3 = WorkspaceTransaction::new("user", "user", "Settings title tweak");
        tx3.ops.push(DocOp::PutText {
            path: "pc/pages/settings.pc".to_string(),
            content: gen_settings_pc("../tokens/theme.pc", "../ui/button.pc", "Account Settings"),
            media_type: None,
            retention: None,
        });
        let settings_only_beat = store
            .commit_tx(tx3, BeatKind::Edit, true, None)
            .unwrap()
            .beat_id
            .unwrap();

        // Beat #4 (HEAD): Delete `th.accent` AND `th.pillSurface` from theme.pc, rewrite Button blue,
        // and update HomePage CTA text to "Start Free Trial"!
        let mut tx4 = WorkspaceTransaction::new("Claude", "ai", "Blue redesign (deleted accent & pillSurface)");
        tx4.ops.push(DocOp::PutText {
            path: "pc/tokens/theme.pc".to_string(),
            content: gen_theme_pc("#000000", "#020617", "#e2e8f0", 8, 4, false, false),
            media_type: None,
            retention: None,
        });
        tx4.ops.push(DocOp::PutText {
            path: "pc/ui/button.pc".to_string(),
            content: gen_button_pc("../tokens/theme.pc", false, false, "#2563eb", 500, 1, false),
            media_type: None,
            retention: None,
        });
        tx4.ops.push(DocOp::PutText {
            path: "pc/pages/home.pc".to_string(),
            content: gen_home_pc(
                "../tokens/theme.pc",
                "../ui/button.pc",
                None,
                "Welcome v2",
                "Start Free Trial",
                2,
                20,
                1024,
            ),
            media_type: None,
            retention: None,
        });
        store.commit_tx(tx4, BeatKind::AiTurn, true, None).unwrap();

        // Resolve `primaryCta` element ID inside HEAD's `pages/home.pc`
        let head_graph = load_workspace_pc_graph(&store.live_view(), "pages/home.pc").unwrap();
        let home_doc = head_graph.documents.get("pages/home.pc").unwrap();
        let primary_cta_id = find_named_el_id(home_doc, "primaryCta").expect("primaryCta id");

        // 1. Element Timeline Filter must EXCLUDE `settings_only_beat` and INCLUDE `warm_beat_id`!
        let timeline = filter_beats_for_element(&store, "pages/home.pc", &primary_cta_id).unwrap();
        assert!(
            timeline.iter().any(|b| b.beat_id == warm_beat_id),
            "seed={seed}: warm_beat_id must appear in primaryCta timeline"
        );
        assert!(
            !timeline.iter().any(|b| b.beat_id == settings_only_beat),
            "seed={seed}: unrelated settings.pc edit leaked into primaryCta timeline!"
        );

        // 2. In-Context Element Time Machine Mux patches cleanly onto Live DOM with 0 Live mutation!
        let mut html_adapter = HtmlTargetAdapter::new();
        let mut mux =
            UniversalMux::attach_live("viewer-tm", &store, &mut html_adapter, "pages/home.pc")
                .unwrap();
        let mut dom = mux.displayed_state.dom.clone();
        let head_sha_before = store.live_tree_sha256().to_string();
        let splice_patch = mux
            .switch_to_element_time_machine(
                &store,
                &mut html_adapter,
                &warm_beat_id,
                "pages/home.pc",
                &primary_cta_id,
            )
            .expect("element time machine splice");
        dom.apply_patches(&splice_patch.html_patches)
            .expect("apply splice patches");
        assert_eq!(store.live_tree_sha256(), head_sha_before, "Time machine mutated HEAD!");
        let back_patch = mux.switch_to_committed(&store, &mut html_adapter).unwrap();
        dom.apply_patches(&back_patch.html_patches).unwrap();

        // Snapshot untouched files in HEAD for zero-spidering assertions
        let head_settings_before = store.live_view().read_text("pc/pages/settings.pc").unwrap();
        let head_button_before = store.live_view().read_text("pc/ui/button.pc").unwrap();
        let head_theme_before = store.live_view().read_text("pc/tokens/theme.pc").unwrap();

        // 3. STRATEGY B — DETACH (Zero Spidering + Selective Inlining + Preserve HEAD Props + 1x Undo!)
        let mut store_detach = store.clone();
        let prep_detach = prepare_commit(
            &store_detach,
            &warm_beat_id,
            &CommitScope::Element {
                file: "pages/home.pc".to_string(),
                element_id: primary_cta_id.clone(),
                strategy: GraftStrategy::Detach {
                    preserve_head_props: true,
                },
            },
        )
        .expect("prepare detach");

        assert_eq!(
            prep_detach.compatibility,
            CommitCompatibility::Clean,
            "seed={seed}: Detach must be Clean even when warm beat's token/mixin were deleted! diags={:?}",
            prep_detach.diagnostics
        );
        assert_eq!(prep_detach.affected_files, vec!["pages/home.pc"]);
        assert!(
            prep_detach
                .warnings
                .iter()
                .any(|w| w.code == "graft.detach_programmatic_variants"),
            "Detach should honestly warn about programmatic `loading` variant"
        );

        let beats_before_commit = store_detach.beats().len();
        apply_prepared_commit(&mut store_detach, prep_detach, "user", "Detach warm button")
            .expect("apply detach");
        assert_eq!(store_detach.beats().len(), beats_before_commit + 1);

        // ZERO SPIDERING: every other file is 100% BYTE-IDENTICAL!
        assert_eq!(store_detach.live_view().read_text("pc/pages/settings.pc").unwrap(), head_settings_before);
        assert_eq!(store_detach.live_view().read_text("pc/ui/button.pc").unwrap(), head_button_before);
        assert_eq!(store_detach.live_view().read_text("pc/tokens/theme.pc").unwrap(), head_theme_before);

        // Resulting `pages/home.pc` preserved HEAD's `"Start Free Trial"` copy AND inlined warm_color!
        let next_home = store_detach.live_view().read_text("pc/pages/home.pc").unwrap();
        assert!(next_home.contains("Start Free Trial"), "HEAD copy lost on Detach:\n{next_home}");
        assert!(next_home.contains(&warm_color), "Warm color not preserved on Detach:\n{next_home}");
        // Full workspace validates with 0 errors!
        let g_after = load_workspace_pc_graph(&store_detach.live_view(), "pages/home.pc").unwrap();
        let errs: Vec<_> = validate_graph(&g_after, &schemas)
            .into_iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error)
            .collect();
        assert!(errs.is_empty(), "seed={seed}: validation errors after Detach: {errs:?}");

        // 1x Undo restores HEAD byte-identically WITHOUT losing history!
        store_detach.undo().expect("undo detach");
        assert_eq!(store_detach.live_tree_sha256(), head_sha_before);
        assert_eq!(store_detach.beats().len(), beats_before_commit + 1);
        detach_verified += 1;

        // 4. STRATEGY C — FORK (Zero Spidering + Preserves Programmatic `loading` Variant!)
        let mut store_fork = store.clone();
        let prep_fork = prepare_commit(
            &store_fork,
            &warm_beat_id,
            &CommitScope::Element {
                file: "pages/home.pc".to_string(),
                element_id: primary_cta_id.clone(),
                strategy: GraftStrategy::Fork {
                    component_name: Some("ActionButtonWarm".to_string()),
                },
            },
        )
        .expect("prepare fork");
        assert_eq!(
            prep_fork.compatibility,
            CommitCompatibility::Clean,
            "seed={seed}: Fork must be Clean! diags={:?}",
            prep_fork.diagnostics
        );
        apply_prepared_commit(&mut store_fork, prep_fork, "user", "Fork warm button").unwrap();
        assert_eq!(store_fork.live_view().read_text("pc/pages/settings.pc").unwrap(), head_settings_before);
        assert_eq!(store_fork.live_view().read_text("pc/ui/button.pc").unwrap(), head_button_before);
        let forked_home = store_fork.live_view().read_text("pc/pages/home.pc").unwrap();
        assert!(forked_home.contains("component ActionButtonWarm"), "Missing forked component:\n{forked_home}");
        assert!(forked_home.contains("variant loading"), "Fork must preserve programmatic variant:\n{forked_home}");
        assert!(forked_home.contains("Start Free Trial"), "Fork must preserve HEAD instance label:\n{forked_home}");
        fork_verified += 1;

        // 5. STRATEGY A — UPSTREAM (Accurately Reports FULL Spidering Blast Radius BEFORE Commit!)
        let prep_up = prepare_commit(
            &store,
            &warm_beat_id,
            &CommitScope::Element {
                file: "pages/home.pc".to_string(),
                element_id: primary_cta_id,
                strategy: GraftStrategy::Upstream {
                    include_shared_tokens: false,
                },
            },
        )
        .expect("prepare upstream");
        assert!(
            prep_up.affected_files.contains(&"pages/home.pc".to_string())
                && prep_up.affected_files.contains(&"pages/settings.pc".to_string()),
            "seed={seed}: Upstream blast radius must report BOTH home.pc and settings.pc! got {:?}",
            prep_up.affected_files
        );
        // Live store MUST still be completely untouched by prepare_commit!
        assert_eq!(store.live_tree_sha256(), head_sha_before);
        upstream_verified += 1;
    }

    println!(
        "[history_fuzz] element_time_machine+graft OK: seeds={seeds}, detach={detach_verified}, fork={fork_verified}, upstream={upstream_verified}"
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 4 — Move/Rename Lineage + View Dependency Closure + Concurrent Merge
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn move_lineage_dependency_closure_and_concurrent_merge_safety() {
    let mut rng = Rng::new(42);
    let mut store = seed_base_project(&mut rng);

    // Beat #2: Add `GlowCard.pc` and import it from `pc/pages/home.pc`
    let mut tx2 = WorkspaceTransaction::new("Claude", "ai", "Add GlowCard");
    tx2.ops.push(DocOp::PutText {
        path: "pc/ui/glow_card.pc".to_string(),
        content: gen_extra_chip_pc("#f59e0b", "Warm Glow"),
        media_type: None,
        retention: None,
    });
    tx2.ops.push(DocOp::PutText {
        path: "pc/pages/home.pc".to_string(),
        content: gen_home_pc(
            "../tokens/theme.pc",
            "../ui/button.pc",
            Some(("../ui/glow_card.pc", "glow")),
            "Glow Hero",
            "Launch",
            1,
            16,
            960,
        ),
        media_type: None,
        retention: None,
    });
    let glow_beat = store
        .commit_tx(tx2, BeatKind::AiTurn, true, None)
        .unwrap()
        .beat_id
        .unwrap();

    // Beat #3: Move `pc/pages/home.pc` -> `pc/pages/landing.pc`
    let mut tx3 = WorkspaceTransaction::new("user", "user", "Rename home -> landing");
    tx3.ops.push(DocOp::Move {
        from: "pc/pages/home.pc".to_string(),
        to: "pc/pages/landing.pc".to_string(),
    });
    store.commit_tx(tx3, BeatKind::Edit, true, None).unwrap();

    // Beat #4: Remove GlowCard.pc and remove its import from landing.pc
    let mut tx4 = WorkspaceTransaction::new("user", "user", "Drop GlowCard");
    tx4.ops.push(DocOp::PutText {
        path: "pc/pages/landing.pc".to_string(),
        content: gen_home_pc(
            "../tokens/theme.pc",
            "../ui/button.pc",
            None,
            "Plain Landing",
            "Launch",
            1,
            16,
            960,
        ),
        media_type: None,
        retention: None,
    });
    tx4.ops.push(DocOp::Delete {
        path: "pc/ui/glow_card.pc".to_string(),
    });
    store.commit_tx(tx4, BeatKind::Edit, true, None).unwrap();

    // Verify bidirectional Move lineage tracking!
    assert_eq!(
        store.trace_path_lineage(store.live_beat_id(), &glow_beat, "pc/pages/landing.pc"),
        "pc/pages/home.pc"
    );
    assert_eq!(
        store.trace_path_lineage(&glow_beat, store.live_beat_id(), "pc/pages/home.pc"),
        "pc/pages/landing.pc"
    );

    // Prepare View Commit WITHOUT dependencies -> MUST flag `NeedsDependencies` with `pc/ui/glow_card.pc`!
    let prep_missing = prepare_commit(
        &store,
        &glow_beat,
        &CommitScope::View {
            path: "pc/pages/landing.pc".to_string(),
            include_dependencies: false,
        },
    )
    .expect("prepare view without deps");
    assert_eq!(prep_missing.compatibility, CommitCompatibility::NeedsDependencies);
    assert_eq!(prep_missing.missing_dependency_paths, vec!["pc/ui/glow_card.pc"]);

    // Prepare View Commit WITH dependencies -> MUST be `Clean`!
    let prep_with_deps = prepare_commit(
        &store,
        &glow_beat,
        &CommitScope::View {
            path: "pc/pages/landing.pc".to_string(),
            include_dependencies: true,
        },
    )
    .expect("prepare view with deps");
    assert_eq!(prep_with_deps.compatibility, CommitCompatibility::Clean);

    // Disjoint concurrent edit on `pc/pages/settings.pc` while user reviews Prepare Commit -> MUST commute cleanly!
    let mut disjoint_tx = WorkspaceTransaction::new("Codex", "ai", "Disjoint settings update");
    disjoint_tx.ops.push(DocOp::PutText {
        path: "pc/pages/settings.pc".to_string(),
        content: gen_settings_pc("../tokens/theme.pc", "../ui/button.pc", "Concurrent Settings"),
        media_type: None,
        retention: None,
    });
    store.commit_tx(disjoint_tx, BeatKind::AiTurn, true, None).unwrap();

    // Clone before applying so we can test overlapping conflict too
    let mut store_conflict = store.clone();
    apply_prepared_commit(&mut store, prep_with_deps.clone(), "user", "Restore landing + glow_card")
        .expect("disjoint concurrent edit must commute cleanly");
    assert!(store.live_view().exists("pc/ui/glow_card.pc"));
    assert!(store
        .live_view()
        .read_text("pc/pages/settings.pc")
        .unwrap()
        .contains("Concurrent Settings"));

    // Overlapping concurrent edit on `pc/pages/landing.pc` -> MUST reject cleanly (never clobber!)
    let mut overlap_tx = WorkspaceTransaction::new("Claude", "ai", "Overlapping landing edit");
    overlap_tx.ops.push(DocOp::PutText {
        path: "pc/pages/landing.pc".to_string(),
        content: gen_home_pc(
            "../tokens/theme.pc",
            "../ui/button.pc",
            None,
            "Claude Live Edit",
            "Go",
            1,
            12,
            960,
        ),
        media_type: None,
        retention: None,
    });
    store_conflict
        .commit_tx(overlap_tx, BeatKind::AiTurn, true, None)
        .unwrap();
    let err = apply_prepared_commit(&mut store_conflict, prep_with_deps, "user", "Should conflict")
        .expect_err("overlapping concurrent edit must be rejected cleanly");
    assert!(err.contains("Conflict"), "unexpected error: {err}");
}

// ═════════════════════════════════════════════════════════════════════════════
// TEST 5 — Real Latency Benchmarks (100-Beat History Scrub & Prepare Commit)
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn benchmark_100_beat_history_seek_patch_tape_and_prepare_commit() {
    let mut rng = Rng::new(2026);
    let mut store = seed_base_project(&mut rng);

    for step in 0..100 {
        let mut tx = WorkspaceTransaction::new("user", "user", format!("Iteration {step}"));
        if step % 2 == 0 {
            tx.ops.push(DocOp::PutText {
                path: "pc/tokens/theme.pc".to_string(),
                content: gen_theme_pc(&rng.hex_color(), "#111218", "#f8fafc", 10 + (step % 12), 8, true, true),
                media_type: None,
                retention: None,
            });
        } else {
            tx.ops.push(DocOp::PutText {
                path: "pc/pages/home.pc".to_string(),
                content: gen_home_pc(
                    "../tokens/theme.pc",
                    "../ui/button.pc",
                    None,
                    &format!("Iteration {step}"),
                    &format!("CTA {step}"),
                    (step % 4) as usize,
                    12 + (step % 16),
                    960,
                ),
                media_type: None,
                retention: None,
            });
        }
        store.commit_tx(tx, BeatKind::Edit, true, None).unwrap();
    }

    let beat_ids: Vec<String> = store.beats().iter().map(|b| b.id.clone()).collect();
    assert_eq!(beat_ids.len(), 101);

    // 1. 1,000x O(1) project_beat seeks
    let t0 = Instant::now();
    for i in 0..1000 {
        let bid = &beat_ids[i % beat_ids.len()];
        let v = store.project_beat(bid).unwrap();
        std::hint::black_box(v.tree_snapshot().docs.len());
    }
    let seek_us = t0.elapsed().as_secs_f64() * 1_000_000.0 / 1000.0;

    // 2. Cold 100-beat PatchTape build vs Warm cached rebuild
    let mut cache = HtmlCompileCache::new();
    let t_cold = Instant::now();
    let tape = build_patch_tape(&store, &mut cache, "pages/home.pc", &beat_ids).unwrap();
    let cold_ms = t_cold.elapsed().as_secs_f64() * 1_000.0;

    let t_warm = Instant::now();
    let _tape2 = build_patch_tape(&store, &mut cache, "pages/home.pc", &beat_ids).unwrap();
    let warm_ms = t_warm.elapsed().as_secs_f64() * 1_000.0;

    // 3. 100-beat forward + 100-beat backward client-local patch replay (200 scrubs!)
    let mut dom = PatchedHtmlState::from_output(tape.initial_output.as_ref().unwrap());
    let t_replay = Instant::now();
    for step in &tape.steps {
        if let PatchTapeStep::Incremental { fwd, .. } = step {
            dom.apply_patches(fwd).unwrap();
        }
    }
    for step in tape.steps.iter().rev() {
        if let PatchTapeStep::Incremental { rev, .. } = step {
            dom.apply_patches(rev).unwrap();
        }
    }
    let replay_us_per_beat = t_replay.elapsed().as_secs_f64() * 1_000_000.0 / 200.0;

    // 4. Prepare Commit (Detach) latency
    let head_graph = load_workspace_pc_graph(&store.live_view(), "pages/home.pc").unwrap();
    let cta_id = find_named_el_id(head_graph.documents.get("pages/home.pc").unwrap(), "primaryCta").unwrap();
    let t_prep = Instant::now();
    let prep = prepare_commit(
        &store,
        &beat_ids[20],
        &CommitScope::Element {
            file: "pages/home.pc".to_string(),
            element_id: cta_id,
            strategy: GraftStrategy::Detach {
                preserve_head_props: true,
            },
        },
    )
    .unwrap();
    let prep_ms = t_prep.elapsed().as_secs_f64() * 1_000.0;
    assert_eq!(prep.compatibility, CommitCompatibility::Clean);

    println!(
        "[history_bench] 100-beat project:\n  • O(1) project_beat seek:       {seek_us:.2} µs/seek\n  • 100-beat PatchTape (cold):    {cold_ms:.2} ms ({:.2} ms/beat)\n  • 100-beat PatchTape (warm):    {warm_ms:.2} ms ({:.2} ms/beat, cache hits={})\n  • Client-local patch replay:    {replay_us_per_beat:.2} µs/beat (200 fwd+rev steps)\n  • Prepare Commit (Detach):      {prep_ms:.2} ms",
        cold_ms / 100.0,
        warm_ms / 100.0,
        cache.compile_hits
    );

    // Generous debug-safe upper bounds to catch catastrophic regressions
    assert!(seek_us < 500.0, "O(1) seek too slow: {seek_us:.2} µs");
    assert!(replay_us_per_beat < 5_000.0, "Patch replay too slow: {replay_us_per_beat:.2} µs");
}

fn find_named_el_id(doc: &paperclip::Document, name: &str) -> Option<String> {
    fn walk(el: &paperclip::ElementNode, name: &str) -> Option<String> {
        if el.name.as_deref() == Some(name) {
            return Some(el.id.clone());
        }
        for ch in &el.children {
            if let paperclip::ChildNode::Element(c) = ch {
                if let Some(id) = walk(c, name) {
                    return Some(id);
                }
            }
        }
        None
    }
    doc.components
        .iter()
        .filter_map(|c| c.render.as_ref())
        .find_map(|r| walk(r, name))
}
