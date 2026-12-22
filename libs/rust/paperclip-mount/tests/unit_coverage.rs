//! Focused unit tests for `paperclip-mount` covering `.pcm` mount compilation,
//! slot/list/scrollport/variant bindings, error diagnostics, and `binding.evidence.v1` emission.

use paperclip_mount::{
    compile_pcm, compile_pcm_verified, compile_pcm_verified_with_imports,
    render_binding_evidence_json, CompileError, CompileOptions, ManifestSource, PcmSource,
    TargetKind, BINDING_EVIDENCE_PRODUCER, BINDING_EVIDENCE_SCHEMA,
};
use serde_json::{json, Value};

fn src(path: &str, value: &Value) -> ManifestSource {
    ManifestSource::new(path, serde_json::to_vec(value).expect("serialize manifest"))
}

fn base_ui_manifest() -> Value {
    json!({
        "schema": "ui.manifest.v1",
        "components": {
            "AppShell": {
                "ports": {
                    "title": { "kind": "prop" },
                    "subtitle": { "kind": "prop" },
                    "sidebar": { "kind": "slot" },
                    "banner": { "kind": "slot" },
                    "editor": { "kind": "slot" },
                    "items": { "kind": "slot" },
                    "preview": { "kind": "slot" },
                    "timeline": { "kind": "slot" },
                    "submit": { "kind": "signal", "required": true },
                    "refresh": { "kind": "signal", "required": false },
                    "deleteAll": { "kind": "signal", "required": false }
                }
            },
            "SidebarPanel": {
                "ports": {
                    "heading": { "kind": "prop" }
                }
            },
            "AlertBanner": {
                "ports": {
                    "message": { "kind": "prop" },
                    "dismiss": { "kind": "signal", "required": true }
                }
            },
            "RowCard": {
                "ports": {
                    "label": { "kind": "prop" },
                    "select": { "kind": "signal", "required": false }
                }
            },
            "HeaderRow": {
                "ports": {
                    "heading": { "kind": "prop" }
                }
            },
            "TextPreview": {
                "ports": {
                    "body": { "kind": "prop" }
                }
            },
            "EmptyPreview": {
                "ports": {
                    "hint": { "kind": "prop" }
                }
            }
        }
    })
}

fn base_machine_manifest() -> Value {
    json!({
        "schema": "machine.manifest.v1",
        "context": "workspace",
        "machines": { "flow": { "states": ["idle", "active"] } },
        "types": {
            "Entry": {
                "kind": "struct",
                "fields": { "id": "string", "label": "string" }
            },
            "FeedRow": {
                "kind": "union",
                "discriminant": "kind",
                "variants": {
                    "header": { "id": "string", "heading": "string" },
                    "entry": { "id": "string", "label": "string" }
                }
            },
            "PreviewState": {
                "kind": "union",
                "discriminant": "kind",
                "variants": {
                    "text": { "body": "string" },
                    "empty": { "hint": "string" }
                }
            }
        },
        "views": {
            "ui": {
                "fields": {
                    "title": "string",
                    "subtitle": "string",
                    "sidebarHeading": "string",
                    "showBanner": "bool",
                    "bannerMessage": "string",
                    "richDoc": "string",
                    "entries": "Entry[]",
                    "feedRows": "FeedRow[]",
                    "preview": "PreviewState",
                    "scopeKey": "string",
                    "snapSeq": "number",
                    "smoothSeq": "number",
                    "anchorId": "string",
                    "resetSeq": "number"
                }
            }
        },
        "in_facts": [
            { "name": "submit", "fields": {}, "privileged": false },
            { "name": "refresh", "fields": {}, "privileged": false },
            { "name": "deleteAll", "fields": {}, "privileged": true },
            { "name": "dismissBanner", "fields": {}, "privileged": false },
            { "name": "selectEntry", "fields": { "id": "string" }, "privileged": false },
            { "name": "timelineScrolled", "fields": {}, "privileged": false }
        ]
    })
}

#[test]
fn basic_mount_compilation_emits_strict_react_and_dom_targets() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title | trimLabel
  subtitle <- ui.subtitle
  on submit -> submit
}
"#;

    let react = compile_pcm_verified(
        pcm,
        "AppShell.pcm",
        std::slice::from_ref(&ui),
        std::slice::from_ref(&mach),
        TargetKind::React,
    )
    .expect("React compile");
    assert!(react.code.contains("export function AppShellMount"));
    assert!(react.code.contains("trimLabel"));
    assert!(!react.code.contains(": any"));

    let dom = paperclip_mount::compile_pcm_verified_with_runtime(
        pcm,
        "AppShell.pcm",
        &[ui],
        &[mach],
        TargetKind::Dom,
        Some("@acme/pc-dom"),
    )
    .expect("DOM compile");
    assert!(dom.code.contains("from \"@acme/pc-dom\""));
    assert!(dom.code.contains("export function mountAppShell"));
    assert!(!dom.code.contains(": any"));
}

