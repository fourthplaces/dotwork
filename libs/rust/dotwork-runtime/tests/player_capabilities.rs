//! Section 7, crack 1 (docs/skin-dsl-and-springs.md): the capabilities a `.dotwork` needs a player
//! to have. These are read from the top-level declaration, the emitted recipe and the runtime class.
//! The tests cover malformed declarations and words this build doesn't know, and what a native
//! host shows instead of a bundle it can't run (its poster, plus what's missing). They also cover
//! how a host that runs more (the web, through WASM) asks for it, and how bundles from before the
//! declaration keep loading as they did.

mod recipe;

use dotwork_runtime::player::{
    Capability, DotworkBundle, ErrorKind, Player, PlayerError, PlayerOptions, RequiredCapabilities, CAPABILITIES_KEY,
    NATIVE_CAPABILITIES,
};
use dotwork_runtime::schema::{bundle_skin_from_json, Baked, RuntimeClass, SkinConfig, DOTWORK_FORMAT, DOTWORK_VERSION};
use recipe::harbor_bundle;
use serde_json::{json, Map, Value};

/// A web host with the JS Brushwork engine and a sandboxed frame.
const WEB: &[Capability] = &[Capability::Wgsl, Capability::BrushworkGpu, Capability::BrushworkJs, Capability::WebFrame];

fn typed(b: &Value) -> DotworkBundle {
    DotworkBundle::from_json(&b.to_string()).expect("a .dotwork")
}

#[track_caller]
fn required(b: &Value) -> RequiredCapabilities {
    typed(b).required_capabilities().expect("its capabilities read")
}

fn needs(capabilities: &[Capability], declared: bool) -> RequiredCapabilities {
    RequiredCapabilities { capabilities: capabilities.to_vec(), declared }
}

fn load(b: &Value) -> Result<Player, PlayerError> {
    Player::from_json(&b.to_string(), PlayerOptions::default())
}

fn with_poster(mut b: Value) -> Value {
    b["baked"]["assets"] = json!({"poster": {"mimeType": "image/webp", "hash": "poster-content-hash", "chunk": "poster.webp"}});
    b["baked"]["poster"] = json!("poster");
    b
}

/// Harbor (two live wgsl passes, `sandboxed-gpu`) with a poster, declaring `capabilities`.
fn declaring(capabilities: Value) -> Value {
    let mut b = with_poster(harbor_bundle());
    b[CAPABILITIES_KEY] = capabilities;
    b
}

fn push_pass(b: &mut Value, pass: Value) {
    b["skin"]["recipe"]["passes"].as_array_mut().expect("passes").push(pass);
}

