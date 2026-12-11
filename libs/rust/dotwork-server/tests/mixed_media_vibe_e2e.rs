//! 4-Flow End-to-End Mixed-Media Vibe-Coding Pressure Test.
//!
//! Proves the full "click something, change it into whatever you intend" workflow
//! across Dotwork's mixed-media stack with real installed engine schemas (`custom/lottie`
//! and `custom/marker`):
//! 1. **Flow 1 (UI Motion -> FastEdit):** Click an icon and say "Animate this icon with a gentle bounce"
//!    -> routes to `fast_text_stream` (0 vision images), edits ONLY the selected component via Fast Lane.
//! 2. **Flow 2 (Mount Existing Asset -> FullAgent):** Click an icon and say "Swap this icon for our
//!    existing PulseOrb Lottie component" -> brief exposes `mountableComponents` (`suggestedImportPath`,
//!    `suggestedImportAlias`) + parent `activePc` -> 1-turn import & mount compiles cleanly.
//! 3. **Flow 3 (Create & Mount New Mixed-Media Engine -> Atomic 1-Turn Dual-File Fast Lane):**
//!    Click an icon in an HTML app with NO Lottie `.pc` yet and say "Make this icon a Lottie animation"
//!    -> routes to `FullAgent` (0 vision images!), brief exposes `custom/lottie` schema + `Lottie(src: ...)`
//!    -> emits BOTH `@edit icon_lottie.pc` (`target custom/lottie`) AND `@edit app.pc` (`import "./icon_lottie.pc"`)
//!    in ONE streaming turn -> `dry_run_verify_pc_batch` validates cross-file graph atomically BEFORE commit
//!    -> `compile_pc_engine("app.pc")` compiles with 0 errors and mounts `custom/lottie`!
//! 4. **Flow 4 (Multi-Card Mixed-Media Shotgun Wave via Studio Chat):**
//!    Send "Build a 3-card showcase dashboard with a marker callout" -> auto-routes to `Shotgun`,
//!    Architect receives `Installed mixed-media engines:` (`custom/lottie`, `custom/marker`),
//!    parallel workers stream & commit all 3 cards with zero overlapping artboard frames!

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput, DesignerTurnOutput,
    TokenDeltaCallback, VisionImageInput, VisionTextFuture,
};
use dotwork_server::{
    AutoVisionProvider, OpenSessionInput, ParticipantKind, ParticipantPresence, SessionStore,
    StudioFocus,
};
use parking_lot::Mutex;
use serde_json::{json, Value};

const REAL_LOTTIE_SCHEMA: &str =
    include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
const REAL_MARKER_SCHEMA: &str = include_str!("../../../../engines/marker/schema.json");

const BASE_TOKENS_PC: &str = r#"target any

public token surface = #faf7f2
public token ink = #171412
public token accent = #d94e2a
"#;

const BASE_APP_PC: &str = r#"target html

import "./tokens.pc" as t

/** @frame(x: 40, y: 40, width: 420, height: 240) */
public component HeroCard {
  render section card {
    style {
      display: flex
      align-items: center
      gap: 16px
      padding: 24px
      border-radius: 16px
      background: var(t.surface)
      color: var(t.ink)
    }
    div heroIcon {
      style {
        width: 48px
        height: 48px
        display: flex
        align-items: center
        justify-content: center
        border-radius: 12px
        background: var(t.accent)
        color: #ffffff
      }
      text "★"
    }
    h2 title {
      text "Dotwork Studio"
    }
  }
}

/** @frame(x: 500, y: 40, width: 320, height: 180) */
public component FooterBadge {
  render div badge {
    style {
      padding: 12px
      background: var(t.surface)
    }
    text "Preserved Sibling"
  }
}
"#;

#[derive(Clone)]
struct RecordedCall {
    tier: &'static str,
    system: String,
    user: String,
    images_len: usize,
}