#[test]
fn slot_submount_when_conditional_and_extern_adapter_bindings() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit

  mount SidebarPanel at sidebar {
    heading <- ui.sidebarHeading
  }

  when ui.showBanner mount AlertBanner at banner {
    message <- ui.bannerMessage
    on dismiss -> dismissBanner
  }

  slot editor extern "@acme/rich-editor/Surface" (from: ui.richDoc | normalizeDoc)
}
"#;

    let out = compile_pcm_verified(
        pcm,
        "Slots.pcm",
        &[ui],
        &[mach],
        TargetKind::Dom,
    )
    .expect("slot bindings compile");

    let ev = &out.evidences[0];
    assert!(
        ev.mounted_instances
            .iter()
            .any(|m| m.component == "SidebarPanel"),
        "expected SidebarPanel in mounted_instances"
    );
    assert!(
        ev.mounted_instances
            .iter()
            .any(|m| m.component == "AlertBanner"),
        "expected AlertBanner in mounted_instances"
    );
    let ext_edge = ev
        .edges
        .iter()
        .find(|e| e.extern_adapter.as_deref() == Some("@acme/rich-editor/Surface"))
        .expect("extern slot edge");
    assert_eq!(ext_edge.transforms, vec!["normalizeDoc"]);
}

#[test]
fn list_each_inline_and_virtual_pinned_bindings() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit

  each items <- ui.entries (key: id) => RowCard {
    label <- item.label
    on select -> selectEntry(id: item.id)
  }

  each timeline <- ui.feedRows (key: id, virtual, pin: header) match kind {
    header => HeaderRow {
      heading <- item.heading
    }
    entry => RowCard {
      label <- item.label
    }
  }
}
"#;

    let out = compile_pcm_verified(pcm, "Lists.pcm", &[ui], &[mach], TargetKind::Dom)
        .expect("list bindings compile");

    let mount = &out.mounts[0];
    assert_eq!(mount.each_blocks.len(), 2);
    assert!(!mount.each_blocks[0].is_virtual);
    assert!(mount.each_blocks[1].is_virtual);
    assert_eq!(mount.each_blocks[1].pin_variants, vec!["header"]);

    let ev = &out.evidences[0];
    assert!(ev.mounted_instances.iter().any(|m| m.component == "HeaderRow"));
    assert!(ev.mounted_instances.iter().any(|m| m.component == "RowCard"));
}

#[test]
fn variant_match_mount_at_slot_compiles_all_union_arms() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit

  match ui.preview.kind at preview {
    text => mount TextPreview {
      body <- ui.preview.body
    }
    empty => mount EmptyPreview {
      hint <- ui.preview.hint
    }
  }
}
"#;

    let react = compile_pcm_verified(
        pcm,
        "VariantMatch.pcm",
        std::slice::from_ref(&ui),
        std::slice::from_ref(&mach),
        TargetKind::React,
    )
    .expect("React match mount");
    let dom = compile_pcm_verified(pcm, "VariantMatch.pcm", &[ui], &[mach], TargetKind::Dom)
        .expect("DOM match mount");

    assert_eq!(react.mounts[0].match_mounts.len(), 1);
    assert_eq!(react.mounts[0].match_mounts[0].arms.len(), 2);
    assert!(dom.code.contains("TextPreview"));
    assert!(dom.code.contains("EmptyPreview"));
    assert!(
        dom.evidences[0]
            .mounted_instances
            .iter()
            .any(|m| m.component == "TextPreview")
    );
    assert!(
        dom.evidences[0]
            .mounted_instances
            .iter()
            .any(|m| m.component == "EmptyPreview")
    );
}