#[test]
fn an_emitted_recipe_says_what_a_player_needs() {
    // Harbor's recipe as the export pipeline emits it: an ml prepare pass and two live wgsl passes.
    assert_eq!(required(&harbor_bundle()), needs(&[Capability::Wgsl], false));

    // A skin lowered by the schema. Its recipe lists brushwork-js, and only the skin can say which
    // Brushwork a brushwork pass needs.
    let raw = json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "painted",
        "name": "Painted",
        "capabilities": ["brushwork-js", "wgsl"],
        "passes": [
            {"id": "strokes", "kind": "brushwork"},
            {"id": "glaze", "kind": "wgsl", "entry": "glaze.wgsl"}
        ],
        "edges": [{"from": "strokes.out", "to": "glaze.paint"}],
        "output": "glaze.out"
    })
    .to_string();
    // A builder from before the declaration: nothing in `unknown`.
    let mut bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class: RuntimeClass::Brushwork,
        skin_hash: "painted".to_string(),
        skin: bundle_skin_from_json(&raw).expect("the skin lowers"),
        portable_gpu: None,
        config: SkinConfig::default(),
        baked: Baked::default(),
        capabilities: None,
        scripts: Vec::new(),
        receipt: None,
        unknown: Map::new(),
    };
    let needed = bundle.required_capabilities().expect("its capabilities read");
    assert_eq!(needed, needs(&[Capability::Wgsl, Capability::BrushworkJs], false));
    assert_eq!(needed.missing(NATIVE_CAPABILITIES), [Capability::BrushworkJs]);
    assert!(needed.missing(WEB).is_empty());

    // The exporter declares it. The list sits at the top level in canonical order and reads back.
    bundle.set_capabilities(&needed.capabilities);
    assert_eq!(bundle.capabilities, Some(json!(["wgsl", "brushwork-js"])));
    let back = DotworkBundle::from_json(&bundle.to_json()).expect("it reads back");
    assert_eq!(back.declared_capabilities().expect("well formed"), Some(vec![Capability::Wgsl, Capability::BrushworkJs]));
    assert_eq!(back.required_capabilities().expect("read"), needs(&[Capability::Wgsl, Capability::BrushworkJs], true));

    // A web-frame pass in the recipe needs web-frame, whatever the runtime class says.
    let mut framed = harbor_bundle();
    push_pass(&mut framed, json!({"id": "page", "kind": "web-frame", "entry": "page.html"}));
    assert_eq!(required(&framed), needs(&[Capability::Wgsl, Capability::WebFrame], false));
    assert_eq!(load(&framed).expect_err("a web-frame pass").kind, ErrorKind::UnsupportedRuntime);

    // A recipe that doesn't read can't say what it needs.
    let mut unread = harbor_bundle();
    unread["skin"]["recipe"]["passes"][1]["colour"] = json!("teal");
    let e = typed(&unread).required_capabilities().expect_err("unread");
    assert!(e.to_string().starts_with("The skin's recipe doesn't read"), "{e}");
}

#[test]
fn malformed_declarations_are_refused_and_unknown_words_are_needed() {
    for (written, says) in [
        (json!("wgsl"), "are a word, not a list"),
        (json!({"wgsl": true}), "are an object, not a list"),
        (json!(true), "are true or false, not a list"),
        (json!(["wgsl", 3]), "include a number, which isn't a capability"),
        (json!(["wgsl", ""]), "include an empty word, which isn't a capability"),
        (json!([null]), "include null, which isn't a capability"),
    ] {
        let b = declaring(written.clone());
        let bundle = typed(&b);
        let message = bundle.required_capabilities().expect_err("malformed").to_string();
        assert!(message.starts_with("The bundle's capabilities ") && message.contains(says), "{written}: {message}");
        assert!(bundle.problems().contains(&message), "{written}: the bundle isn't closed");
        let refused = Player::preflight(&bundle, NATIVE_CAPABILITIES).expect_err("malformed");
        assert_eq!((refused.kind, refused.message.as_str()), (ErrorKind::InvalidBundle, message.as_str()));
        assert_eq!(load(&b).expect_err("malformed").kind, ErrorKind::InvalidBundle);
        let web = Player::from_json_supporting(&b.to_string(), PlayerOptions::default(), WEB);
        assert_eq!(web.expect_err("malformed").kind, ErrorKind::InvalidBundle);
    }

    // `null` declares nothing, like a bundle from before the declaration.
    assert_eq!(required(&declaring(Value::Null)), needs(&[Capability::Wgsl], false));
    assert!(load(&declaring(Value::Null)).is_ok());
    assert!(typed(&declaring(Value::Null)).problems().is_empty());

    // A word this build doesn't know is still needed. A host lacks it unless it names it.
    let holo = Capability::from("holo-cube");
    assert_eq!(holo, Capability::Other("holo-cube".to_string()));
    let b = declaring(json!(["holo-cube", "wgsl", "holo-cube"]));
    assert_eq!(required(&b), needs(&[Capability::Wgsl, holo.clone()], true));
    assert!(typed(&b).problems().is_empty(), "a newer word isn't a broken bundle");
    let bundle = typed(&b);
    assert_eq!(Player::preflight(&bundle, NATIVE_CAPABILITIES).expect("reads").missing.as_slice(), std::slice::from_ref(&holo));
    let refused = load(&b).expect_err("holo-cube");
    assert_eq!(refused.kind, ErrorKind::UnsupportedRuntime);
    assert!(refused.message.contains("needs holo-cube"), "{}", refused.message);
    let host = [Capability::Wgsl, holo];
    assert!(Player::from_json_supporting(&b.to_string(), PlayerOptions::default(), &host).is_ok());

    // Declared words come out once each, in canonical order.
    let b = declaring(json!(["web-frame", "brushwork-gpu", "wgsl", "brushwork-gpu"]));
    assert_eq!(required(&b), needs(&[Capability::Wgsl, Capability::BrushworkGpu, Capability::WebFrame], true));

    // A declaration that leaves out what the recipe or runtime class needs doesn't hide it.
    assert_eq!(required(&declaring(json!([]))), needs(&[Capability::Wgsl], true));
    let mut web = declaring(json!(["wgsl"]));
    web["runtimeClass"] = json!("web-frame");
    assert_eq!(required(&web), needs(&[Capability::Wgsl, Capability::WebFrame], true));
    assert_eq!(load(&web).expect_err("web-frame").kind, ErrorKind::UnsupportedRuntime);
}