struct ScriptedMixedMediaDesigner {
    fast_calls: Arc<AtomicUsize>,
    smart_calls: Arc<AtomicUsize>,
    recorded: Arc<Mutex<Vec<RecordedCall>>>,
    fast_reply: Arc<Mutex<String>>,
    smart_reply: Arc<Mutex<String>>,
    shotgun_worker_replies: Arc<Mutex<Vec<String>>>,
}

impl ScriptedMixedMediaDesigner {
    fn new() -> Self {
        Self {
            fast_calls: Arc::new(AtomicUsize::new(0)),
            smart_calls: Arc::new(AtomicUsize::new(0)),
            recorded: Arc::new(Mutex::new(Vec::new())),
            fast_reply: Arc::new(Mutex::new(String::new())),
            smart_reply: Arc::new(Mutex::new(String::new())),
            shotgun_worker_replies: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn set_fast_reply(&self, s: impl Into<String>) {
        *self.fast_reply.lock() = s.into();
    }

    fn set_smart_reply(&self, s: impl Into<String>) {
        *self.smart_reply.lock() = s.into();
    }

    fn set_shotgun_worker_replies(&self, replies: Vec<String>) {
        *self.shotgun_worker_replies.lock() = replies;
    }

    fn clear_history(&self) {
        self.fast_calls.store(0, Ordering::SeqCst);
        self.smart_calls.store(0, Ordering::SeqCst);
        self.recorded.lock().clear();
    }
}

impl DesignerProvider for ScriptedMixedMediaDesigner {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "mock-mixed-media".into(),
            model: "gemini-2.5-pro-mock".into(),
            has_gemini: true,
            has_anthropic: false,
            ..Default::default()
        }
    }

    fn fast_model(&self) -> String {
        "gemini-2.5-flash-lite-mock".into()
    }

    fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async {
            Ok(DesignerTurnOutput {
                provider: "mock".into(),
                model: "mock".into(),
                reply: "ok".into(),
                patch: Default::default(),
            })
        })
    }

    fn vision_text_stream<'a>(
        &'a self,
        system: &'a str,
        user: &'a str,
        images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        self.smart_calls.fetch_add(1, Ordering::SeqCst);
        self.recorded.lock().push(RecordedCall {
            tier: "smart",
            system: system.to_string(),
            user: user.to_string(),
            images_len: images.len(),
        });
        let reply = self.smart_reply.lock().clone();
        Box::pin(async move {
            for line in reply.lines() {
                on_delta(line);
                on_delta("\n");
            }
            Ok(reply)
        })
    }

    fn fast_text_stream<'a>(
        &'a self,
        system: &'a str,
        user: &'a str,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        let idx = self.fast_calls.fetch_add(1, Ordering::SeqCst);
        self.recorded.lock().push(RecordedCall {
            tier: "fast",
            system: system.to_string(),
            user: user.to_string(),
            images_len: 0,
        });
        let reply = {
            let workers = self.shotgun_worker_replies.lock();
            if !workers.is_empty() {
                workers[idx % workers.len()].clone()
            } else {
                self.fast_reply.lock().clone()
            }
        };
        Box::pin(async move {
            for chunk in reply.as_bytes().chunks(64) {
                on_delta(&String::from_utf8_lossy(chunk));
            }
            Ok(reply)
        })
    }
}

fn select_hero_icon(store: &SessionStore, sid: &str) {
    let focus = StudioFocus {
        active_pc_path: Some("app.pc".into()),
        selected_layer_id: Some("heroIcon".into()),
        selected_layer_name: Some("heroIcon".into()),
        selected_entity_id: Some("heroIcon".into()),
        selected_layer_meta: Some(json!({
            "virtId": "HeroCard:heroIcon",
            "sourceId": "heroIcon",
            "ownerComponentName": "HeroCard",
            "sourceFile": "app.pc",
            "tag": "div",
        })),
        ..StudioFocus::default()
    };
    store
        .update_presence(
            sid,
            ParticipantPresence {
                id: "human:craig".into(),
                connection_id: Some("tab-1".into()),
                kind: ParticipantKind::Human,
                name: "Craig".into(),
                focus: Some(focus),
                activity: None,
                updated_at_ms: 0,
                ttl_ms: None,
            },
            None,
        )
        .expect("select heroIcon");
}