#[test]
fn scrollport_binding_wires_all_options_and_emits_scroll_evidence_edges() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit

  scroll timeline {
    pin: "bottom"
    reveal: "selected"
    scope: ui.scopeKey
    snap: ui.snapSeq
    smooth: ui.smoothSeq
    anchor: ui.anchorId
    reset: ui.resetSeq
    on away -> timelineScrolled
  }
}
"#;

    let out = compile_pcm_verified(pcm, "Scroll.pcm", &[ui], &[mach], TargetKind::Dom)
        .expect("scrollport compile");

    let sb = &out.mounts[0].scroll_binds;
    assert_eq!(sb.len(), 1);
    assert_eq!(sb[0].slot, "timeline");
    assert_eq!(sb[0].pin.as_deref(), Some("bottom"));
    assert_eq!(sb[0].reveal.as_deref(), Some("selected"));
    assert_eq!(sb[0].on_away.as_deref(), Some("timelineScrolled"));

    let ev = &out.evidences[0];
    for field in ["scope", "snap", "smooth", "anchor", "reset"] {
        let target = format!("AppShell.timeline.scroll.{field}");
        assert!(
            ev.edges.iter().any(|e| e.kind == "prop" && e.to == target),
            "missing scroll prop edge for {target}"
        );
    }
    assert!(
        ev.edges
            .iter()
            .any(|e| e.kind == "signal"
                && e.from == "AppShell.timeline.scroll.away"
                && e.to == "workspace.timelineScrolled"),
        "missing scroll away signal edge"
    );
}

#[test]
fn scrollport_diagnostics_catch_duplicate_invalid_options_and_unknown_fact() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit

  scroll timeline {
    pin: "top"
    reveal: "hover"
    on away -> nonExistentFact
  }
  scroll timeline {
    pin: "bottom"
  }
}
"#;

    let err = compile_pcm_verified(pcm, "BadScroll.pcm", &[ui], &[mach], TargetKind::Dom)
        .expect_err("invalid scrollport should fail");
    let CompileError::Resolve(diags) = err else {
        panic!("expected Resolve error, got: {err:?}");
    };
    let codes: Vec<&str> = diags.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"PCM-DUPLICATE-SCROLL"), "got {codes:?}");
    assert!(codes.contains(&"PCM-INVALID-SCROLL-OPTION"), "got {codes:?}");
    assert!(codes.contains(&"PCM-UNKNOWN-FACT"), "got {codes:?}");
}

#[test]
fn error_diagnostics_cover_parse_manifest_and_port_kind_mismatches() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());

    // 1. Parse error
    let parse_err = compile_pcm_verified(
        "mount AppShell to workspace.flow { title <- ",
        "BadSyntax.pcm",
        std::slice::from_ref(&ui),
        std::slice::from_ref(&mach),
        TargetKind::React,
    )
    .expect_err("syntax error");
    assert!(matches!(parse_err, CompileError::Parse(_)));

    // 2. Malformed manifest JSON
    let bad_manifest = ManifestSource::new("broken.json", b"{not valid json".to_vec());
    let man_err = compile_pcm_verified(
        "mount AppShell to workspace.flow { title <- ui.title }",
        "App.pcm",
        &[bad_manifest],
        std::slice::from_ref(&mach),
        TargetKind::React,
    )
    .expect_err("bad manifest json");
    assert!(matches!(man_err, CompileError::Manifest(_)));

    // 3. Port kind mismatch (binding prop to slot port) + unknown view field
    let pcm_bad_ports = r#"
mount AppShell to workspace.flow {
  sidebar <- ui.title
  title <- ui.doesNotExist
  on submit -> submit
}
"#;
    let res_err = compile_pcm_verified(pcm_bad_ports, "BadPorts.pcm", &[ui], &[mach], TargetKind::React)
        .expect_err("port kind mismatch");
    let CompileError::Resolve(diags) = res_err else {
        panic!("expected Resolve diagnostics, got: {res_err:?}");
    };
    assert!(
        diags.len() >= 2,
        "expected >= 2 diagnostics for slot-as-prop and unknown view field, got: {diags:?}"
    );
}

#[test]
fn imported_submount_fragment_hashes_provenance_and_rejects_path_escape() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());

    let root = PcmSource::new(
        "screens/AppShell.pcm",
        r#"
import "./sidebar.pcm" as SidebarFragment

mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit
  mount SidebarFragment at sidebar
}
"#,
    );
    let frag = PcmSource::new(
        "screens/sidebar.pcm",
        r#"
submount SidebarFragment: SidebarPanel to workspace {
  heading <- ui.sidebarHeading
}
"#,
    );

    let out = compile_pcm_verified_with_imports(
        &root,
        &[frag],
        std::slice::from_ref(&ui),
        std::slice::from_ref(&mach),
        TargetKind::Dom,
        None,
    )
    .expect("imported submount compiles");

    let inputs = &out.evidences[0].provenance.inputs;
    assert!(
        inputs.iter().any(|p| p.path == "screens/AppShell.pcm"),
        "root pcm missing from provenance.inputs"
    );
    assert!(
        inputs.iter().any(|p| p.path == "screens/sidebar.pcm"),
        "imported fragment missing from provenance.inputs"
    );

    // Path traversal outside workspace root must be rejected with PCM-IMPORT-ESCAPE
    let bad_frag = PcmSource::new("../outside.pcm", "submount X for SidebarPanel {}");
    let escape_err = compile_pcm_verified_with_imports(
        &root,
        &[bad_frag],
        &[ui],
        &[mach],
        TargetKind::Dom,
        None,
    )
    .expect_err("path escape must fail");
    let CompileError::Resolve(diags) = escape_err else {
        panic!("expected Resolve error, got: {escape_err:?}");
    };
    assert_eq!(diags[0].code, "PCM-IMPORT-ESCAPE");
}