#[test]
fn a_native_host_shows_the_poster_for_what_it_cannot_run() {
    let b = declaring(json!(["wgsl", "brushwork-js"]));
    let bundle = typed(&b);
    let preflight = Player::preflight(&bundle, NATIVE_CAPABILITIES).expect("reads");
    assert!(!preflight.playable());
    assert_eq!(preflight.required, needs(&[Capability::Wgsl, Capability::BrushworkJs], true));
    assert_eq!(preflight.missing, [Capability::BrushworkJs]);
    let (key, poster) = preflight.poster.expect("a poster");
    assert_eq!((key, poster.mime_type.as_str(), poster.chunk.as_deref()), ("poster", "image/webp", Some("poster.webp")));

    // Every native entry refuses it the same way, before anything else is checked.
    for refused in [
        Player::from_dotwork(bundle.clone(), PlayerOptions::default()).expect_err("native"),
        Player::from_json(&b.to_string(), PlayerOptions::default()).expect_err("native"),
        Player::from_bytes(b.to_string().as_bytes(), PlayerOptions::default()).expect_err("native"),
    ] {
        assert_eq!((refused.kind, refused.kind.code()), (ErrorKind::UnsupportedRuntime, 2));
        assert!(refused.message.contains("needs brushwork-js") && refused.message.contains("poster"), "{}", refused.message);
    }

    // A web-frame bundle with no declaration: its runtime class says what it needs.
    let mut web = with_poster(harbor_bundle());
    web["runtimeClass"] = json!("web-frame");
    let web_bundle = typed(&web);
    let preflight = Player::preflight(&web_bundle, NATIVE_CAPABILITIES).expect("reads");
    assert_eq!(preflight.required, needs(&[Capability::Wgsl, Capability::WebFrame], false));
    assert_eq!(preflight.missing, [Capability::WebFrame]);
    assert_eq!(preflight.poster.map(|(key, _)| key), Some("poster"));
    let refused = load(&web).expect_err("web-frame");
    assert_eq!(refused.kind, ErrorKind::UnsupportedRuntime);
    assert!(refused.message.contains("needs web-frame") && refused.message.contains("sandboxed web view"), "{}", refused.message);

    // A bundle without a poster still says what's missing.
    let mut bare = declaring(json!(["brushwork-js"]));
    bare["baked"].as_object_mut().expect("baked").remove("poster");
    let bare = typed(&bare);
    let preflight = Player::preflight(&bare, NATIVE_CAPABILITIES).expect("reads");
    assert_eq!(preflight.missing, [Capability::BrushworkJs]);
    assert_eq!(preflight.poster, None);

    // A bundle a native host can play: nothing missing, and the poster is there for frame 0.
    let harbor = typed(&with_poster(harbor_bundle()));
    let preflight = Player::preflight(&harbor, NATIVE_CAPABILITIES).expect("reads");
    assert!(preflight.playable());
    assert_eq!(preflight.poster.map(|(key, _)| key), Some("poster"));
}

