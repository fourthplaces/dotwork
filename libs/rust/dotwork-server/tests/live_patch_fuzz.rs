//! End-to-end live-streaming + commit + abort + multi-stream + Fast Lane patching fuzz battery.
//!
//! Simulates a connected Studio browser client maintaining a live [`PatchedHtmlState`] hydrated
//! once via `compile_pc_engine` and updated ONLY by applying every `pc_updated` event broadcast by
//! [`SessionStore`]. Asserts 100% DOM + CSSOM parity against fresh `compile_pc_engine` lowers
//! across:
//! - The exact "Inspect Tokens" -> "Can you make this blue?" Fast Lane streaming edit + commit
//! - Mid-block cutoffs (commit right after `RemoveChild` before `text "..."` finishes streaming)
//! - Append / child-insertion streaming + commit (proving zero duplicate text/children/frames)
//! - `stream_pc_chunk("replace" | "append")` -> `"commit"` and `"abort"`
//! - Interleaved multi-stream edits + partial abort
//! - Cross-file `tokens.pc` streaming + commit propagating to `canvas.pc`
//! - `pc_stream_projector` byte-boundary & delimiter-stack fuzzing
//! - 120-step deterministic PRNG fuzz walk mixing all mutation & streaming paths.

use std::sync::Arc;

use dotwork_server::pc_stream_projector::{
    apply_fast_lane_blocks_to_source, parse_fast_lane_blocks, project_streaming_pc,
    splice_midfile_partial_patch, splice_midfile_partial_patch_at,
};
use dotwork_server::reconciler::{Actor, ConflictPolicy};
use dotwork_server::{
    AutoVisionProvider, LlmDesignerProvider, OpenSessionInput, SessionEvent, SessionStore,
};
use paperclip_html::{HtmlCssOutput, HtmlPatch, PatchedHtmlState};
use tokio::sync::broadcast;

const PLAYGROUND_TOKENS_PC: &str = r#"target any

public token {
  bgCanvas: #09090b
  bgSurface: #18181f
  border: #2c2c38
  inkPrimary: #f4f4f5
  inkMuted: #a1a1aa
  accent: #818cf8
  accentSoft: rgba(129, 140, 248, 0.16)
  spaceXs: 4px
  spaceSm: 8px
  spaceMd: 16px
  spaceLg: 24px
  radiusMd: 12px
  radiusLg: 18px
  radiusPill: 999px
  textXs: 11px
  textSm: 13px
  textBody: 14px
  textHero: 28px
  fontSans: "Geist", -apple-system, BlinkMacSystemFont, sans-serif
}
"#;

const PLAYGROUND_CANVAS_PC: &str = r#"target html

import "./tokens.pc" as t

/**
 * Starter playground frame.
 * @frame(x: 80, y: 80, width: 420, height: 280)
 */
public component PlaygroundCard {
  prop badge = "DOTWORK PLAYGROUND"
  prop title = "New Canvas"
  prop body = "Click any element to inspect tokens, edit layout & styles, or direct the canvas."

  render div root {
    style {
      display: flex
      flexDirection: column
      justifyContent: space-between
      gap: t.spaceMd
      width: 420px
      minHeight: 240px
      padding: t.spaceLg
      radius: t.radiusLg
      border: { width: 1px, style: solid, color: t.border }
      background: t.bgSurface
      color: t.inkPrimary
      font: { family: t.fontSans, size: t.textBody }
      boxSizing: border-box
    }

    div header {
      style {
        display: flex
        flexDirection: column
        gap: t.spaceSm
      }

      span eyebrow {
        style {
          display: inline-flex
          alignSelf: flex-start
          padding: { x: t.spaceSm, y: t.spaceXs }
          radius: t.radiusPill
          background: t.accentSoft
          color: t.accent
          font: { size: t.textXs, weight: 600 }
        }
        text badge
      }

      h1 heading {
        style {
          margin: 0
          font: { size: t.textHero, weight: 600 }
          color: t.inkPrimary
        }
        text title
      }

      p description {
        style {
          margin: 0
          font: { size: t.textBody }
          color: t.inkMuted
        }
        text body
      }
    }

    div actions {
      style {
        display: flex
        alignItems: center
        gap: t.spaceSm
      }

      div primaryBtn {
        style {
          padding: { x: t.spaceMd, y: t.spaceSm }
          radius: t.radiusMd
          background: t.accent
          color: t.bgCanvas
          font: { size: t.textSm, weight: 600 }
        }
        text "Get Started"
      }

      div ghostBtn {
        style {
          padding: { x: t.spaceMd, y: t.spaceSm }
          radius: t.radiusMd
          border: { width: 1px, style: solid, color: t.border }
          background: t.bgCanvas
          color: t.inkPrimary
          font: { size: t.textSm, weight: 500 }
        }
        text "Inspect Tokens"
      }
    }
  }
}
"#;

/// Deterministic xorshift64 PRNG so every fuzz failure is 100% reproducible.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, max: usize) -> usize {
        if max == 0 {
            0
        } else {
            (self.next_u64() as usize) % max
        }
    }
}