#[test]
fn binding_evidence_v1_contract_verified_vs_unverified_and_output_provenance() {
    let ui_val = base_ui_manifest();
    let mach_val = base_machine_manifest();
    let ui = src("ui.manifest.v1.json", &ui_val);
    let mach = src("machine.manifest.v1.json", &mach_val);
    let pcm = r#"
mount AppShell to workspace.flow {
  title <- ui.title
  on submit -> submit
}
"#;

    let mut verified = compile_pcm_verified(
        pcm,
        "AppShell.pcm",
        &[ui],
        &[mach],
        TargetKind::React,
    )
    .expect("verified compile");
    verified.record_output_provenance("dist/AppShell.mount.tsx");

    let ev = &verified.evidences[0];
    assert_eq!(ev.schema, BINDING_EVIDENCE_SCHEMA);
    assert_eq!(ev.producer, BINDING_EVIDENCE_PRODUCER);
    assert_eq!(ev.source, "AppShell.pcm");
    assert_eq!(ev.component, "AppShell");
    assert_eq!(ev.target, "react");
    assert!(ev.complete, "verified compile must mark complete: true");
    assert_eq!(ev.provenance.inputs.len(), 3);
    assert!(ev.provenance.inputs.iter().all(|i| i.sha256.starts_with("sha256:")));
    assert_eq!(ev.provenance.outputs.len(), 1);
    assert_eq!(ev.provenance.outputs[0].path, "dist/AppShell.mount.tsx");

    let rendered = render_binding_evidence_json(ev).expect("render json");
    let parsed: Value = serde_json::from_str(&rendered).expect("valid json");
    assert_eq!(parsed["schema"], "binding.evidence.v1");
    assert_eq!(parsed["complete"], true);

    // Unverified compile_pcm (pre-parsed Value without raw manifest bytes) MUST emit complete: false
    let unverified = compile_pcm(
        pcm,
        &[ui_val],
        &[mach_val],
        &CompileOptions {
            pcm_path: "AppShell.pcm".into(),
            target: TargetKind::React,
            extra_provenance: Vec::new(),
        },
    )
    .expect("unverified compile");
    assert!(!unverified.evidences[0].complete);
}

#[test]
fn wildcard_prop_and_signal_expansion_flags_privileged_facts() {
    let ui = src("ui.manifest.v1.json", &base_ui_manifest());
    let mach = src("machine.manifest.v1.json", &base_machine_manifest());
    let pcm = r#"
mount AppShell to workspace.flow {
  bind ui.*
  on * -> *
}
"#;

    let out = compile_pcm_verified(pcm, "Wildcard.pcm", &[ui], &[mach], TargetKind::React)
        .expect("wildcard compile");
    let ev = &out.evidences[0];

    // Wildcard prop binding expanded title and subtitle
    assert!(
        ev.edges
            .iter()
            .any(|e| e.kind == "prop" && e.to == "AppShell.title" && e.wildcard)
    );
    assert!(
        ev.edges
            .iter()
            .any(|e| e.kind == "prop" && e.to == "AppShell.subtitle" && e.wildcard)
    );

    // Wildcard signal binding expanded privileged `deleteAll` and tagged `privileged: true`
    let priv_edge = ev
        .edges
        .iter()
        .find(|e| e.kind == "signal" && e.to == "workspace.deleteAll")
        .expect("privileged wildcard signal edge");
    assert!(priv_edge.wildcard);
    assert!(priv_edge.privileged);

    let safe_edge = ev
        .edges
        .iter()
        .find(|e| e.kind == "signal" && e.to == "workspace.refresh")
        .expect("non-privileged wildcard signal edge");
    assert!(safe_edge.wildcard);
    assert!(!safe_edge.privileged);
}
