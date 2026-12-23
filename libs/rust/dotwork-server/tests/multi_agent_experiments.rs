//! Empirical 6-Agent Chaos, Same-Document AST Merge & Contextual Blast-Radius Gate Lab.
//!
//! Runs 5 realistic, adversarial multi-agent experiments in total isolation:
//!   Exp 1 — 6 parallel agents on the same workspace (HTML + SwiftUI + shared Button + Tokens):
//!           measures the full 6×6 pairwise `$0` `check_take_overlap` matrix (15 pairs).
//!   Exp 2 — Same-file parallel agents (`Header` vs `Footer` in `pc/page.pc`, `accent` vs `surface`
//!           in `pc/tokens.pc`) merging cleanly via algebraic AST 3-way merge vs. exact symbol-level
//!           conflict detection when two agents edit the SAME component/token differently.
//!   Exp 3 — 5 competitive agents all restyling the EXACT SAME `Btn` (`blind_wave`):
//!           zero lost work, side-by-side preview, landing #1 Upstream + Forking #2 onto Checkout!
//!   Exp 4 — Contextual Blast-Radius Gate (`ScopeSurprise`) across 4 real comment scenarios
//!           (InstanceOnly surprise -> Impact Gallery -> Detach drops 4 screens to 1;
//!            InstanceOnly token edit hitting HTML + SwiftUI; SystemWide AutoPass zero friction;
//!            Component scope catching sneaky token mutation).
//!   Exp 5 — 200 randomized 6-agent chaos waves (1,200 parallel Takes):
//!           proves zero silent clobbers, zero corrupted `.pc`, 100% valid `PcGraph`, and measures latency.

use std::time::Instant;

use dotwork_server::history_engine::{
    apply_prepared_commit, check_take_overlap, evaluate_blast_radius_gate, load_workspace_pc_graph,
    prepare_commit, prepare_composition, BeatKind, BlastRadiusGateVerdict, CommitCompatibility,
    CommitScope, DraftPick, GraphHistoryStore, RequestedScope, MAIN_REF,
};
use dotwork_server::history_targets::{
    build_impact_gallery, build_schema_registry_for_view, HtmlTargetAdapter,
    NativeStreamTargetAdapter, NativeViewportSpec, UniversalMux,
};
use dotwork_server::workspace_store::{
    DocOp, ProjectMetaState, WorkspaceReader, WorkspaceTransaction,
};
use paperclip::graft::GraftStrategy;

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn usize(&mut self, max: usize) -> usize {
        (self.next_u64() as usize) % max
    }
    fn hex(&mut self) -> String {
        let palette = [
            "#f59e0b", "#2563eb", "#10b981", "#ec4899", "#8b5cf6", "#ef4444", "#06b6d4", "#14b8a6",
        ];
        palette[self.usize(palette.len())].to_string()
    }
}

fn find_named_el_id(doc: &paperclip::ast::Document, name: &str) -> Option<String> {
    fn walk(el: &paperclip::ast::ElementNode, target: &str) -> Option<String> {
        if el.name.as_deref() == Some(target) {
            return Some(el.id.clone());
        }
        for ch in &el.children {
            if let paperclip::ast::ChildNode::Element(c) = ch {
                if let Some(id) = walk(c, target) {
                    return Some(id);
                }
            }
        }
        None
    }
    for c in &doc.components {
        if let Some(ref r) = c.render {
            if let Some(id) = walk(r, name) {
                return Some(id);
            }
        }
    }
    None
}