fn open_mixed_media_session(
    designer: Arc<ScriptedMixedMediaDesigner>,
) -> (Arc<SessionStore>, String) {
    let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Mixed Media Vibe Session".into()),
            engine: Some("html".into()),
            ..OpenSessionInput::default()
        })
        .expect("open session");
    store
        .write_engine_file(&sid, "lottie/schema.json", REAL_LOTTIE_SCHEMA)
        .expect("install real lottie schema");
    store
        .write_engine_file(&sid, "marker/schema.json", REAL_MARKER_SCHEMA)
        .expect("install real marker schema");
    store
        .write_pc_file(&sid, "tokens.pc", BASE_TOKENS_PC, "designer")
        .expect("seed tokens.pc");
    store
        .write_pc_file(&sid, "app.pc", BASE_APP_PC, "designer")
        .expect("seed app.pc");
    select_hero_icon(&store, &sid);
    (store, sid)
}

#[tokio::test]
async fn flow_1_click_icon_animate_with_bounce_uses_fast_edit_and_preserves_siblings() {
    let designer = Arc::new(ScriptedMixedMediaDesigner::new());
    let (store, sid) = open_mixed_media_session(designer.clone());

    designer.set_fast_reply(
        r#"@edit app.pc component HeroCard
```pc
/** @frame(x: 40, y: 40, width: 420, height: 240) */
public component HeroCard {
  variant hovered trigger { ":hover" }
  render section card {
    style {
      display: flex
      align-items: center
      gap: 16px
      padding: 24px
      border-radius: 16px
      background: var(t.surface)
      color: var(t.ink)
    }
    div heroIcon {
      style {
        width: 48px
        height: 48px
        display: flex
        align-items: center
        justify-content: center
        border-radius: 12px
        background: var(t.accent)
        color: #ffffff
        transition: transform 0.35s cubic-bezier(0.34, 1.56, 0.64, 1)
      }
      style variant hovered {
        transform: translateY(-6px) scale(1.08)
      }
      text "★"
    }
    h2 title {
      text "Dotwork Studio"
    }
  }
}
```
Added a gentle hover bounce animation to the selected heroIcon.
"#,
    );

    let (outcome, _snap) = store
        .designer_turn_with_options(
            &sid,
            "Animate this icon with a gentle bounce".into(),
            vec![],
            None,
            None,
            None,
        )
        .await
        .expect("Flow 1 designer_turn");

    assert_eq!(
        designer.fast_calls.load(Ordering::SeqCst),
        1,
        "Flow 1 pure UI animation must route to FastEdit (`fast_text_stream`)"
    );
    assert_eq!(
        designer.smart_calls.load(Ordering::SeqCst),
        0,
        "Flow 1 pure UI animation must NOT invoke smart tier"
    );
    assert!(
        outcome.reply.contains("bounce"),
        "reply should report the bounce edit: {}",
        outcome.reply
    );

    // Verify user prompt included selected node context (`heroIcon`, `HeroCard`) and 0 vision images
    let calls = designer.recorded.lock().clone();
    assert_eq!(calls[0].tier, "fast");
    assert_eq!(calls[0].images_len, 0);
    assert!(calls[0].user.contains("heroIcon"));
    assert!(calls[0].user.contains("HeroCard"));

    // Verify app.pc updated cleanly, compiles with 0 errors, and preserves FooterBadge
    let app_src = store.read_pc_file(&sid, "app.pc").expect("read app.pc").unwrap();
    assert!(app_src.contains("variant hovered"));
    assert!(app_src.contains("FooterBadge"));
    let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile app.pc");
    let errs: Vec<&Value> = compiled["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert!(errs.is_empty(), "Flow 1 compile errors: {errs:?}");
}

#[tokio::test]
async fn flow_2_click_icon_swap_for_existing_mountable_component() {
    let designer = Arc::new(ScriptedMixedMediaDesigner::new());
    let (store, sid) = open_mixed_media_session(designer.clone());

    // Pre-existing mountable Lottie component in the project
    store
        .write_pc_file(
            &sid,
            "fx.pc",
            "target custom/lottie\n\npublic component PulseOrb {\n  render Lottie stage(src: \"pulse-orb\", playing: true, speed: 1.0)\n}\n",
            "designer",
        )
        .expect("seed fx.pc");

    designer.set_smart_reply(
        r#"@edit app.pc full
```pc
target html

import "./tokens.pc" as t
import "./fx.pc" as fx

/** @frame(x: 40, y: 40, width: 420, height: 240) */
public component HeroCard {
  render section card {
    style {
      display: flex
      align-items: center
      gap: 16px
      padding: 24px
      border-radius: 16px
      background: var(t.surface)
      color: var(t.ink)
    }
    fx.PulseOrb heroIcon {
      style {
        width: 56px
        height: 56px
      }
    }
    h2 title {
      text "Dotwork Studio"
    }
  }
}

/** @frame(x: 500, y: 40, width: 320, height: 180) */
public component FooterBadge {
  render div badge {
    style {
      padding: 12px
      background: var(t.surface)
    }
    text "Preserved Sibling"
  }
}
```
Swapped heroIcon for your existing PulseOrb Lottie component from fx.pc.
"#,
    );

    let (_outcome, _snap) = store
        .designer_turn_with_options(
            &sid,
            "Swap this icon for our existing PulseOrb Lottie component".into(),
            vec![],
            None,
            None,
            None,
        )
        .await
        .expect("Flow 2 designer_turn");

    assert_eq!(
        designer.smart_calls.load(Ordering::SeqCst),
        1,
        "Flow 2 mixed-media mount must route to FullAgent (smart tier)"
    );
    let calls = designer.recorded.lock().clone();
    assert_eq!(calls[0].images_len, 0, "0ms pre-turn capture (no doodles)");
    assert!(
        calls[0].user.contains("PulseOrb") && calls[0].user.contains("./fx.pc"),
        "Prompt brief must expose mountableComponents (`PulseOrb`, `./fx.pc`): {}",
        calls[0].user
    );
    assert!(
        calls[0].user.contains("activePc"),
        "Mixed-media transform on selected node must also expose compact `activePc` so agent can add imports in 1 turn"
    );

    // Verify mounted custom/lottie compiles cleanly!
    let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile app.pc");
    let errs: Vec<&Value> = compiled["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert!(errs.is_empty(), "Flow 2 compile errors: {errs:?}");
    let mounted = compiled["mountedArtifacts"]
        .as_object()
        .expect("mountedArtifacts map");
    assert!(
        mounted.values().any(|v| v["targetId"] == "custom/lottie"),
        "Flow 2 app.pc must mount existing custom/lottie component: {mounted:?}"
    );
}

#[tokio::test]
async fn flow_3_click_icon_turn_into_brand_new_lottie_atomic_one_turn_cross_target_mount() {
    let designer = Arc::new(ScriptedMixedMediaDesigner::new());
    let (store, sid) = open_mixed_media_session(designer.clone());
    // Notice: NO Lottie .pc file exists yet — only `engines/lottie/schema.json` is installed!

    designer.set_smart_reply(
        r#"@edit icon_lottie.pc full
```pc
target custom/lottie

public component IconLottie {
  render Lottie stage(src: "rocket-launch", playing: true, loopMode: "loop", speed: 1.15)
}
```
@edit app.pc full
```pc
target html

import "./tokens.pc" as t
import "./icon_lottie.pc" as anim

/** @frame(x: 40, y: 40, width: 420, height: 240) */
public component HeroCard {
  render section card {
    style {
      display: flex
      align-items: center
      gap: 16px
      padding: 24px
      border-radius: 16px
      background: var(t.surface)
      color: var(t.ink)
    }
    anim.IconLottie heroIcon {
      style {
        width: 56px
        height: 56px
      }
    }
    h2 title {
      text "Dotwork Studio"
    }
  }
}

/** @frame(x: 500, y: 40, width: 320, height: 180) */
public component FooterBadge {
  render div badge {
    style {
      padding: 12px
      background: var(t.surface)
    }
    text "Preserved Sibling"
  }
}
```
Created a new Lottie animation component (`icon_lottie.pc`) and mounted it in place of `heroIcon`.
"#,
    );

    let (outcome, _snap) = store
        .designer_turn_with_options(
            &sid,
            "Make this icon a Lottie animation".into(),
            vec![],
            None,
            None,
            None,
        )
        .await
        .expect("Flow 3 designer_turn");

    assert_eq!(
        designer.smart_calls.load(Ordering::SeqCst),
        1,
        "Flow 3 must complete in ONE single streaming turn via atomic dual-file Fast Lane!"
    );
    let calls = designer.recorded.lock().clone();
    assert_eq!(calls[0].images_len, 0, "0ms pre-turn capture (no doodles)");
    assert!(
        calls[0].user.contains("custom/lottie")
            && calls[0].user.contains("Lottie(")
            && calls[0].user.contains("rocket-launch"),
        "Brief must give the LLM `custom/lottie` + typed `Lottie(...)` enum options: {}",
        calls[0].user
    );
    assert!(
        calls[0].system.contains("Mixed-Media Intent Ladder"),
        "System prompt must include Mixed-Media Intent Ladder"
    );
    assert!(outcome.reply.contains("Lottie"));

    // Verify BOTH files were committed atomically and compile with 0 errors + live mounted artifact!
    let lottie_pc = store
        .read_pc_file(&sid, "icon_lottie.pc")
        .expect("read icon_lottie.pc")
        .expect("icon_lottie.pc must exist");
    assert!(lottie_pc.contains("target custom/lottie"));
    assert!(lottie_pc.contains("rocket-launch"));

    let compiled_lottie = store
        .compile_pc_engine(&sid, "icon_lottie.pc")
        .expect("compile icon_lottie.pc");
    assert_eq!(compiled_lottie["targetId"], json!("custom/lottie"));

    let compiled_app = store.compile_pc_engine(&sid, "app.pc").expect("compile app.pc");
    let errs: Vec<&Value> = compiled_app["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert!(errs.is_empty(), "Flow 3 app.pc compile errors: {errs:?}");
    let mounted = compiled_app["mountedArtifacts"]
        .as_object()
        .expect("mountedArtifacts map");
    assert!(
        mounted.values().any(|v| v["targetId"] == "custom/lottie"),
        "Flow 3 app.pc must mount newly-created custom/lottie child artifact: {mounted:?}"
    );
}

#[tokio::test]
async fn flow_4_multi_card_mixed_media_shotgun_wave_receives_installed_engines_with_zero_overlap() {
    let designer = Arc::new(ScriptedMixedMediaDesigner::new());
    let (store, sid) = open_mixed_media_session(designer.clone());
    designer.clear_history();

    // Architect streams 3 NDJSON slices with deliberately overlapping coordinates (40,40)
    // to verify zero-overlap frame placement protects HeroCard & FooterBadge!
    designer.set_smart_reply(concat!(
        r##"{"kind":"tokens","summary":"Showcase palette","themeTokens":{"cardBg":"#ffffff"}}"##,
        "\n",
        r#"{"kind":"slice","name":"MetricsCard","role":"KPI card","frame":[40,40,360,220],"brief":"KPI card with revenue"}"#,
        "\n",
        r#"{"kind":"slice","name":"MotionCard","role":"Motion card","frame":[40,40,360,220],"brief":"Motion highlight card"}"#,
        "\n",
        r#"{"kind":"slice","name":"CalloutCard","role":"Callout card","frame":[40,40,360,220],"brief":"Editorial marker callout card"}"#,
        "\n"
    ));

    designer.set_shotgun_worker_replies(vec![
        r#"<div class="p-6 rounded-2xl bg-white border"><h3 class="text-lg font-semibold">Metrics</h3><p class="text-2xl">$148K</p></div>"#.into(),
        r#"<div class="p-6 rounded-2xl bg-white border"><h3 class="text-lg font-semibold">Motion</h3><p>60fps Live</p></div>"#.into(),
        r#"<div class="p-6 rounded-2xl bg-white border"><h3 class="text-lg font-semibold">Callout</h3><p>Highlight Note</p></div>"#.into(),
    ]);

    let (outcome, _snap) = store
        .designer_turn_with_options(
            &sid,
            "Build a 3-card showcase dashboard with a marker callout and lottie hero".into(),
            vec![],
            None,
            None,
            None,
        )
        .await
        .expect("Flow 4 Studio Chat -> Shotgun");

    assert!(
        outcome
            .agent_steps
            .iter()
            .any(|s| s["action"] == "dotwork_shotgun"),
        "Flow 4 multi-card showcase must auto-route to Shotgun: {outcome:?}"
    );
    assert_eq!(
        designer.smart_calls.load(Ordering::SeqCst),
        1,
        "1 Architect call"
    );
    assert_eq!(
        designer.fast_calls.load(Ordering::SeqCst),
        3,
        "3 parallel fast-tier worker calls"
    );

    // Architect prompt MUST include the installed mixed-media engines line!
    let calls = designer.recorded.lock().clone();
    let arch_call = calls.iter().find(|c| c.tier == "smart").expect("architect call");
    assert!(
        arch_call.user.contains("Installed mixed-media engines:")
            && arch_call.user.contains("custom/lottie")
            && arch_call.user.contains("custom/marker"),
        "Shotgun Architect must know installed mixed-media engines: {}",
        arch_call.user
    );

    // Verify all 5 components exist (2 original + 3 new) and ZERO frames overlap!
    let app_src = store.read_pc_file(&sid, "app.pc").expect("read app.pc").unwrap();
    let doc = paperclip::parse_document(&app_src, "app.pc").expect("parse app.pc");
    let frames: Vec<(String, f64, f64, f64, f64)> = doc
        .components
        .iter()
        .filter_map(|c| {
            let ann = c.doc.as_ref().and_then(|d| d.annotation("frame"))?;
            let get = |k: &str, default: f64| -> f64 {
                ann.args
                    .iter()
                    .find(|a| a.name.as_deref() == Some(k))
                    .and_then(|a| a.value.as_f64())
                    .unwrap_or(default)
            };
            Some((
                c.name.clone(),
                get("x", 40.0),
                get("y", 40.0),
                get("width", 400.0),
                get("height", 300.0),
            ))
        })
        .collect();
    assert_eq!(
        frames.len(),
        5,
        "Expected 2 existing + 3 new framed components, got: {frames:?}"
    );
    for i in 0..frames.len() {
        for j in (i + 1)..frames.len() {
            let (ref na, ax, ay, aw, ah) = frames[i];
            let (ref nb, bx, by, bw, bh) = frames[j];
            let overlaps = ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by;
            assert!(
                !overlaps,
                "Artboards `{na}` ({ax},{ay},{aw}x{ah}) and `{nb}` ({bx},{by},{bw}x{bh}) must NOT overlap!"
            );
        }
    }
}