/// Mirror of a connected browser client's Shadow DOM state driven purely by WebSocket `pc_updated`.
struct ShadowClient {
    session_id: String,
    canvas: String,
    rx: broadcast::Receiver<SessionEvent>,
    state: PatchedHtmlState,
    events_applied: usize,
}

impl ShadowClient {
    fn hydrate(store: &SessionStore, session_id: &str, canvas: &str) -> Self {
        let rx = store.subscribe();
        let compiled = store
            .compile_pc_engine(session_id, canvas)
            .expect("initial compile_pc_engine");
        let output: HtmlCssOutput =
            serde_json::from_value(compiled["payload"].clone()).expect("decode HtmlCssOutput");
        Self {
            session_id: session_id.to_string(),
            canvas: canvas.to_string(),
            rx,
            state: PatchedHtmlState::from_output(&output),
            events_applied: 0,
        }
    }

    /// Drain all queued `pc_updated` events for this session/canvas and apply them exactly like
    /// `wsSessionSync.ts` + `HtmlPatchSurface.applyPatches`.
    fn drain(&mut self) -> Result<usize, String> {
        let mut count = 0;
        loop {
            match self.rx.try_recv() {
                Ok(ev) => {
                    if ev.session_id != self.session_id || ev.event_type != "pc_updated" {
                        continue;
                    }
                    let payload = &ev.payload;
                    let by_canvas = payload.get("htmlPatchesByCanvas").and_then(|v| v.as_object());
                    let outputs_by_canvas =
                        payload.get("htmlOutputsByCanvas").and_then(|v| v.as_object());

                    if let Some(patches_val) = by_canvas.and_then(|m| m.get(&self.canvas)) {
                        let patches: Vec<HtmlPatch> = serde_json::from_value(patches_val.clone())
                            .map_err(|e| format!("decode htmlPatchesByCanvas: {e}"))?;
                        if !patches.is_empty() {
                            self.state.apply_patches(&patches)?;
                            count += 1;
                            self.events_applied += 1;
                        }
                    } else if let Some(out_val) = outputs_by_canvas.and_then(|m| m.get(&self.canvas))
                    {
                        let out: HtmlCssOutput = serde_json::from_value(out_val.clone())
                            .map_err(|e| format!("decode htmlOutputsByCanvas: {e}"))?;
                        self.state = PatchedHtmlState::from_output(&out);
                        count += 1;
                        self.events_applied += 1;
                    } else if payload.get("path").and_then(|v| v.as_str())
                        == Some(self.canvas.as_str())
                    {
                        if let Some(patches_val) =
                            payload.get("htmlPatches").filter(|v| !v.is_null())
                        {
                            let patches: Vec<HtmlPatch> =
                                serde_json::from_value(patches_val.clone())
                                    .map_err(|e| format!("decode htmlPatches: {e}"))?;
                            if !patches.is_empty() {
                                self.state.apply_patches(&patches)?;
                                count += 1;
                                self.events_applied += 1;
                            }
                        } else if let Some(out_val) =
                            payload.get("htmlOutput").filter(|v| !v.is_null())
                        {
                            let out: HtmlCssOutput = serde_json::from_value(out_val.clone())
                                .map_err(|e| format!("decode htmlOutput: {e}"))?;
                            self.state = PatchedHtmlState::from_output(&out);
                            count += 1;
                            self.events_applied += 1;
                        }
                    }
                }
                Err(broadcast::error::TryRecvError::Empty) => break,
                Err(broadcast::error::TryRecvError::Lagged(n)) => {
                    return Err(format!("broadcast receiver lagged by {n} events"));
                }
                Err(broadcast::error::TryRecvError::Closed) => break,
            }
        }
        Ok(count)
    }

    fn assert_matches_committed(&mut self, store: &SessionStore, context: &str) {
        self.drain()
            .unwrap_or_else(|e| panic!("[{context}] failed applying live patches: {e}"));
        let fresh = store
            .compile_pc_engine(&self.session_id, &self.canvas)
            .expect("fresh compile_pc_engine");
        let fresh_out: HtmlCssOutput =
            serde_json::from_value(fresh["payload"].clone()).expect("decode fresh output");
        let expected = PatchedHtmlState::from_output(&fresh_out);
        assert_eq!(
            self.state, expected,
            "[{context}] shadow client DOM/CSSOM diverged from committed lower!"
        );
    }
}