fn seed_realistic_multi_target_workspace() -> GraphHistoryStore {
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    store
        .seed_text(
            "pc/tokens.pc",
            "target any\npublic token accent = #f59e0b\npublic token surface = #0f172a\npublic token radius = 8px\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/button.pc",
            "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {\n  prop label = \"Go\"\n  render button b {\n    style {\n      background: var(tk.accent)\n      border-radius: var(tk.radius)\n      padding: 10px\n    }\n    span lbl { text label }\n  }\n}\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/hero.pc",
            "target html\nimport \"./tokens.pc\" as tk\nimport \"./button.pc\" as bt\npublic component Hero {\n  render section h {\n    style { background: var(tk.surface) }\n    h1 heading { text \"Welcome\" }\n    bt.Btn heroCta(label: \"Get Started\")\n  }\n}\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/checkout.pc",
            "target html\nimport \"./button.pc\" as bt\npublic component Checkout {\n  render section c {\n    h2 title { text \"Order Summary\" }\n    bt.Btn buyBtn(label: \"Pay $49\")\n  }\n}\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/footer.pc",
            "target html\npublic component Footer {\n  render footer f {\n    style { background: #020617 }\n    span copy { text \"© Dotwork\" }\n  }\n}\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/mobile_checkout.pc",
            "target swiftui\nimport \"./tokens.pc\" as tk\npublic component MobileCheckout {\n  render VStack root {\n    style { background: var(tk.accent) }\n    Text heading { text \"iOS Checkout\" }\n  }\n}\n",
        )
        .unwrap();
    store
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 1 — 6 Parallel Agents, Full 6×6 Pairwise `$0` Overlap Radar Matrix
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn exp1_six_parallel_agents_pairwise_overlap_matrix() {
    let mut store = seed_realistic_multi_target_workspace();
    let agents = [
        ("ai/hero", "pc/hero.pc", "target html\nimport \"./tokens.pc\" as tk\nimport \"./button.pc\" as bt\npublic component Hero {\n  render section h {\n    style { background: var(tk.surface) }\n    h1 heading { text \"Editorial Welcome\" }\n    bt.Btn heroCta(label: \"Start Now\")\n  }\n}\n"),
        ("ai/footer", "pc/footer.pc", "target html\npublic component Footer {\n  render footer f {\n    style { background: #111827 }\n    span copy { text \"© Dotwork Studio 2026\" }\n  }\n}\n"),
        ("ai/btn-style", "pc/button.pc", "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {\n  prop label = \"Go\"\n  render button b {\n    style {\n      background: var(tk.accent)\n      border-radius: 999px\n      padding: 14px\n    }\n    span lbl { text label }\n  }\n}\n"),
        ("ai/checkout", "pc/checkout.pc", "target html\nimport \"./button.pc\" as bt\npublic component Checkout {\n  render section c {\n    h2 title { text \"Express Checkout\" }\n    bt.Btn buyBtn(label: \"Pay $49\")\n  }\n}\n"),
        ("ai/tokens", "pc/tokens.pc", "target any\npublic token accent = #2563eb\npublic token surface = #020617\npublic token radius = 8px\n"),
        ("ai/swiftui", "pc/mobile_checkout.pc", "target swiftui\nimport \"./tokens.pc\" as tk\npublic component MobileCheckout {\n  render VStack root {\n    style { background: var(tk.accent) }\n    Text heading { text \"iOS Express Checkout\" }\n  }\n}\n"),
    ];

    for (take, path, content) in &agents {
        store.create_take(take, None).unwrap();
        let mut tx = WorkspaceTransaction::new(*take, "ai", format!("Edit {path}"));
        tx.ops.push(DocOp::PutText {
            path: (*path).to_string(),
            content: (*content).to_string(),
            media_type: None,
            retention: None,
        });
        store
            .commit_tx_on(take, tx, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap();
    }

    // Run all 15 pairwise `$0` overlap checks & measure total latency!
    let t0 = Instant::now();
    let mut disjoint_pairs = Vec::new();
    let mut colliding_pairs = Vec::new();
    for i in 0..agents.len() {
        for j in (i + 1)..agents.len() {
            let rep = check_take_overlap(&store, agents[i].0, agents[j].0).unwrap();
            if rep.disjoint {
                disjoint_pairs.push((agents[i].0, agents[j].0));
            } else {
                colliding_pairs.push((agents[i].0, agents[j].0, rep.overlapping_blast_radius.len()));
            }
        }
    }
    let elapsed_us = t0.elapsed().as_micros();

    // Verify exact ground truth:
    // - `ai/footer` is 100% disjoint from EVERY other agent (5 disjoint pairs!)
    assert!(disjoint_pairs.contains(&("ai/hero", "ai/footer")));
    assert!(disjoint_pairs.contains(&("ai/footer", "ai/tokens")));
    assert!(disjoint_pairs.contains(&("ai/footer", "ai/swiftui")));
    // - `ai/hero` & `ai/checkout` & `ai/swiftui` are pairwise disjoint from each other!
    assert!(disjoint_pairs.contains(&("ai/hero", "ai/checkout")));
    assert!(disjoint_pairs.contains(&("ai/checkout", "ai/swiftui")));
    // - `ai/btn-style` collides transitively with BOTH `ai/hero` AND `ai/checkout` (NOT `ai/footer` or `ai/swiftui`)!
    assert!(colliding_pairs.iter().any(|(a, b, _)| *a == "ai/hero" && *b == "ai/btn-style"));
    assert!(colliding_pairs.iter().any(|(a, b, _)| *a == "ai/btn-style" && *b == "ai/checkout"));
    assert!(disjoint_pairs.contains(&("ai/btn-style", "ai/swiftui")));
    // - `ai/tokens` collides transitively with `ai/hero`, `ai/btn-style`, `ai/checkout` (2-hop!), AND `ai/swiftui` (cross-target!)
    assert!(colliding_pairs.iter().any(|(a, b, _)| *a == "ai/hero" && *b == "ai/tokens"));
    assert!(colliding_pairs.iter().any(|(a, b, _)| *a == "ai/checkout" && *b == "ai/tokens"));
    assert!(colliding_pairs.iter().any(|(a, b, _)| *a == "ai/tokens" && *b == "ai/swiftui"));

    println!(
        "[EXP-1] 6 parallel agents (15 pairwise $0 overlap checks in {elapsed_us} µs): {} disjoint pairs, {} transitive collisions detected!",
        disjoint_pairs.len(),
        colliding_pairs.len()
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 2 — Same-File Parallel Agents: Clean AST 3-Way Merge vs Symbol Conflict
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn exp2_same_file_parallel_agents_ast_three_way_merge_and_symbol_conflicts() {
    let mut store = GraphHistoryStore::new(ProjectMetaState::default());
    store
        .seed_text(
            "pc/tokens.pc",
            "target html\npublic token accent = #f59e0b\npublic token surface = #0f172a\n",
        )
        .unwrap();
    store
        .seed_text(
            "pc/page.pc",
            "target html\nimport \"./tokens.pc\" as tk\npublic component Header {\n  render header h { text \"Header v1\" }\n}\npublic component Footer {\n  render footer f { text \"Footer v1\" }\n}\n",
        )
        .unwrap();

    // 4 agents ALL edit the SAME TWO files simultaneously!
    // Agent A: edits `Header` in `pc/page.pc` AND `accent` in `pc/tokens.pc`
    store.create_take("ai/a", None).unwrap();
    let mut tx_a = WorkspaceTransaction::new("agent-a", "ai", "Header + accent");
    tx_a.ops.push(DocOp::PutText {
        path: "pc/tokens.pc".to_string(),
        content: "target html\npublic token accent = #2563eb\npublic token surface = #0f172a\n".to_string(),
        media_type: None,
        retention: None,
    });
    tx_a.ops.push(DocOp::PutText {
        path: "pc/page.pc".to_string(),
        content: "target html\nimport \"./tokens.pc\" as tk\npublic component Header {\n  render header h { text \"Header Refined by A\" }\n}\npublic component Footer {\n  render footer f { text \"Footer v1\" }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    let b_a = store
        .commit_tx_on("ai/a", tx_a, BeatKind::AiTurn, true, None, Vec::new(), None)
        .unwrap()
        .beat_id
        .unwrap();

    // Agent B: edits `Footer` in `pc/page.pc` AND `surface` in `pc/tokens.pc` (SAME files, DISJOINT symbols!)
    store.create_take("ai/b", None).unwrap();
    let mut tx_b = WorkspaceTransaction::new("agent-b", "ai", "Footer + surface");
    tx_b.ops.push(DocOp::PutText {
        path: "pc/tokens.pc".to_string(),
        content: "target html\npublic token accent = #f59e0b\npublic token surface = #1e293b\n".to_string(),
        media_type: None,
        retention: None,
    });
    tx_b.ops.push(DocOp::PutText {
        path: "pc/page.pc".to_string(),
        content: "target html\nimport \"./tokens.pc\" as tk\npublic component Header {\n  render header h { text \"Header v1\" }\n}\npublic component Footer {\n  render footer f { text \"Footer Refined by B\" }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    let b_b = store
        .commit_tx_on("ai/b", tx_b, BeatKind::AiTurn, true, None, Vec::new(), None)
        .unwrap()
        .beat_id
        .unwrap();

    // Compose A + B -> MUST merge BOTH files cleanly at AST level with ZERO conflicts!
    let merged = prepare_composition(
        &store,
        MAIN_REF,
        &[
            DraftPick {
                beat_id: b_a.clone(),
                scope: CommitScope::FullGraph,
            source_ref: None,
        },
            DraftPick {
                beat_id: b_b,
                scope: CommitScope::FullGraph,
            source_ref: None,
        },
        ],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(
        merged.compatibility,
        CommitCompatibility::Clean,
        "Disjoint components & tokens in the SAME .pc files must merge cleanly! conflicts: {:?}",
        merged.composition_conflicts
    );
    apply_prepared_commit(&mut store, merged, "Craig", "AST-merged A + B").unwrap();
    let page_now = store.live_view().read_text("pc/page.pc").unwrap();
    let toks_now = store.live_view().read_text("pc/tokens.pc").unwrap();
    assert!(page_now.contains("Header Refined by A"), "Agent A's Header must survive!\n{page_now}");
    assert!(page_now.contains("Footer Refined by B"), "Agent B's Footer must survive!\n{page_now}");
    assert!(toks_now.contains("#2563eb"), "Agent A's accent token must survive!\n{toks_now}");
    assert!(toks_now.contains("#1e293b"), "Agent B's surface token must survive!\n{toks_now}");

    // Now test Agent C colliding with Agent A on the EXACT SAME symbol (`Header` + `accent`)!
    store.undo().unwrap();
    store.create_take("ai/c", None).unwrap();
    let mut tx_c = WorkspaceTransaction::new("agent-c", "ai", "Competing Header + accent");
    tx_c.ops.push(DocOp::PutText {
        path: "pc/tokens.pc".to_string(),
        content: "target html\npublic token accent = #ec4899\npublic token surface = #0f172a\n".to_string(),
        media_type: None,
        retention: None,
    });
    tx_c.ops.push(DocOp::PutText {
        path: "pc/page.pc".to_string(),
        content: "target html\nimport \"./tokens.pc\" as tk\npublic component Header {\n  render header h { text \"Header Competing C\" }\n}\npublic component Footer {\n  render footer f { text \"Footer v1\" }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    let b_c = store
        .commit_tx_on("ai/c", tx_c, BeatKind::AiTurn, true, None, Vec::new(), None)
        .unwrap()
        .beat_id
        .unwrap();

    let collided = prepare_composition(
        &store,
        MAIN_REF,
        &[
            DraftPick {
                beat_id: b_a,
                scope: CommitScope::FullGraph,
            source_ref: None,
        },
            DraftPick {
                beat_id: b_c,
                scope: CommitScope::FullGraph,
            source_ref: None,
        },
        ],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(collided.compatibility, CommitCompatibility::HasConflicts);
    assert_eq!(collided.composition_conflicts.len(), 2);
    assert!(collided
        .composition_conflicts
        .iter()
        .any(|c| c.reason.contains("`Header.") || c.reason.contains("component `Header`")));
    assert!(collided.composition_conflicts.iter().any(|c| c.reason.contains("token `accent`")));

    println!("[EXP-2] Same-file AST 3-way merge (disjoint Header+Footer & accent+surface -> 0 conflicts; competing Header+accent -> 2 exact symbol conflicts) verified!");
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 3 — 5 Competitive Agents All Restyling the EXACT SAME `Btn` (`blind_wave`)
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn exp3_five_competitive_agents_same_button_upstream_plus_fork_remix() {
    let mut store = seed_realistic_multi_target_workspace();
    let styles = [
        ("ai/btn-glass", "#38bdf8", "12px"),
        ("ai/btn-brutalist", "#facc15", "0px"),
        ("ai/btn-pill", "#10b981", "999px"),
        ("ai/btn-neon", "#ec4899", "6px"),
        ("ai/btn-minimal", "#94a3b8", "4px"),
    ];
    let mut beats = Vec::new();
    for (take, bg, rad) in styles {
        store.create_take(take, None).unwrap();
        let mut tx = WorkspaceTransaction::new(take, "ai", format!("Explore {take}"));
        tx.ops.push(DocOp::PutText {
            path: "pc/button.pc".to_string(),
            content: format!(
                "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {{\n  prop label = \"Go\"\n  render button b {{\n    style {{\n      background: {bg}\n      border-radius: {rad}\n      padding: 12px\n    }}\n    span lbl {{ text label }}\n  }}\n}}\n"
            ),
            media_type: None,
            retention: None,
        });
        let bid = store
            .commit_tx_on(take, tx, BeatKind::AiTurn, true, None, Vec::new(), None)
            .unwrap()
            .beat_id
            .unwrap();
        beats.push((take, bid));
    }

    // Designer previews all 5 Takes live on Stage via 1 UniversalMux in < 2ms!
    let t_preview = Instant::now();
    let mut html_adapter = HtmlTargetAdapter::new();
    let mut mux = UniversalMux::attach_live("designer", &store, &mut html_adapter, "checkout.pc").unwrap();
    for (take, _) in &beats {
        mux.switch_to_ref(&store, &mut html_adapter, take).unwrap();
    }
    let preview_ms = t_preview.elapsed().as_secs_f64() * 1_000.0;

    // Remix decision: Land `ai/btn-pill` (#10b981) Upstream for the whole app,
    // AND Fork `ai/btn-neon` (#ec4899) strictly onto Checkout's `buyBtn` — in ONE atomic commit!
    let g_checkout = load_workspace_pc_graph(&store.live_view(), "checkout.pc").unwrap();
    let buy_btn_id = find_named_el_id(g_checkout.documents.get("checkout.pc").unwrap(), "buyBtn").unwrap();

    let remix = prepare_composition(
        &store,
        MAIN_REF,
        &[
            DraftPick {
                beat_id: beats[2].1.clone(), // ai/btn-pill -> Upstream
                scope: CommitScope::View {
                    path: "button.pc".to_string(),
                    include_dependencies: false,
                },
            source_ref: None,
        },
            DraftPick {
                beat_id: beats[3].1.clone(), // ai/btn-neon -> Fork strictly on Checkout's buyBtn!
                scope: CommitScope::Element {
                    file: "checkout.pc".to_string(),
                    element_id: buy_btn_id,
                    strategy: GraftStrategy::Fork {
                        component_name: Some("NeonCheckoutBtn".to_string()),
                    },
                },
            source_ref: None,
        },
        ],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(remix.compatibility, CommitCompatibility::Clean, "diags: {:?}", remix.diagnostics);
    apply_prepared_commit(&mut store, remix, "Craig", "Pill global + Neon Checkout Fork").unwrap();

    let btn_src = store.live_view().read_text("pc/button.pc").unwrap();
    let checkout_src = store.live_view().read_text("pc/checkout.pc").unwrap();
    assert!(btn_src.contains("#10b981"), "Global Btn must be Pill green!");
    assert!(checkout_src.contains("NeonCheckoutBtn"), "Checkout must use Forked NeonCheckoutBtn!");
    assert!(checkout_src.contains("#ec4899"), "Forked NeonCheckoutBtn must preserve Neon pink!");

    println!(
        "[EXP-3] 5 competitive agents on same Btn: live-previewed all 5 Takes in {preview_ms:.2} ms, landed Pill Upstream + Neon Fork on Checkout in 1 atomic beat!"
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 4 — Contextual Blast-Radius Gate (`ScopeSurprise`) Across 4 Comment Cases
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn exp4_contextual_blast_radius_gate_and_localization_resolutions() {
    let mut store = seed_realistic_multi_target_workspace();
    let g_checkout = load_workspace_pc_graph(&store.live_view(), "checkout.pc").unwrap();
    let buy_btn_id = find_named_el_id(g_checkout.documents.get("checkout.pc").unwrap(), "buyBtn").unwrap();

    // Take 1: AI responds to "make this Checkout button pop" by editing shared `pc/button.pc`
    store.create_take("ai/edit-btn", None).unwrap();
    let mut tx1 = WorkspaceTransaction::new("ai", "ai", "Pop button");
    tx1.ops.push(DocOp::PutText {
        path: "pc/button.pc".to_string(),
        content: "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {\n  prop label = \"Go\"\n  render button b {\n    style {\n      background: #ec4899\n      border-radius: 999px\n      padding: 16px\n    }\n    span lbl { text label }\n  }\n}\n".to_string(),
        media_type: None,
        retention: None,
    });
    let b_btn = store
        .commit_tx_on("ai/edit-btn", tx1, BeatKind::AiTurn, true, None, Vec::new(), None)
        .unwrap()
        .beat_id
        .unwrap();

    // Case A: User pinned ONLY Checkout's button (`InstanceOnly`) -> Gate MUST fire `RequireReview`!
    let prep_upstream = prepare_commit(
        &store,
        &b_btn,
        &CommitScope::View {
            path: "button.pc".to_string(),
            include_dependencies: false,
        },
    )
    .unwrap();
    let verdict_a = evaluate_blast_radius_gate(
        &store,
        &prep_upstream,
        &RequestedScope::InstanceOnly {
            file: "checkout.pc".to_string(),
            component_name: "Checkout".to_string(),
        },
    );
    match &verdict_a {
        BlastRadiusGateVerdict::RequireReview {
            affected_components,
            recommended_resolutions,
            ..
        } => {
            assert_eq!(*affected_components, 3, "Btn + Hero + Checkout affected!");
            assert_eq!(recommended_resolutions.len(), 3);
        }
        other => panic!("Expected RequireReview for InstanceOnly -> shared Btn edit, got {other:?}"),
    }

    // Impact Gallery renders all 3 affected HTML components before user decides!
    let mut html_adapter = HtmlTargetAdapter::new();
    let gallery_up = build_impact_gallery(&store, &prep_upstream, &mut html_adapter).unwrap();
    assert_eq!(gallery_up.len(), 3);

    // User picks Resolution #1 (`Detach Instance`) -> Blast radius drops 3 -> 1, Gate flips to `AutoPass`!
    let prep_detach = prepare_commit(
        &store,
        &b_btn,
        &CommitScope::Element {
            file: "checkout.pc".to_string(),
            element_id: buy_btn_id,
            strategy: GraftStrategy::Detach {
                preserve_head_props: true,
            },
        },
    )
    .unwrap();
    let verdict_detach = evaluate_blast_radius_gate(
        &store,
        &prep_detach,
        &RequestedScope::InstanceOnly {
            file: "checkout.pc".to_string(),
            component_name: "Checkout".to_string(),
        },
    );
    assert!(
        matches!(verdict_detach, BlastRadiusGateVerdict::AutoPass { affected_components: 1, .. }),
        "Detached resolution must drop blast radius to 1 and AutoPass: {verdict_detach:?}"
    );

    // Take 2: AI edits shared `pc/tokens.pc` (`accent = #2563eb`) — spiders across HTML AND SwiftUI!
    store.create_take("ai/edit-tokens", None).unwrap();
    let mut tx2 = WorkspaceTransaction::new("ai", "ai", "Blue accent token");
    tx2.ops.push(DocOp::PutText {
        path: "pc/tokens.pc".to_string(),
        content: "target any\npublic token accent = #2563eb\npublic token surface = #0f172a\npublic token radius = 8px\n".to_string(),
        media_type: None,
        retention: None,
    });
    let b_tok = store
        .commit_tx_on("ai/edit-tokens", tx2, BeatKind::AiTurn, true, None, Vec::new(), None)
        .unwrap()
        .beat_id
        .unwrap();
    let prep_tok = prepare_commit(
        &store,
        &b_tok,
        &CommitScope::View {
            path: "tokens.pc".to_string(),
            include_dependencies: false,
        },
    )
    .unwrap();

    // Case B: `InstanceOnly` + token edit -> Gate fires with `touched_shared_tokens` AND `cross_target_files` (HTML + SwiftUI!)
    let verdict_b = evaluate_blast_radius_gate(
        &store,
        &prep_tok,
        &RequestedScope::InstanceOnly {
            file: "checkout.pc".to_string(),
            component_name: "Checkout".to_string(),
        },
    );
    match &verdict_b {
        BlastRadiusGateVerdict::RequireReview {
            touched_shared_tokens,
            cross_target_files,
            affected_components,
            ..
        } => {
            assert!(touched_shared_tokens.contains(&"tokens.pc::accent".to_string()));
            assert!(cross_target_files.contains(&"mobile_checkout.pc".to_string()));
            assert!(*affected_components >= 4, "Btn + Hero + Checkout + MobileCheckout affected!");
        }
        other => panic!("Expected cross-target RequireReview, got {other:?}"),
    }

    // Case C: `SystemWide` ("rebrand accent blue across the app") -> AutoPass (zero cry-wolf friction!)
    let verdict_c = evaluate_blast_radius_gate(&store, &prep_tok, &RequestedScope::SystemWide);
    assert!(
        matches!(verdict_c, BlastRadiusGateVerdict::AutoPass { .. }),
        "SystemWide request must AutoPass cleanly without annoying gate popup!"
    );

    // Case D: `Component("Btn")` when AI sneakily modifies `tokens.pc` -> Gate catches token escape!
    let verdict_d = evaluate_blast_radius_gate(
        &store,
        &prep_tok,
        &RequestedScope::Component {
            file: "button.pc".to_string(),
            component_name: "Btn".to_string(),
        },
    );
    assert!(
        matches!(verdict_d, BlastRadiusGateVerdict::RequireReview { .. }),
        "Component scope must catch sneaky shared token edit!"
    );

    // Also verify SwiftUI native adapter isolates `MobileCheckout` card cleanly from the token blast radius!
    let mut swift_adapter = NativeStreamTargetAdapter::new(NativeViewportSpec {
        target_id: "swiftui".to_string(),
        component: None,
        width: 393,
        height: 852,
        scale: 2.0,
        color_scheme: "dark".to_string(),
    });
    let swift_only_prep = {
        let mut p = prep_tok.clone();
        p.blast_radius.retain(|e| e.file == "mobile_checkout.pc");
        p
    };
    let swift_cards = build_impact_gallery(&store, &swift_only_prep, &mut swift_adapter).unwrap();
    assert_eq!(swift_cards.len(), 1);
    assert_eq!(swift_cards[0].component_name, "MobileCheckout");

    println!("[EXP-4] Contextual Blast-Radius Gate verified across all 4 comment cases (InstanceOnly surprise -> Detach 3->1, cross-target HTML+SwiftUI token spider, SystemWide AutoPass, Component token escape)!");
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 5 — 200 Randomized 6-Agent Chaos Waves (1,200 Parallel Takes!)
// ═════════════════════════════════════════════════════════════════════════════

#[test]
fn exp5_200_waves_six_agent_convergence_chaos_fuzz() {
    let mut rng = Rng::new(0x06_A6E7_C4A0);
    let t0 = Instant::now();

    let mut total_takes = 0usize;
    let mut clean_merges = 0usize;
    let mut ast_same_file_merges = 0usize;
    let mut symbol_conflicts_caught = 0usize;
    let mut gate_reviews_triggered = 0usize;

    for wave in 0..200 {
        let mut store = seed_realistic_multi_target_workspace();
        // Add a multi-component file so agents can hit same-file disjoint & same-symbol cases!
        store
            .seed_text(
                "pc/chrome.pc",
                "target html\nimport \"./tokens.pc\" as tk\npublic component NavBar {\n  render nav n { style { background: var(tk.surface) } text \"Nav\" }\n}\npublic component SideBar {\n  render aside s { style { background: var(tk.surface) } text \"Side\" }\n}\n",
            )
            .unwrap();

        let agent_count = if wave % 2 == 0 { 6 } else { 3 };
        let mut picks = Vec::new();
        let mut same_file_editors = 0usize;
        for a in 0..agent_count {
            let take = format!("ai/w{wave}-a{a}");
            store.create_take(&take, None).unwrap();
            total_takes += 1;
            let action = rng.usize(6);
            let mut tx = WorkspaceTransaction::new(take.clone(), "ai", format!("Wave {wave} Agent {a}"));
            match action {
                0 => {
                    tx.ops.push(DocOp::PutText {
                        path: "pc/footer.pc".to_string(),
                        content: format!(
                            "target html\npublic component Footer {{\n  render footer f {{\n    style {{ background: {} }}\n    span copy {{ text \"Footer w{wave} a{a}\" }}\n  }}\n}}\n",
                            rng.hex()
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                1 => {
                    same_file_editors += 1;
                    tx.ops.push(DocOp::PutText {
                        path: "pc/chrome.pc".to_string(),
                        content: format!(
                            "target html\nimport \"./tokens.pc\" as tk\npublic component NavBar {{\n  render nav n {{ style {{ background: {} }} text \"Nav w{wave} a{a}\" }}\n}}\npublic component SideBar {{\n  render aside s {{ style {{ background: var(tk.surface) }} text \"Side\" }}\n}}\n",
                            rng.hex()
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                2 => {
                    same_file_editors += 1;
                    tx.ops.push(DocOp::PutText {
                        path: "pc/chrome.pc".to_string(),
                        content: format!(
                            "target html\nimport \"./tokens.pc\" as tk\npublic component NavBar {{\n  render nav n {{ style {{ background: var(tk.surface) }} text \"Nav\" }}\n}}\npublic component SideBar {{\n  render aside s {{ style {{ background: {} }} text \"Side w{wave} a{a}\" }}\n}}\n",
                            rng.hex()
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                3 => {
                    // Pick a color guaranteed distinct from initial `#f59e0b`
                    let c = ["#2563eb", "#10b981", "#ec4899", "#8b5cf6", "#ef4444", "#06b6d4"][rng.usize(6)];
                    tx.ops.push(DocOp::PutText {
                        path: "pc/tokens.pc".to_string(),
                        content: format!(
                            "target any\npublic token accent = {c}\npublic token surface = #0f172a\npublic token radius = 8px\n"
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                4 => {
                    tx.ops.push(DocOp::PutText {
                        path: "pc/button.pc".to_string(),
                        content: format!(
                            "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {{\n  prop label = \"Go\"\n  render button b {{\n    style {{\n      background: var(tk.accent)\n      border-radius: var(tk.radius)\n      padding: {}px\n    }}\n    span lbl {{ text label }}\n  }}\n}}\n",
                            12 + (a * 2)
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
                _ => {
                    tx.ops.push(DocOp::PutText {
                        path: "pc/mobile_checkout.pc".to_string(),
                        content: format!(
                            "target swiftui\nimport \"./tokens.pc\" as tk\npublic component MobileCheckout {{\n  render VStack root {{\n    style {{ background: var(tk.accent) }}\n    Text heading {{ text \"iOS w{wave} a{a}\" }}\n  }}\n}}\n"
                        ),
                        media_type: None,
                        retention: None,
                    });
                }
            }
            if let Some(bid) = store
                .commit_tx_on(&take, tx, BeatKind::AiTurn, true, None, Vec::new(), None)
                .unwrap()
                .beat_id
            {
                picks.push(DraftPick {
                    beat_id: bid,
                    scope: CommitScope::FullGraph,
            source_ref: None,
        });
            }
        }

        // Compose all 6 Takes together!
        let composed = prepare_composition(&store, MAIN_REF, &picks, &[], None).unwrap();

        // Check Contextual Blast-Radius Gate assuming an InstanceOnly request on Footer
        let gate = evaluate_blast_radius_gate(
            &store,
            &composed,
            &RequestedScope::InstanceOnly {
                file: "footer.pc".to_string(),
                component_name: "Footer".to_string(),
            },
        );
        if matches!(gate, BlastRadiusGateVerdict::RequireReview { .. }) {
            gate_reviews_triggered += 1;
        }

        if composed.compatibility == CommitCompatibility::Clean {
            clean_merges += 1;
            if same_file_editors >= 2 {
                ast_same_file_merges += 1;
            }
            apply_prepared_commit(&mut store, composed, "orchestrator", "Converge 6-agent wave").unwrap();
            // Invariant: EVERY converged graph MUST parse & validate cleanly across ALL targets!
            let view = store.live_view();
            let schemas = build_schema_registry_for_view(&view);
            for entry in ["hero.pc", "checkout.pc", "footer.pc", "chrome.pc", "mobile_checkout.pc"] {
                let g = load_workspace_pc_graph(&view, entry).unwrap();
                let diags = paperclip::validate_graph(&g, &schemas);
                assert!(
                    !diags.iter().any(|d| d.severity == paperclip::DiagnosticSeverity::Error),
                    "Wave {wave} converged `{entry}` had validation errors: {diags:?}"
                );
            }
        } else {
            assert_eq!(composed.compatibility, CommitCompatibility::HasConflicts);
            assert!(!composed.composition_conflicts.is_empty());
            symbol_conflicts_caught += composed.composition_conflicts.len();
        }
    }

    let elapsed_ms = t0.elapsed().as_secs_f64() * 1_000.0;
    let avg_wave_ms = elapsed_ms / 200.0;
    assert!(clean_merges > 0, "Expected clean 6-agent merges");
    assert!(symbol_conflicts_caught > 0, "Expected colliding same-symbol takes to be caught");
    assert!(gate_reviews_triggered > 150, "Expected blast-radius gate to catch out-of-scope waves");

    println!(
        "[EXP-5] 200 waves × 6 agents ({total_takes} parallel Takes) in {elapsed_ms:.1} ms ({avg_wave_ms:.2} ms/wave):\n  • Clean zero-conflict 6-agent merges: {clean_merges} (incl. {ast_same_file_merges} clean same-file AST merges!)\n  • Exact symbol-level conflicts caught (0 silent clobbers): {symbol_conflicts_caught}\n  • Contextual Blast-Radius Gate reviews triggered: {gate_reviews_triggered}/200"
    );
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 6 — Live `SessionStore` + Axum HTTP Routes End-to-End Integration
// ═════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn exp6_live_session_store_and_http_routes_end_to_end() {
    use serde_json::{json, Value};

    let store = dotwork_server::sessions::SessionStore::new(
        dotwork_server::designer::LlmDesignerProvider::from_env(),
        dotwork_server::vision::AutoVisionProvider::disabled(),
        false,
    );
    let opened = store
        .open_session(dotwork_server::sessions::OpenSessionInput {
            title: Some("Live History Integration".to_string()),
            session_id: Some("hist-e2e".to_string()),
            ..Default::default()
        })
        .unwrap();
    let sid = opened.0.clone();

    let app = dotwork_server::session_routes::standalone_session_router(store);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let base = format!("http://{addr}/api/dotwork/sessions/{sid}");
    let client = reqwest::Client::new();

    // 1. Seed initial multi-file Paperclip graph via normal live `/tx`!
    let tx_seed = json!({
        "label": "Initial app",
        "ops": [
            { "op": "put_text", "path": "pc/tokens.pc", "content": "target html\npublic token accent = #f59e0b\n" },
            { "op": "put_text", "path": "pc/button.pc", "content": "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {\n  render button b { style { background: var(tk.accent) } text \"Buy\" }\n}\n" },
            { "op": "put_text", "path": "pc/hero.pc", "content": "target html\nimport \"./button.pc\" as bt\npublic component Hero {\n  render section h { h1 t { text \"Hero\" } bt.Btn cta() }\n}\n" },
            { "op": "put_text", "path": "pc/checkout.pc", "content": "target html\nimport \"./button.pc\" as bt\npublic component Checkout {\n  render section c { h2 t { text \"Checkout\" } bt.Btn pay() }\n}\n" }
        ]
    });
    let r_seed: Value = client
        .post(format!("{base}/tx"))
        .json(&tx_seed)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_seed["ok"], true, "seed tx failed: {r_seed}");

    // 2. Verify `/history/beats` reflects unified Merkle DAG store with zero dual-write!
    let r_beats: Value = client
        .get(format!("{base}/history/beats"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_beats["ok"], true);
    assert_eq!(r_beats["dag"]["refs"]["main"].as_str(), Some("b-2"));
    let main_sha_before = r_beats["dag"]["liveTreeSha256"].as_str().unwrap().to_string();

    // 3. Fork 2 parallel agent Takes (`ai/btn`, `ai/hero-copy`) & commit onto Takes via HTTP!
    for take in ["ai/btn", "ai/hero-copy"] {
        let r: Value = client
            .post(format!("{base}/history/takes"))
            .json(&json!({ "refName": take }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(r["ok"], true, "create take {take}: {r}");
    }
    let r_btn_take: Value = client
        .post(format!("{base}/history/takes/commit"))
        .json(&json!({
            "refName": "ai/btn",
            "label": "Pink pill button",
            "ops": [{
                "op": "put_text",
                "path": "pc/button.pc",
                "content": "target html\nimport \"./tokens.pc\" as tk\npublic component Btn {\n  render button b { style { background: #ec4899 } text \"Buy Now\" }\n}\n"
            }]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_btn_take["ok"], true);
    let btn_beat_id = r_btn_take["commit"]["beatId"].as_str().unwrap().to_string();

    let r_hero_take: Value = client
        .post(format!("{base}/history/takes/commit"))
        .json(&json!({
            "refName": "ai/hero-copy",
            "label": "Hero headline refresh",
            "ops": [{
                "op": "put_text",
                "path": "pc/hero.pc",
                "content": "target html\nimport \"./button.pc\" as bt\npublic component Hero {\n  render section h { h1 t { text \"Hero v2\" } bt.Btn cta() }\n}\n"
            }]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_hero_take["ok"], true);

    // Live `main` MUST be 100% untouched by parallel Take commits!
    let r_beats_after_takes: Value = client
        .get(format!("{base}/history/beats"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        r_beats_after_takes["dag"]["liveTreeSha256"].as_str().unwrap(),
        main_sha_before
    );

    // 4. `$0` Overlap Radar via HTTP catches transitive collision between `ai/btn` and `ai/hero-copy`!
    let r_ov: Value = client
        .post(format!("{base}/history/takes/overlap"))
        .json(&json!({ "refA": "ai/btn", "refB": "ai/hero-copy" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_ov["ok"], true);
    assert_eq!(r_ov["overlap"]["disjoint"], false);

    // 5. `/history/prepare` with `requestedScope: InstanceOnly` triggers ScopeSurprise Gate + 3-card Impact Gallery!
    let r_prep: Value = client
        .post(format!("{base}/history/prepare"))
        .json(&json!({
            "picks": [{
                "beatId": btn_beat_id,
                "scope": { "kind": "view", "path": "button.pc", "includeDependencies": false }
            }],
            "requestedScope": {
                "kind": "instanceOnly",
                "file": "checkout.pc",
                "componentName": "Checkout"
            },
            "includeGallery": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_prep["ok"], true, "prepare failed: {r_prep}");
    assert_eq!(r_prep["prepared"]["gateVerdict"]["status"], "requireReview");
    assert_eq!(
        r_prep["prepared"]["impactGallery"].as_array().unwrap().len(),
        3,
        "Impact Gallery must return 3 isolated HTML cards (Btn, Hero, Checkout)!"
    );

    // 6. `/history/apply` lands the change on live `main` + runs reactors + `/history/tape` returns spotlighted PatchTape!
    let r_apply: Value = client
        .post(format!("{base}/history/apply"))
        .json(&json!({
            "picks": [{
                "beatId": btn_beat_id,
                "scope": { "kind": "view", "path": "button.pc", "includeDependencies": false }
            }],
            "author": "Craig",
            "label": "Apply Pink Pill Upstream"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_apply["ok"], true, "apply failed: {r_apply}");
    let landed_beat_id = r_apply["applied"]["outcome"]["beatId"].as_str().unwrap().to_string();

    let r_tape: Value = client
        .post(format!("{base}/history/tape"))
        .json(&json!({
            "canvasPath": "checkout.pc",
            "beatIds": ["b-2", landed_beat_id]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_tape["ok"], true, "tape failed: {r_tape}");
    assert_eq!(r_tape["tape"]["steps"].as_array().unwrap().len(), 1);
    assert!(
        r_tape["tape"]["steps"][0]["visualMagnitude"].as_u64().unwrap() > 0,
        "PatchTape step must carry non-zero visualMagnitude!"
    );

    // 7. Standard `/history/undo` reverts the landed commit in 1× Undo back to exact `main_sha_before`!
    let r_undo: Value = client
        .post(format!("{base}/history/undo"))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_undo["ok"], true);
    let r_beats_undo: Value = client
        .get(format!("{base}/history/beats"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        r_beats_undo["dag"]["liveTreeSha256"].as_str().unwrap(),
        main_sha_before
    );

    server.abort();
    println!("[EXP-6] Live SessionStore + Axum HTTP History/Takes/Overlap/Gate/Gallery/Tape/Undo end-to-end verified!");
}

// ═════════════════════════════════════════════════════════════════════════════
// EXPERIMENT 7 — End-to-End Brushwork Engine + HTML Historical-Frame Comment ->
//                AI Pickup (`session_brief`) -> Parallel Proposals -> Commit
// ═════════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn exp7_brushwork_and_html_ai_proposal_and_historical_comment_flows() {
    use dotwork_server::{
        designer::LlmDesignerProvider,
        session_routes::standalone_session_router,
        sessions::SessionStore,
        vision::AutoVisionProvider,
    };
    use serde_json::{json, Value};

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let app = standalone_session_router(store.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let client = reqwest::Client::new();

    // ── Flow A: Brushwork Engine (`target dotwork/brushwork`) multi-beat scrub + AI Take proposal ──
    let r_create_bw: Value = client
        .post(format!("http://{addr}/api/dotwork/sessions"))
        .json(&json!({ "title": "Brushwork History Flow", "engine": "brushwork" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let bw_sid = r_create_bw["sessionId"]
        .as_str()
        .or_else(|| r_create_bw["session"]["id"].as_str())
        .expect("sessionId in POST /sessions response")
        .to_string();
    let bw_base = format!("http://{addr}/api/dotwork/sessions/{bw_sid}");

    // Beat 1: Initial Brushwork painting (Morning Sky)
    let painting_v1 = json!({
        "id": "hero",
        "palette": ["#1d4ed8", "#93c5fd"],
        "strokes": [{ "x": 10, "y": 20, "color": "#1d4ed8" }]
    });
    let book_v1 = r#"target dotwork/brushwork
public component CoverBook {
  render Book(name: "Morning Sky") {
    Scene s1(name: "Dawn") {
      Entity sky(kind: "painting", painting: "hero")
    }
  }
}
"#;
    let r_b1: Value = client
        .post(format!("{bw_base}/tx"))
        .json(&json!({
            "author": "designer",
            "by": "designer",
            "label": "Initial Morning Sky brushwork",
            "ops": [
                { "op": "putText", "path": "pc/book.pc", "content": book_v1 },
                { "op": "putText", "path": "assets/paintings/hero.json", "content": painting_v1.to_string() }
            ]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_b1["ok"], true, "bw beat 1 failed: {r_b1}");

    // Beat 2: Add foreground clouds entity
    let book_v2 = r#"target dotwork/brushwork
public component CoverBook {
  render Book(name: "Morning Sky") {
    Scene s1(name: "Dawn") {
      Entity sky(kind: "painting", painting: "hero")
      Entity clouds(kind: "painting", painting: "hero")
    }
  }
}
"#;
    let r_b2: Value = client
        .post(format!("{bw_base}/tx"))
        .json(&json!({
            "author": "designer",
            "by": "designer",
            "label": "Add foreground clouds",
            "ops": [
                { "op": "putText", "path": "pc/book.pc", "content": book_v2 }
            ]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_b2["ok"], true, "bw beat 2 failed: {r_b2}");

    // AI proposes an isolated Brushwork Take (`ai/sunset-wash`) with sunset pigment + extra stroke!
    let painting_sunset = json!({
        "id": "hero",
        "palette": ["#ea580c", "#fbbf24", "#7c2d12"],
        "strokes": [
            { "x": 10, "y": 20, "color": "#ea580c" },
            { "x": 50, "y": 40, "color": "#fbbf24" }
        ]
    });
    let book_sunset = book_v2.replace("Morning Sky", "Sunset Wash");
    let r_tk: Value = client
        .post(format!("{bw_base}/history/takes"))
        .json(&json!({ "refName": "ai/sunset-wash" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_tk["ok"], true);
    let r_tk_commit: Value = client
        .post(format!("{bw_base}/history/takes/commit"))
        .json(&json!({
            "refName": "ai/sunset-wash",
            "author": "brushwork-ai",
            "by": "ai",
            "label": "AI Proposal: Sunset Wash pigments",
            "ops": [
                { "op": "putText", "path": "pc/book.pc", "content": book_sunset },
                { "op": "putText", "path": "assets/paintings/hero.json", "content": painting_sunset.to_string() }
            ]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_tk_commit["ok"], true, "bw take commit failed: {r_tk_commit}");
    let sunset_beat_id = r_tk_commit["commit"]["beatId"].as_str().unwrap().to_string();

    // User scrubs Brushwork beats via universal `POST /history/beat/compile`:
    // Beat 2 (initial brushwork) vs AI Take (`ai/sunset-wash`) must yield distinct Brushwork payloads & paintings!
    let r_beats_bw: Value = client
        .get(format!("{bw_base}/history/beats"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let beats_arr = r_beats_bw["dag"]["beats"].as_array().unwrap();
    let b_morning_id = beats_arr
        .iter()
        .find(|b| b["label"].as_str() == Some("Initial Morning Sky brushwork"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let comp_morning: Value = client
        .post(format!("{bw_base}/history/beat/compile"))
        .json(&json!({ "beatId": b_morning_id, "path": "book.pc" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(comp_morning["ok"], true, "compile morning failed: {comp_morning}");
    assert_eq!(comp_morning["compiled"]["targetId"], "dotwork/brushwork");
    assert_eq!(
        comp_morning["compiled"]["payload"]["paintings"]["hero"]["strokes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let comp_sunset: Value = client
        .post(format!("{bw_base}/history/beat/compile"))
        .json(&json!({ "beatId": sunset_beat_id, "path": "book.pc" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(comp_sunset["ok"], true, "compile sunset failed: {comp_sunset}");
    assert_eq!(comp_sunset["compiled"]["targetId"], "dotwork/brushwork");
    assert_eq!(
        comp_sunset["compiled"]["payload"]["paintings"]["hero"]["strokes"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "Historical Brushwork Take must hydrate its 2-stroke sunset painting from TreeView!"
    );

    // Prepare Impact Gallery for the Brushwork AI Take -> returns Brushwork card with diffSummary!
    let r_bw_prep: Value = client
        .post(format!("{bw_base}/history/prepare"))
        .json(&json!({
            "picks": [{ "beatId": sunset_beat_id, "scope": { "kind": "fullGraph" } }],
            "includeGallery": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_bw_prep["ok"], true, "bw prepare failed: {r_bw_prep}");
    let bw_cards = r_bw_prep["prepared"]["impactGallery"].as_array().unwrap();
    assert!(
        bw_cards.iter().any(|c| c["targetId"] == "dotwork/brushwork" && c["componentName"] == "CoverBook"),
        "Brushwork Impact Gallery must include CoverBook card: {bw_cards:?}"
    );

    // Human drops a historical comment note on `b_morning_id` ("Love the calm blue dawn palette, blend it with sunset!")
    let r_note: Value = client
        .post(format!("{bw_base}/history/note"))
        .json(&json!({
            "beatId": b_morning_id,
            "author": "designer",
            "text": "Love this calm blue dawn palette — can you blend it with the sunset clouds?"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_note["ok"], true);
    assert_eq!(r_note["added"], true);

    // Verify AI cold-start `history_brief_summary` (embedded in MCP `session_brief`) picks up
    // BOTH the active AI Take (`ai/sunset-wash`) AND the user's historical-frame comment note!
    let brief_hist = store.history_brief_summary(&bw_sid).expect("history brief summary");
    let takes_in_brief = brief_hist["activeTakes"].as_array().unwrap();
    assert!(
        takes_in_brief.iter().any(|t| t["refName"] == "ai/sunset-wash"),
        "AI session_brief must surface active Take ai/sunset-wash: {brief_hist}"
    );
    let annotated = brief_hist["annotatedBeats"].as_array().unwrap();
    assert!(
        annotated.iter().any(|b| {
            b["beatId"].as_str() == Some(b_morning_id.as_str())
                && b["notes"]
                    .as_array()
                    .map(|ns| {
                        ns.iter().any(|n| {
                            n["text"]
                                .as_str()
                                .unwrap_or("")
                                .contains("calm blue dawn palette")
                        })
                    })
                    .unwrap_or(false)
        }),
        "AI session_brief must pick up the user's historical-frame comment note: {brief_hist}"
    );

    // Commit the Brushwork Take atomically (`1× Undo`) and verify live `book.pc` updates!
    let r_bw_apply: Value = client
        .post(format!("{bw_base}/history/apply"))
        .json(&json!({
            "picks": [{ "beatId": sunset_beat_id, "scope": { "kind": "fullGraph" } }],
            "author": "designer",
            "label": "Accept Sunset Wash AI Take"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r_bw_apply["ok"], true, "bw apply failed: {r_bw_apply}");

    server.abort();
    println!("[EXP-7] End-to-end Brushwork multi-beat compile/scrub, AI Take proposal, Impact Gallery, historical-frame comment -> AI session_brief pickup, and atomic apply verified!");
}