#[test]
fn a_host_that_runs_more_asks_for_it() {
    let options = PlayerOptions::default();
    let mut painted = declaring(json!(["wgsl", "brushwork-js"]));
    painted["runtimeClass"] = json!("brushwork");
    push_pass(&mut painted, json!({"id": "strokes", "kind": "brushwork"}));
    let mut p = Player::from_dotwork_supporting(typed(&painted), options, WEB).expect("the web runs brushwork-js");
    assert_eq!(p.runtime_class(), "brushwork");
    assert!(p.poster().is_some());
    assert_eq!(p.frame().passes.len(), 2, "the player evaluates the document; the host draws the strokes");
    let brushwork = [Capability::Wgsl, Capability::BrushworkJs];
    assert!(Player::from_bytes_supporting(painted.to_string().as_bytes(), options, &brushwork).is_ok());

    // A host without a sandboxed frame still refuses a web-frame bundle.
    let mut web = with_poster(harbor_bundle());
    web["runtimeClass"] = json!("web-frame");
    let refused = Player::from_json_supporting(&web.to_string(), options, &brushwork).expect_err("no frame");
    assert_eq!(refused.kind, ErrorKind::UnsupportedRuntime);
    let mut p = Player::from_json_supporting(&web.to_string(), options, WEB).expect("the web mounts a sandboxed frame");
    assert_eq!(p.runtime_class(), "web-frame");
    assert_eq!(p.frame().passes.len(), 2);

    // Or the host routes on the preflight itself.
    let bundle = typed(&web);
    let preflight = Player::preflight(&bundle, WEB).expect("reads");
    assert!(preflight.playable());
    assert!(preflight.required.capabilities.contains(&Capability::WebFrame));
}

#[test]
fn bundles_from_before_the_declaration_load_as_they_did() {
    // An older caller's options, written out in full.
    let options = PlayerOptions { sweet_guard: true, max_scale: 2.0, history_secs: None };

    // No declaration and no recipe: the runtime class says.
    let mut legacy = harbor_bundle();
    legacy["skin"].as_object_mut().expect("skin").remove("recipe");
    legacy["baked"]["shaders"] = json!({});
    assert_eq!(required(&legacy), needs(&[Capability::Wgsl], false));
    assert_eq!(typed(&legacy).declared_capabilities().expect("absent"), None);
    assert!(Player::from_json(&legacy.to_string(), options).is_ok());
    assert!(Player::from_dotwork(typed(&legacy), options).is_ok());

    let mut web = legacy.clone();
    web["runtimeClass"] = json!("web-frame");
    assert_eq!(required(&web), needs(&[Capability::WebFrame], false));
    let refused = Player::from_json(&web.to_string(), options).expect_err("web-frame");
    assert_eq!((refused.kind, refused.kind.code()), (ErrorKind::UnsupportedRuntime, 2));

    // A brushwork bundle doesn't say which Brushwork it needs. So it needs neither, and loads as
    // it did.
    let mut brushwork = legacy.clone();
    brushwork["runtimeClass"] = json!("brushwork");
    assert_eq!(required(&brushwork), needs(&[], false));
    assert!(Player::from_json(&brushwork.to_string(), options).is_ok());

    // The same goes for a recipe's brushwork pass whose skin lists no capabilities. The bundle
    // loads, the canonical frame plays, and the native hot path names the pass it can't draw.
    let mut strokes = harbor_bundle();
    push_pass(&mut strokes, json!({"id": "strokes", "kind": "brushwork"}));
    assert_eq!(required(&strokes), needs(&[Capability::Wgsl], false));
    let mut p = Player::from_json(&strokes.to_string(), options).expect("loads");
    assert_eq!(p.frame_passes().expect_err("brushwork").kind, ErrorKind::UnsupportedRuntime);
    assert_eq!(p.frame().passes.len(), 2);
}