fn collect_all_text_values(state: &PatchedHtmlState) -> Vec<String> {
    fn walk(node: &paperclip_html::DomParityNode, out: &mut Vec<String>) {
        match node {
            paperclip_html::DomParityNode::Text { value, .. } => out.push(value.clone()),
            paperclip_html::DomParityNode::Element { children, .. }
            | paperclip_html::DomParityNode::MountedTarget { children, .. } => {
                for ch in children {
                    walk(ch, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (_, root) in &state.frames {
        walk(root, &mut out);
    }
    out
}

fn new_playground_session() -> (Arc<SessionStore>, String, ShadowClient) {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Dotwork Playground".into()),
            engine: Some("html".into()),
            ..OpenSessionInput::default()
        })
        .expect("open session");
    store
        .write_pc_file(&sid, "tokens.pc", PLAYGROUND_TOKENS_PC, "designer")
        .expect("seed tokens.pc");
    store
        .write_pc_file(&sid, "canvas.pc", PLAYGROUND_CANVAS_PC, "designer")
        .expect("seed canvas.pc");
    let client = ShadowClient::hydrate(&store, &sid, "canvas.pc");
    (store, sid, client)
}

fn component_line_range(src: &str, comp_name: &str) -> Option<(usize, usize)> {
    let doc = paperclip::parse_document(src, "canvas.pc").ok()?;
    let comp = doc.components.iter().find(|c| c.name == comp_name)?;
    let start_line = comp.span.line.max(1);
    let end_offset = comp.span.end.min(src.len());
    let end_line = src[..end_offset].bytes().filter(|&b| b == b'\n').count() + 1;
    Some((start_line, end_line.max(start_line)))
}

#[test]
fn fast_lane_stream_make_button_blue_and_commit_never_duplicates_or_drops_text() {
    // Reproduces the exact user flow:
    // "Can you make this blue?" on ghostBtn ("Inspect Tokens") via Fast Lane streaming -> commit.
    let (store, sid, mut client) = new_playground_session();
    let actor = Actor::from_origin("agent:chat");

    // 1. Mid-block cutoff: LLM streams `@edit canvas.pc lines ...` up through `style { ... }`
    //    BEFORE `text "Inspect Tokens"` arrives, then commits!
    let (gs, ge) = find_block_lines(PLAYGROUND_CANVAS_PC, "div ghostBtn {").expect("ghostBtn lines");
    let fast_lane_full = format!(
        "@edit canvas.pc lines {gs}-{ge}\n```pc\n      div ghostBtn {{\n        style {{\n          padding: {{ x: t.spaceMd, y: t.spaceSm }}\n          radius: t.radiusMd\n          border: {{ width: 1px, style: solid, color: #3b82f6 }}\n          background: t.bgCanvas\n          color: #3b82f6\n          font: {{ size: t.textSm, weight: 500 }}\n        }}\n        text \"Inspect Tokens\"\n      }}\n```\nSwitched the button to blue."
    );

    // Stream chunk by chunk (stopping mid-block BEFORE `text "Inspect Tokens"` on at least one frame!)
    let mut last_proj = String::new();
    let mid_cut = fast_lane_full
        .find("text \"Inspect Tokens\"")
        .expect("find text line");
    for end in [mid_cut, fast_lane_full.len()] {
        let partial = &fast_lane_full[..end];
        if let Some(fl) = parse_fast_lane_blocks(partial, Some("canvas.pc")) {
            let refs: Vec<_> = fl.blocks.iter().collect();
            if let Ok(Some(src)) = apply_fast_lane_blocks_to_source(
                &refs,
                Some(PLAYGROUND_CANVAS_PC),
                component_line_range,
            ) {
                if src != last_proj {
                    let _ = store
                        .stream_pc_preview_chunk(&sid, "canvas.pc", &src, actor.clone(), "turn-1")
                        .expect("stream preview");
                    last_proj = src;
                    client.drain().expect("apply preview patches");
                }
            }
        }
    }

    // Now test the WORSE case: commit happens when the last streamed preview stopped BEFORE
    // `text "Inspect Tokens"` (e.g. 40ms throttle fired mid-block)!
    let mid_only = &fast_lane_full[..mid_cut];
    let fl_mid = parse_fast_lane_blocks(mid_only, Some("canvas.pc")).unwrap();
    let refs_mid: Vec<_> = fl_mid.blocks.iter().collect();
    let mid_src =
        apply_fast_lane_blocks_to_source(&refs_mid, Some(PLAYGROUND_CANVAS_PC), component_line_range)
            .unwrap()
            .unwrap();
    store
        .stream_pc_preview_chunk(&sid, "canvas.pc", &mid_src, actor.clone(), "turn-1")
        .expect("stream mid-block preview");
    client.drain().expect("apply mid-block patches");

    // Simulate designer.rs commit sequence: clear_streaming_preview -> write_pc_file_reconciled
    let fl_final = parse_fast_lane_blocks(&fast_lane_full, Some("canvas.pc")).unwrap();
    let refs_final: Vec<_> = fl_final.blocks.iter().collect();
    let final_src = apply_fast_lane_blocks_to_source(
        &refs_final,
        Some(PLAYGROUND_CANVAS_PC),
        component_line_range,
    )
    .unwrap()
    .unwrap();

    store.clear_streaming_preview(&sid, &actor.id, "turn-1");
    store
        .write_pc_file_reconciled(
            &sid,
            "canvas.pc",
            &final_src,
            actor,
            None,
            ConflictPolicy::LastWriteWins,
        )
        .expect("commit final_src");

    client.assert_matches_committed(&store, "mid-block cutoff -> clear_streaming_preview -> commit");
    let texts = collect_all_text_values(&client.state);
    assert_eq!(
        texts.iter().filter(|t| t.as_str() == "Inspect Tokens").count(),
        1,
        "Inspect Tokens must appear exactly once, got: {texts:?}"
    );
}

#[test]
fn streaming_insert_child_or_frame_then_commit_never_duplicates_nodes() {
    // Directly catches the `live_html_cache = None` bug where `C0 -> E1` emits InsertChild /
    // AddFrame and then `C0 -> C1` emits the exact same InsertChild / AddFrame a second time!
    let (store, sid, mut client) = new_playground_session();
    let actor = Actor::from_origin("agent:chat");

    // Case A: Stream an edit that adds a second text/badge inside ghostBtn, then commit!
    let with_extra_text = PLAYGROUND_CANVAS_PC.replace(
        "text \"Inspect Tokens\"",
        "text \"Inspect Tokens\"\n        span badge { text \"Blue\" }",
    );
    store
        .stream_pc_preview_chunk(&sid, "canvas.pc", &with_extra_text, actor.clone(), "turn-2")
        .expect("stream extra child");
    client.drain().expect("apply stream extra child");

    store.clear_streaming_preview(&sid, &actor.id, "turn-2");
    store
        .write_pc_file_reconciled(
            &sid,
            "canvas.pc",
            &with_extra_text,
            actor.clone(),
            None,
            ConflictPolicy::LastWriteWins,
        )
        .expect("commit extra child");
    client.assert_matches_committed(&store, "stream InsertChild -> clear_streaming_preview -> commit");

    // Case B: Stream an `@append` new artboard (`AddFrame`), then commit!
    let with_new_frame = format!(
        "{with_extra_text}\n/**\n * @frame(x: 560, y: 80, width: 320, height: 200)\n */\npublic component SampleSite {{\n  render div site {{\n    text \"Northwind\"\n  }}\n}}\n"
    );
    store
        .stream_pc_preview_chunk(&sid, "canvas.pc", &with_new_frame, actor.clone(), "turn-3")
        .expect("stream new frame");
    client.drain().expect("apply stream new frame");

    store.clear_streaming_preview(&sid, &actor.id, "turn-3");
    store
        .write_pc_file_reconciled(
            &sid,
            "canvas.pc",
            &with_new_frame,
            actor.clone(),
            None,
            ConflictPolicy::LastWriteWins,
        )
        .expect("commit new frame");
    client.assert_matches_committed(&store, "stream AddFrame -> clear_streaming_preview -> commit");
    assert_eq!(
        client.state.frames.len(),
        2,
        "must have exactly 2 frames, never duplicated on commit"
    );

    // Case C: `stream_pc_chunk("replace")` followed by `stream_pc_chunk("commit")`!
    let with_third = format!(
        "{with_new_frame}\npublic component Footer {{\n  render footer f {{ text \"Footer\" }}\n}}\n"
    );
    store
        .stream_pc_chunk(&sid, "canvas.pc", "replace", &with_third, "agent:mcp")
        .expect("stream replace");
    client.drain().expect("apply stream replace");
    store
        .stream_pc_chunk(&sid, "canvas.pc", "commit", "", "agent:mcp")
        .expect("stream commit");
    client.assert_matches_committed(&store, "stream_pc_chunk replace -> commit");
    assert_eq!(client.state.frames.len(), 3);
}

#[test]
fn streaming_ephemeral_duplicate_text_then_clean_commit_leaves_zero_duplicate_tokens() {
    // Reproduces the exact symptom: an ephemeral mid-stream splice temporarily creates two
    // `text "Inspect Tokens"` nodes in the preview (`E1`), then final commit (`C1`) has only one.
    // Without rebasing commit diff from `live_html_cache`, `diff(C0, C1)` emits 0 RemoveChild
    // patches and leaves `"Inspect Tokens"` duplicated forever in the client DOM!
    let (store, sid, mut client) = new_playground_session();
    let actor = Actor::from_origin("agent:chat");

    let ephemeral_dup = PLAYGROUND_CANVAS_PC.replace(
        "text \"Inspect Tokens\"",
        "text \"Inspect Tokens\"\n        text \"Inspect Tokens\"",
    );
    store
        .stream_pc_preview_chunk(&sid, "canvas.pc", &ephemeral_dup, actor.clone(), "turn-dup")
        .expect("stream ephemeral duplicate");
    client.drain().expect("apply ephemeral duplicate");

    let clean_blue = PLAYGROUND_CANVAS_PC
        .replace("color: t.border", "color: #3b82f6")
        .replace("color: t.inkPrimary\n          font: { size: t.textSm, weight: 500 }", "color: #3b82f6\n          font: { size: t.textSm, weight: 500 }");

    store.clear_streaming_preview(&sid, &actor.id, "turn-dup");
    store
        .write_pc_file_reconciled(
            &sid,
            "canvas.pc",
            &clean_blue,
            actor,
            None,
            ConflictPolicy::LastWriteWins,
        )
        .expect("commit clean blue");

    client.assert_matches_committed(&store, "ephemeral duplicate text -> clear -> clean commit");
    let texts = collect_all_text_values(&client.state);
    assert_eq!(
        texts.iter().filter(|t| t.as_str() == "Inspect Tokens").count(),
        1,
        "client DOM must NOT retain duplicate Inspect Tokens after clean commit; got: {texts:?}"
    );
}

#[test]
fn interleaved_two_streams_abort_one_and_commit_other_preserves_exact_parity() {
    let (store, sid, mut client) = new_playground_session();
    let actor_a = Actor::from_origin("agent:a");
    let actor_b = Actor::from_origin("agent:b");

    let edit_a = PLAYGROUND_CANVAS_PC.replace("Inspect Tokens", "Stream A");
    let edit_b = PLAYGROUND_TOKENS_PC.replace("accent: #818cf8", "accent: #22c55e");

    // Stream A previews canvas.pc, Stream B previews tokens.pc
    store
        .stream_pc_preview_chunk(&sid, "canvas.pc", &edit_a, actor_a.clone(), "stream-a")
        .expect("stream A");
    client.drain().expect("drain A");

    store
        .stream_pc_preview_chunk(&sid, "tokens.pc", &edit_b, actor_b.clone(), "stream-b")
        .expect("stream B");
    client.drain().expect("drain B");

    // Abort Stream A while Stream B is still active!
    store
        .stream_pc_chunk_with_options(
            &sid,
            "canvas.pc",
            "abort",
            "",
            actor_a,
            Some("stream-a"),
            None,
            false,
        )
        .expect("abort stream A");
    client.drain().expect("drain abort A");

    // Now commit Stream B (`tokens.pc`)!
    store.clear_streaming_preview(&sid, &actor_b.id, "stream-b");
    store
        .write_pc_file_reconciled(
            &sid,
            "tokens.pc",
            &edit_b,
            actor_b,
            None,
            ConflictPolicy::LastWriteWins,
        )
        .expect("commit tokens.pc");

    client.assert_matches_committed(&store, "interleaved stream A abort + stream B commit");
    let texts = collect_all_text_values(&client.state);
    assert!(
        texts.iter().any(|t| t == "Inspect Tokens") && !texts.iter().any(|t| t == "Stream A"),
        "aborted Stream A text must be fully reverted, got: {texts:?}"
    );
}

#[test]
fn fuzz_120_randomized_streaming_fast_lane_and_commit_turns_maintain_exact_dom_parity() {
    let (store, sid, mut client) = new_playground_session();
    let mut rng = Rng::new(0xD07_0027_5EED_42);

    let mut current_tokens = PLAYGROUND_TOKENS_PC.to_string();
    let mut current_canvas = PLAYGROUND_CANVAS_PC.to_string();

    let colors = ["#3b82f6", "#ef4444", "#22c55e", "#f59e0b", "#a855f7", "t.accent", "t.inkPrimary"];
    let labels = [
        "Inspect Tokens",
        "Make Blue",
        "Run Checks",
        "Preview",
        "Launch Studio",
        "Export Bundle",
    ];
    let paddings = ["t.spaceXs", "t.spaceSm", "t.spaceMd", "t.spaceLg"];

    for step in 0..120 {
        let actor = Actor::from_origin("agent:fuzz");
        let stream_id = format!("fuzz-turn-{step}");
        let op = rng.range(7);

        match op {
            0 => {
                // Fast Lane `@edit lines` streaming token-by-token on `ghostBtn` -> commit (or mid-stream commit)
                let next_color = colors[rng.range(colors.len())];
                let next_label = labels[rng.range(labels.len())];
                let next_pad = paddings[rng.range(paddings.len())];
                let add_badge = rng.range(3) == 0;

                if let Some((start_line, end_line)) = find_block_lines(&current_canvas, "div ghostBtn {") {
                    let extra = if add_badge {
                        "\n        span pill { text \"NEW\" }"
                    } else {
                        ""
                    };
                    let fl_raw = format!(
                        "@edit canvas.pc lines {start_line}-{end_line}\n```pc\n      div ghostBtn {{\n        style {{\n          padding: {{ x: {next_pad}, y: t.spaceSm }}\n          radius: t.radiusMd\n          border: {{ width: 1px, style: solid, color: {next_color} }}\n          background: t.bgCanvas\n          color: {next_color}\n          font: {{ size: t.textSm, weight: 500 }}\n        }}\n        text \"{next_label}\"{extra}\n      }}\n```\nUpdated ghostBtn."
                    );

                    // Stream random prefixes
                    let stops = 2 + rng.range(5);
                    for s in 1..=stops {
                        let cut = (fl_raw.len() * s) / stops;
                        let cut = floor_char_boundary(&fl_raw, cut);
                        if let Some(fl) = parse_fast_lane_blocks(&fl_raw[..cut], Some("canvas.pc")) {
                            let refs: Vec<_> = fl.blocks.iter().collect();
                            if let Ok(Some(proj)) = apply_fast_lane_blocks_to_source(
                                &refs,
                                Some(&current_canvas),
                                component_line_range,
                            ) {
                                let _ = store.stream_pc_preview_chunk(
                                    &sid,
                                    "canvas.pc",
                                    &proj,
                                    actor.clone(),
                                    &stream_id,
                                );
                                client.drain().expect("drain fuzz op 0 preview");
                            }
                        }
                    }

                    let fl_done = parse_fast_lane_blocks(&fl_raw, Some("canvas.pc")).unwrap();
                    let refs_done: Vec<_> = fl_done.blocks.iter().collect();
                    let final_src = apply_fast_lane_blocks_to_source(
                        &refs_done,
                        Some(&current_canvas),
                        component_line_range,
                    )
                    .unwrap()
                    .unwrap();

                    if rng.range(5) == 0 {
                        // Occasionally abort instead of commit!
                        let _ = store.stream_pc_chunk_with_options(
                            &sid,
                            "canvas.pc",
                            "abort",
                            "",
                            actor,
                            Some(&stream_id),
                            None,
                            false,
                        );
                    } else {
                        store.clear_streaming_preview(&sid, &actor.id, &stream_id);
                        store
                            .write_pc_file_reconciled(
                                &sid,
                                "canvas.pc",
                                &final_src,
                                actor,
                                None,
                                ConflictPolicy::LastWriteWins,
                            )
                            .expect("commit op 0");
                        current_canvas = final_src;
                    }
                    client.assert_matches_committed(&store, &format!("fuzz step {step} op 0"));
                }
            }
            1 => {
                // Stream adding or removing a sibling component/artboard (`@append` / remove)
                let extra_comp_name = format!("ExtraFrame{step}");
                let x = 540 + (step % 4) * 340;
                let appended = format!(
                    "{current_canvas}\n/**\n * @frame(x: {x}, y: 80, width: 300, height: 180)\n */\npublic component {extra_comp_name} {{\n  render div card {{\n    style {{\n      padding: t.spaceMd\n      background: t.bgSurface\n      color: t.inkPrimary\n    }}\n    text \"Card {step}\"\n  }}\n}}\n"
                );
                let mid = floor_char_boundary(&appended, current_canvas.len() + 60);
                let _ = store.stream_pc_preview_chunk(
                    &sid,
                    "canvas.pc",
                    &appended[..mid],
                    actor.clone(),
                    &stream_id,
                );
                client.drain().expect("drain op 1 mid");
                let _ = store.stream_pc_preview_chunk(
                    &sid,
                    "canvas.pc",
                    &appended,
                    actor.clone(),
                    &stream_id,
                );
                client.drain().expect("drain op 1 full");

                store.clear_streaming_preview(&sid, &actor.id, &stream_id);
                // Either commit the appended version OR reset back to base PlaygroundCard (shrinking frames!)
                let target = if current_canvas.matches("public component ").count() >= 4 {
                    PLAYGROUND_CANVAS_PC.to_string()
                } else {
                    appended
                };
                store
                    .write_pc_file_reconciled(
                        &sid,
                        "canvas.pc",
                        &target,
                        actor,
                        None,
                        ConflictPolicy::LastWriteWins,
                    )
                    .expect("commit op 1");
                current_canvas = target;
                client.assert_matches_committed(&store, &format!("fuzz step {step} op 1"));
            }
            2 => {
                // `patch_pc_text` JSON streaming projection -> clear -> commit
                let next_color = colors[rng.range(colors.len())];
                let old_line = current_canvas
                    .lines()
                    .find(|l| l.trim_start().starts_with("background: "))
                    .map(str::to_string);
                if let Some(old) = old_line {
                    let indent = &old[..old.len() - old.trim_start().len()];
                    let new = format!("{indent}background: {next_color}");
                    if current_canvas.matches(&old).count() == 1 {
                        let json_payload = serde_json::json!({
                            "thought": "Recoloring background",
                            "action": "patch_pc_text",
                            "args": { "path": "canvas.pc", "oldText": old, "newText": new }
                        })
                        .to_string();
                        for frac in [6, 8, 9, 10] {
                            let cut = floor_char_boundary(&json_payload, (json_payload.len() * frac) / 10);
                            if let Some(proj) = project_streaming_pc(
                                &json_payload[..cut],
                                Some("canvas.pc"),
                                |_| Some(current_canvas.clone()),
                            ) {
                                let _ = store.stream_pc_preview_chunk(
                                    &sid,
                                    "canvas.pc",
                                    &proj.pc_source,
                                    actor.clone(),
                                    &stream_id,
                                );
                                client.drain().expect("drain op 2 preview");
                            }
                        }
                        let final_src = current_canvas.replacen(&old, &new, 1);
                        store.clear_streaming_preview(&sid, &actor.id, &stream_id);
                        store
                            .write_pc_file_reconciled(
                                &sid,
                                "canvas.pc",
                                &final_src,
                                actor,
                                None,
                                ConflictPolicy::LastWriteWins,
                            )
                            .expect("commit op 2");
                        current_canvas = final_src;
                        client.assert_matches_committed(&store, &format!("fuzz step {step} op 2"));
                    }
                }
            }
            3 => {
                // Cross-file `tokens.pc` streaming -> commit (updates `:root` tokens on `canvas.pc`)
                let accent = ["#818cf8", "#3b82f6", "#f43f5e", "#10b981", "#eab308"]
                    [rng.range(5)];
                let next_tokens = replace_token_line(&current_tokens, "accent:", accent);
                let _ = store.stream_pc_preview_chunk(
                    &sid,
                    "tokens.pc",
                    &next_tokens,
                    actor.clone(),
                    &stream_id,
                );
                client.drain().expect("drain op 3 preview");
                store.clear_streaming_preview(&sid, &actor.id, &stream_id);
                store
                    .write_pc_file_reconciled(
                        &sid,
                        "tokens.pc",
                        &next_tokens,
                        actor,
                        None,
                        ConflictPolicy::LastWriteWins,
                    )
                    .expect("commit op 3");
                current_tokens = next_tokens;
                client.assert_matches_committed(&store, &format!("fuzz step {step} op 3"));
            }
            4 => {
                // `stream_pc_chunk` replace -> append -> commit (MCP streaming path)
                let label = labels[rng.range(labels.len())];
                let next_canvas = format!(
                    "target html\nimport \"./tokens.pc\" as t\npublic component PlaygroundCard {{\n  render div root {{\n    style {{\n      display: flex\n      gap: t.spaceSm\n      padding: t.spaceMd\n      background: t.bgSurface\n      color: t.inkPrimary\n    }}\n    div ghostBtn {{\n      style {{\n        padding: t.spaceSm\n        color: t.accent\n      }}\n      text \"{label}\"\n    }}\n  }}\n}}\n"
                );
                let split = floor_char_boundary(&next_canvas, next_canvas.len() / 2);
                store
                    .stream_pc_chunk(&sid, "canvas.pc", "replace", &next_canvas[..split], "mcp")
                    .expect("stream replace");
                client.drain().expect("drain op 4 replace");
                store
                    .stream_pc_chunk(&sid, "canvas.pc", "append", &next_canvas[split..], "mcp")
                    .expect("stream append");
                client.drain().expect("drain op 4 append");
                store
                    .stream_pc_chunk(&sid, "canvas.pc", "commit", "", "mcp")
                    .expect("stream commit");
                current_canvas = next_canvas;
                client.assert_matches_committed(&store, &format!("fuzz step {step} op 4"));
            }
            5 => {
                // Toggle styled text (`text "..." { style { ... } }`) vs bare text (`text "..."`)
                // and mutate element count dynamically (tests Text<->Span & child shrink/grow)
                let n_children = 1 + rng.range(4);
                let mut kids = String::new();
                for k in 0..n_children {
                    if rng.range(2) == 0 {
                        kids.push_str(&format!(
                            "    span item{k} {{ style {{ color: {} }} text \"Item {step}-{k}\" }}\n",
                            colors[rng.range(colors.len())]
                        ));
                    } else {
                        kids.push_str(&format!("    text \"Bare {step}-{k}\"\n"));
                    }
                }
                let next_canvas = format!(
                    "target html\nimport \"./tokens.pc\" as t\npublic component PlaygroundCard {{\n  render div root {{\n    style {{\n      display: flex\n      flexDirection: column\n      gap: t.spaceSm\n      padding: t.spaceMd\n      background: t.bgSurface\n    }}\n{kids}    div ghostBtn {{\n      style {{\n        padding: t.spaceSm\n        color: t.accent\n      }}\n      text \"Inspect Tokens\"\n    }}\n  }}\n}}\n"
                );
                let _ = store.stream_pc_preview_chunk(
                    &sid,
                    "canvas.pc",
                    &next_canvas,
                    actor.clone(),
                    &stream_id,
                );
                client.drain().expect("drain op 5 preview");
                store.clear_streaming_preview(&sid, &actor.id, &stream_id);
                store
                    .write_pc_file_reconciled(
                        &sid,
                        "canvas.pc",
                        &next_canvas,
                        actor,
                        None,
                        ConflictPolicy::LastWriteWins,
                    )
                    .expect("commit op 5");
                current_canvas = next_canvas;
                client.assert_matches_committed(&store, &format!("fuzz step {step} op 5"));
            }
            _ => {
                // Ephemeral preview on `canvas.pc` followed by direct edit on `tokens.pc` ONLY!
                let ephemeral = PLAYGROUND_CANVAS_PC.replace("Get Started", "Ephemeral Only");
                let _ = store.stream_pc_preview_chunk(
                    &sid,
                    "canvas.pc",
                    &ephemeral,
                    actor.clone(),
                    &stream_id,
                );
                client.drain().expect("drain op 6 preview");
                store.clear_streaming_preview(&sid, &actor.id, &stream_id);
                let next_tokens = replace_token_line(&current_tokens, "border:", "#3f3f4e");
                store
                    .write_pc_file_reconciled(
                        &sid,
                        "tokens.pc",
                        &next_tokens,
                        actor,
                        None,
                        ConflictPolicy::LastWriteWins,
                    )
                    .expect("commit op 6 tokens");
                current_tokens = next_tokens;
                client.assert_matches_committed(&store, &format!("fuzz step {step} op 6"));
            }
        }
    }
}

#[test]
fn pc_stream_projector_splice_and_fast_lane_exhaustive_prefix_fuzz() {
    // Test every single UTF-8 char boundary on both `splice_midfile_partial_patch` and
    // `parse_fast_lane_blocks` + `apply_fast_lane_blocks_to_source`.
    let old_block = r#"      div ghostBtn {
        style {
          padding: { x: t.spaceMd, y: t.spaceSm }
          radius: t.radiusMd
          border: { width: 1px, style: solid, color: t.border }
          background: t.bgCanvas
          color: t.inkPrimary
          font: { size: t.textSm, weight: 500 }
        }
        text "Inspect Tokens"
      }"#;

    let new_block = r#"      div ghostBtn {
        style {
          padding: { x: t.spaceLg, y: t.spaceMd }
          radius: t.radiusMd
          border: { width: 1px, style: solid, color: #3b82f6 }
          background: t.bgCanvas
          color: #3b82f6
          font: { size: t.textBody, weight: 500 }
        }
        text "Inspect Tokens"
      }"#;

    for (idx, _) in new_block.char_indices() {
        let partial = &new_block[..idx];
        if let Some(spliced) = splice_midfile_partial_patch(PLAYGROUND_CANVAS_PC, old_block, partial)
        {
            // Must NEVER duplicate `"Inspect Tokens"` in any intermediate spliced source!
            let count = spliced.matches("Inspect Tokens").count();
            assert!(
                count <= 1,
                "mid-file splice at byte {idx} duplicated 'Inspect Tokens' ({count} times):\n{spliced}"
            );
            // Sibling `primaryBtn` must remain intact in every spliced source!
            assert_eq!(
                spliced.matches("Get Started").count(),
                1,
                "mid-file splice at byte {idx} corrupted sibling primaryBtn"
            );
        }
    }

    // Nested delimiter LIFO check: `(` opened inside `{` vs `{` opened inside `(`
    let base = "target html\npublic component Demo {\n  render div root {\n    style { width: calc(100% - 16px) }\n  }\n}\n";
    let start = base.find("    style").unwrap();
    let end = base.find("\n  }\n}").unwrap() + 1;
    let partial_nested = "    style {\n      width: calc(100% - 24px\n";
    if let Some(spliced) = splice_midfile_partial_patch_at(base, start, end, partial_nested) {
        let after_calc = &spliced[spliced.find("calc(").unwrap()..];
        let close_paren = after_calc.find(')').expect("must close paren");
        let close_curly = after_calc.find('}').expect("must close curly");
        assert!(
            close_paren < close_curly,
            "LIFO delimiter closing failed: ')' must come before '}}' in:\n{spliced}"
        );
    }

    // Multi-block Fast Lane edit with shifted line numbers
    let (s1, e1) = find_block_lines(PLAYGROUND_CANVAS_PC, "div primaryBtn {").unwrap();
    let (s2, e2) = find_block_lines(PLAYGROUND_CANVAS_PC, "div ghostBtn {").unwrap();
    let multi = format!(
        "@edit canvas.pc lines {s1}-{e1}\n```pc\n      div primaryBtn {{\n        style {{\n          padding: t.spaceMd\n          background: t.accent\n          color: t.bgCanvas\n        }}\n        text \"Launch\"\n      }}\n```\n\n@edit canvas.pc lines {s2}-{e2}\n```pc\n      div ghostBtn {{\n        style {{\n          padding: t.spaceMd\n          border: {{ width: 1px, style: solid, color: #3b82f6 }}\n          color: #3b82f6\n        }}\n        text \"Inspect Tokens\"\n      }}\n```\nUpdated both buttons."
    );
    let mut final_multi = None;
    for (idx, _) in multi.char_indices().chain(std::iter::once((multi.len(), '\0'))) {
        let prefix = &multi[..idx];
        if let Some(fl) = parse_fast_lane_blocks(prefix, Some("canvas.pc")) {
            let refs: Vec<_> = fl.blocks.iter().collect();
            if let Ok(Some(src)) =
                apply_fast_lane_blocks_to_source(&refs, Some(PLAYGROUND_CANVAS_PC), component_line_range)
            {
                assert!(
                    src.matches("Inspect Tokens").count() <= 1,
                    "multi-block prefix at {idx} duplicated Inspect Tokens"
                );
                if idx == multi.len() {
                    final_multi = Some(src);
                }
            }
        }
    }
    let final_src = final_multi.expect("final multi-block output");
    assert_eq!(final_src.matches("Inspect Tokens").count(), 1);
    assert_eq!(final_src.matches("Launch").count(), 1);
    assert!(
        paperclip::parse_document(&final_src, "canvas.pc").is_ok(),
        "final multi-block output must parse cleanly"
    );
}

fn find_block_lines(src: &str, needle: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = src.lines().collect();
    let start_idx = lines.iter().position(|l| l.contains(needle))?;
    let mut depth = 0i32;
    for (i, line) in lines.iter().enumerate().skip(start_idx) {
        for ch in line.chars() {
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        if depth == 0 {
            return Some((start_idx + 1, i + 1));
        }
    }
    None
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn replace_token_line(src: &str, key: &str, new_val: &str) -> String {
    let mut out = String::new();
    for line in src.lines() {
        if line.trim_start().starts_with(key) {
            out.push_str(&format!("  {key} {new_val}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}
