//! End-to-end integration tests for first-class Paperclip packages & module loading (T37):
//! - Monorepo workspace symlinks (`@scope/pkg`, extensionless subpaths, symlink deduplication)
//! - Cross-machine deterministic `ModuleId` class & `source_id` hashing
//! - Single-owner multi-file CSS + `@layer pc.base` order-independent `override` precedence
//! - Owner-scoped `tokenPrefix` isolation vs. shared unprefixed theme kits
//! - Published `node_modules` `outDir` emission + `package.json#exports` validation
//! - `graph_mutate` `ReadOnly` guards & bare-specifier preservation on `RenameFile`
//! - O(direct deps) package discovery & `allowed_roots` security boundaries

use std::fs;
use std::path::{Path, PathBuf};

use paperclip::{
    apply_graph_op, DotworkProjectConfig, GraphMutationOp, PackageAccess, PackageFileLoader,
    PcGraph,
};
use paperclip_html::{emit_react_tsx, lower_html_css_with_options, HtmlLowerOptions};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dw_pkg_mod_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn symlink_dir(src: &Path, dst: &Path) {
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p).unwrap();
    }
    std::os::unix::fs::symlink(src, dst).unwrap();
}

#[cfg(unix)]
#[test]
fn monorepo_workspace_symlink_dedup_deterministic_hashes_and_layer_overrides() {
    fn build_monorepo(root: &Path) -> (PathBuf, PathBuf) {
        let kit_root = root.join("packages/mothership-kit");
        let kit_pc = kit_root.join("pc");
        fs::create_dir_all(&kit_pc).unwrap();
        fs::write(
            kit_root.join("package.json"),
            r#"{
  "name": "@mothership/kit",
  "version": "0.2.0",
  "paperclip": { "dir": "pc" },
  "exports": {
    ".": "./src/index.ts",
    "./pc/*": "./pc/*"
  }
}"#,
        )
        .unwrap();
        fs::write(
            kit_pc.join("theme.pc"),
            r#"target html
public token surface = #faf9f6
public token accent = #3a7d5c
"#,
        )
        .unwrap();
        fs::write(
            kit_pc.join("buttons.pc"),
            r#"target html
import "./theme.pc" as theme

public component KitButton {
  variant kind = primary | secondary
  render button root {
    style {
      background: theme.surface
      padding: 8px
    }
    style variant primary {
      background: theme.accent
    }
    slot children
  }
}
"#,
        )
        .unwrap();

        let app_root = root.join("apps/desktop");
        let app_ui = app_root.join("src/ui");
        fs::create_dir_all(&app_ui).unwrap();
        fs::write(
            app_root.join("package.json"),
            r#"{
  "name": "@mothership/desktop",
  "dependencies": {
    "@mothership/kit": "workspace:*"
  }
}"#,
        )
        .unwrap();
        symlink_dir(&kit_root, &app_root.join("node_modules/@mothership/kit"));

        let chat_pc = app_ui.join("chat.pc");
        fs::write(
            &chat_pc,
            r#"target html
import "@mothership/kit/theme" as kitTheme
import "@mothership/kit/buttons" as buttons

public component SendButton {
  render buttons.KitButton(kind: "primary") {
    override root {
      style {
        minWidth: 72px
        background: kitTheme.surface
      }
    }
    text "Send"
  }
}
"#,
        )
        .unwrap();
        (kit_pc.join("buttons.pc"), chat_pc)
    }

    let root_a = temp_dir("machine_a");
    let root_b = temp_dir("machine_b");
    let (kit_buttons_a, chat_a) = build_monorepo(&root_a);
    let (kit_buttons_b, chat_b) = build_monorepo(&root_b);

    // 1. Standalone kit compiles on two completely different machine paths must emit IDENTICAL CSS!
    let kit_loader_a = PackageFileLoader::for_path(&kit_buttons_a);
    let kit_loader_b = PackageFileLoader::for_path(&kit_buttons_b);
    let kit_graph_a = PcGraph::load(&kit_buttons_a.to_string_lossy(), &kit_loader_a).unwrap();
    let kit_graph_b = PcGraph::load(&kit_buttons_b.to_string_lossy(), &kit_loader_b).unwrap();

    let multi_opts = HtmlLowerOptions {
        emit_imported_tokens: false,
        emit_imported_component_css: false,
        ..HtmlLowerOptions::default()
    };
    let kit_out_a = lower_html_css_with_options(&kit_graph_a, &multi_opts).unwrap();
    let kit_out_b = lower_html_css_with_options(&kit_graph_b, &multi_opts).unwrap();
    assert_eq!(
        kit_out_a.css, kit_out_b.css,
        "package CSS hashes must be 100% deterministic across machines"
    );
    assert!(
        !kit_out_a.css.contains("@layer"),
        "base CSS stays unlayered so host element resets (`button {{ ... }}`) never clobber kit styles:\n{}",
        kit_out_a.css
    );

    // 2. Consumer loads via symlinked node_modules/@mothership/kit; theme.pc loaded EXACTLY ONCE!
    let app_loader_a = PackageFileLoader::for_path(&chat_a);
    let app_graph_a = PcGraph::load(&chat_a.to_string_lossy(), &app_loader_a).unwrap();
    assert_eq!(
        app_graph_a.documents.len(),
        3,
        "chat.pc + buttons.pc + theme.pc (deduplicated across symlink & relative import): {:?}",
        app_graph_a.documents.keys().collect::<Vec<_>>()
    );

    let app_out_a = lower_html_css_with_options(&app_graph_a, &multi_opts).unwrap();
    let app_tsx_a = emit_react_tsx(&app_out_a, "./chat.pc.css");

    // Consumer TSX emits clean package imports with zero exports warnings
    assert!(
        app_out_a.imports.iter().all(|i| i.exports_warning.is_none()),
        "wildcard `./pc/*` export should produce zero warnings: {:?}",
        app_out_a.imports
    );
    assert!(
        app_tsx_a.contains(r#"import "@mothership/kit/pc/theme.pc.css";"#),
        "expected package token CSS import in TSX:\n{app_tsx_a}"
    );
    assert!(
        app_tsx_a.contains(r#"import * as buttons from "@mothership/kit/pc/buttons.pc.tsx";"#),
        "expected package component TSX import in TSX:\n{app_tsx_a}"
    );

    // Consumer CSS does NOT duplicate KitButton base padding, and keeps override unlayered!
    assert!(
        !app_out_a.css.contains("padding: 8px"),
        "consumer CSS must not duplicate imported KitButton base styles:\n{}",
        app_out_a.css
    );
    assert!(
        app_out_a.css.contains("min-width: 72px"),
        "consumer override CSS must be emitted:\n{}",
        app_out_a.css
    );
    // Extract KitButton's root class from standalone kit CSS and verify consumer override targets the EXACT same hash!
    let kit_root_class = kit_out_a
        .rules
        .iter()
        .find_map(|r| r.selector.strip_prefix('.'))
        .expect("kit root class");
    let override_rule = app_out_a
        .rules
        .iter()
        .find(|r| r.selector.contains("_pc_inst_"))
        .expect("consumer override rule");
    assert!(
        override_rule.selector.contains(kit_root_class)
            && override_rule.selector.matches("_pc_inst_").count() >= 3,
        "consumer override `{}` must match standalone kit class `{kit_root_class}` with boosted scope specificity",
        override_rule.selector
    );

    // Consumer on machine B produces identical override target class & token var!
    let app_loader_b = PackageFileLoader::for_path(&chat_b);
    let app_graph_b = PcGraph::load(&chat_b.to_string_lossy(), &app_loader_b).unwrap();
    let app_out_b = lower_html_css_with_options(&app_graph_b, &multi_opts).unwrap();
    assert!(app_out_b.css.contains(kit_root_class));
    assert!(app_out_b.css.contains("var(--surface, #faf9f6)"));

    let _ = fs::remove_dir_all(&root_a);
    let _ = fs::remove_dir_all(&root_b);
}

#[test]
fn owner_scoped_token_prefix_isolates_third_party_kits_from_consumer_prefix() {
    let root = temp_dir("token_prefix");
    let kit_root = root.join("node_modules/@acme/charts");
    fs::create_dir_all(kit_root.join("pc")).unwrap();
    fs::write(
        kit_root.join("package.json"),
        r#"{
  "name": "@acme/charts",
  "version": "1.0.0",
  "paperclip": { "dir": "pc", "tokenPrefix": "acme" }
}"#,
    )
    .unwrap();
    fs::write(
        kit_root.join("pc/theme.pc"),
        "target html\npublic token surface = #101418\n",
    )
    .unwrap();

    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("dotwork.toml"),
        "[paperclip]\ntoken_prefix = \"dw\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/tokens.pc"),
        "target html\npublic token surface = #ffffff\n",
    )
    .unwrap();
    let app_pc = root.join("src/page.pc");
    fs::write(
        &app_pc,
        r#"target html
import "./tokens.pc" as appTheme
import "@acme/charts/theme" as chartTheme

public component Page {
  render div root {
    style {
      background: appTheme.surface
      borderColor: chartTheme.surface
    }
  }
}
"#,
    )
    .unwrap();

    let cfg = DotworkProjectConfig::load(&root);
    let loader = PackageFileLoader::from_config(&cfg);
    let graph = PcGraph::load(&app_pc.to_string_lossy(), &loader).unwrap();
    let out = lower_html_css_with_options(
        &graph,
        &HtmlLowerOptions {
            token_prefix: cfg.paperclip.token_prefix.as_deref(),
            emit_imported_tokens: true,
            ..HtmlLowerOptions::default()
        },
    )
    .expect("distinct owner prefixes must never collide");

    assert!(out.css.contains("--dw-surface: #ffffff;"), "CSS:\n{}", out.css);
    assert!(out.css.contains("--acme-surface: #101418;"), "CSS:\n{}", out.css);
    assert!(
        out.css.contains("background: var(--dw-surface, #ffffff);"),
        "CSS:\n{}",
        out.css
    );
    assert!(
        out.css.contains("border-color: var(--acme-surface, #101418);"),
        "CSS:\n{}",
        out.css
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn published_readonly_package_exports_warning_and_graph_mutate_guards() {
    let root = temp_dir("readonly_guard");
    let pkg_root = root.join("node_modules/@acme/ui");
    fs::create_dir_all(pkg_root.join("pc")).unwrap();
    fs::write(
        pkg_root.join("package.json"),
        r#"{
  "name": "@acme/ui",
  "version": "1.2.3",
  "paperclip": { "dir": "pc", "outDir": "dist/pc" },
  "exports": { ".": "./dist/index.js" }
}"#,
    )
    .unwrap();
    fs::write(
        pkg_root.join("pc/buttons.pc"),
        "target html\npublic component AcmeBtn { render button root { text \"Go\" } }\n",
    )
    .unwrap();

    // Non-Paperclip dependency should be skipped by O(direct deps) discovery
    let lodash_root = root.join("node_modules/lodash");
    fs::create_dir_all(&lodash_root).unwrap();
    fs::write(lodash_root.join("package.json"), r#"{"name":"lodash"}"#).unwrap();

    fs::write(
        root.join("package.json"),
        r#"{
  "name": "consumer-app",
  "dependencies": {
    "@acme/ui": "^1.2.3",
    "lodash": "^4.17.21"
  }
}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    let app_pc = root.join("src/chat.pc");
    fs::write(
        &app_pc,
        r#"target html
import "@acme/ui/buttons" as ui

public component Chat {
  render ui.AcmeBtn {}
}
"#,
    )
    .unwrap();

    let loader = PackageFileLoader::for_path(&app_pc);
    // O(direct deps) discovery finds `@acme/ui` and skips `lodash`
    let discovered = loader.discover_direct_packages();
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].name, "@acme/ui");
    assert_eq!(discovered[0].access, PackageAccess::ReadOnly);

    let mut graph = PcGraph::load(&app_pc.to_string_lossy(), &loader).unwrap();
    let out = lower_html_css_with_options(
        &graph,
        &HtmlLowerOptions {
            emit_imported_tokens: false,
            emit_imported_component_css: false,
            ..HtmlLowerOptions::default()
        },
    )
    .unwrap();
    let tsx = emit_react_tsx(&out, "./chat.pc.css");
    assert!(
        tsx.contains(r#"import * as ui from "@acme/ui/dist/pc/buttons.pc.js";"#),
        "published package should emit precompiled outDir JS import:\n{tsx}"
    );
    assert!(
        out.imports[0]
            .exports_warning
            .as_deref()
            .is_some_and(|w| w.contains("./dist/pc/*")),
        "strict exports without ./dist/pc/* should produce actionable warning: {:?}",
        out.imports[0].exports_warning
    );

    // 1. Attempting to rename a component inside ReadOnly @acme/ui MUST fail cleanly
    let pkg_file = graph
        .documents
        .keys()
        .find(|k| k.ends_with("buttons.pc"))
        .unwrap()
        .clone();
    let err = apply_graph_op(
        &mut graph,
        &GraphMutationOp::RenameComponent {
            file: pkg_file,
            old_name: "AcmeBtn".to_string(),
            new_name: "HackedBtn".to_string(),
        },
    )
    .expect_err("mutating read-only node_modules package must be rejected");
    assert_eq!(err.code, "pc.readonly_package");

    // 2. Renaming consumer file preserves bare package specifier `@acme/ui/buttons` intact!
    let from_entry = graph.entry.clone();
    let to_entry = root.join("src/sidebar/chat.pc").to_string_lossy().into_owned();
    apply_graph_op(
        &mut graph,
        &GraphMutationOp::RenameFile {
            from_file: from_entry,
            to_file: to_entry.clone(),
        },
    )
    .expect("renaming consumer file should succeed");
    let moved_doc = graph.documents.get(&graph.entry).unwrap();
    assert_eq!(
        moved_doc.imports[0].path, "@acme/ui/buttons",
        "bare package specifier must never be rewritten to relative ../ paths"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explicit_dotwork_toml_packages_and_allowed_roots_security() {
    let outer = temp_dir("allowed_roots");
    let shared_kit = outer.join("external-kit");
    fs::create_dir_all(shared_kit.join("pc")).unwrap();
    fs::write(
        shared_kit.join("dotwork.toml"),
        "[paperclip.package]\nname = \"@shared/kit\"\ndir = \"pc\"\ntoken_prefix = \"sk\"\n",
    )
    .unwrap();
    fs::write(
        shared_kit.join("pc/badge.pc"),
        "target html\npublic component Badge { render span root { text \"ok\" } }\n",
    )
    .unwrap();

    let app = outer.join("app");
    fs::create_dir_all(app.join("pc")).unwrap();
    fs::write(
        app.join("dotwork.toml"),
        "[paperclip.packages]\n\"@shared/kit\" = \"../external-kit\"\n",
    )
    .unwrap();
    let main_pc = app.join("pc/main.pc");
    fs::write(
        &main_pc,
        "target html\nimport \"@shared/kit/badge\" as kit\npublic component App { render kit.Badge {} }\n",
    )
    .unwrap();

    // Unrestricted config resolves explicit `[paperclip.packages]` cleanly (no package.json!)
    let cfg = DotworkProjectConfig::load(&app);
    let loader = PackageFileLoader::from_config(&cfg);
    let graph = PcGraph::load(&main_pc.to_string_lossy(), &loader).unwrap();
    assert_eq!(graph.documents.len(), 2);

    // Restricted `allowed_roots` limited strictly to `app/` blocks escaping to `../external-kit`
    let restricted = PackageFileLoader::from_config(&cfg).with_allowed_roots(vec![app.clone()]);
    assert!(
        PcGraph::load(&main_pc.to_string_lossy(), &restricted).is_err(),
        "package outside allowed_roots must be blocked"
    );

    let _ = fs::remove_dir_all(&outer);
}

#[test]
fn diamond_dependency_versions_are_import_order_independent() {
    let root = temp_dir("diamond");

    // Top-level @ui/kit@2.0.0
    let kit_v2 = root.join("node_modules/@ui/kit");
    fs::create_dir_all(kit_v2.join("pc")).unwrap();
    fs::write(
        kit_v2.join("package.json"),
        r#"{ "name": "@ui/kit", "version": "2.0.0", "paperclip": { "dir": "pc", "tokenPrefix": "uik2" } }"#,
    )
    .unwrap();
    fs::write(
        kit_v2.join("pc/btn.pc"),
        "target html\npublic token accent = #2222ff\npublic component Btn { render button root { style { background: accent } text \"v2\" } }\n",
    )
    .unwrap();

    // @charts/lib with its own nested node_modules/@ui/kit@1.0.0
    let charts = root.join("node_modules/@charts/lib");
    let kit_v1 = charts.join("node_modules/@ui/kit");
    fs::create_dir_all(charts.join("pc")).unwrap();
    fs::create_dir_all(kit_v1.join("pc")).unwrap();
    fs::write(
        kit_v1.join("package.json"),
        r#"{ "name": "@ui/kit", "version": "1.0.0", "paperclip": { "dir": "pc", "tokenPrefix": "uik1" } }"#,
    )
    .unwrap();
    fs::write(
        kit_v1.join("pc/btn.pc"),
        "target html\npublic token accent = #11aa11\npublic component Btn { render button root { style { background: accent } text \"v1\" } }\n",
    )
    .unwrap();
    fs::write(
        charts.join("package.json"),
        r#"{ "name": "@charts/lib", "version": "1.0.0", "paperclip": { "dir": "pc" } }"#,
    )
    .unwrap();
    fs::write(
        charts.join("pc/chart.pc"),
        "target html\nimport \"@ui/kit/btn\" as k\npublic component Chart { render div root { k.Btn {} } }\n",
    )
    .unwrap();

    fs::create_dir_all(root.join("src")).unwrap();
    let app_ab = root.join("src/app_ab.pc");
    let app_ba = root.join("src/app_ba.pc");
    fs::write(
        &app_ab,
        "target html\nimport \"@ui/kit/btn\" as k2\nimport \"@charts/lib/chart\" as ch\npublic component App { render div root { k2.Btn {} ch.Chart {} } }\n",
    )
    .unwrap();
    fs::write(
        &app_ba,
        "target html\nimport \"@charts/lib/chart\" as ch\nimport \"@ui/kit/btn\" as k2\npublic component App { render div root { k2.Btn {} ch.Chart {} } }\n",
    )
    .unwrap();

    let loader_ab = PackageFileLoader::for_path(&app_ab);
    let loader_ba = PackageFileLoader::for_path(&app_ba);
    let g_ab = PcGraph::load(&app_ab.to_string_lossy(), &loader_ab).unwrap();
    let g_ba = PcGraph::load(&app_ba.to_string_lossy(), &loader_ba).unwrap();

    // Both v1 and v2 btn.pc loaded simultaneously (4 docs: app + chart + kit@1 + kit@2)
    assert_eq!(g_ab.documents.len(), 4);
    assert_eq!(g_ba.documents.len(), 4);

    let ids_ab: std::collections::BTreeSet<String> =
        g_ab.file_module_ids.values().cloned().collect();
    let ids_ba: std::collections::BTreeSet<String> =
        g_ba.file_module_ids.values().cloned().collect();
    assert!(ids_ab.contains("pkg:@ui/kit@1/btn.pc"));
    assert!(ids_ab.contains("pkg:@ui/kit@2/btn.pc"));
    assert!(ids_ba.contains("pkg:@ui/kit@1/btn.pc"));
    assert!(ids_ba.contains("pkg:@ui/kit@2/btn.pc"));

    // Lowering emits distinct class hashes and distinct --uik1-accent / --uik2-accent vars
    let out_ab = lower_html_css_with_options(&g_ab, &HtmlLowerOptions::default()).unwrap();
    let out_ba = lower_html_css_with_options(&g_ba, &HtmlLowerOptions::default()).unwrap();
    assert!(out_ab.css.contains("--uik1-accent: #11aa11;"));
    assert!(out_ab.css.contains("--uik2-accent: #2222ff;"));
    // Both v1 and v2 Btn rules exist in BOTH orders with identical hashes!
    let btn_classes_ab: std::collections::BTreeSet<String> = out_ab
        .rules
        .iter()
        .filter(|r| r.selector.starts_with("._pc_Btn_"))
        .map(|r| r.selector.clone())
        .collect();
    let btn_classes_ba: std::collections::BTreeSet<String> = out_ba
        .rules
        .iter()
        .filter(|r| r.selector.starts_with("._pc_Btn_"))
        .map(|r| r.selector.clone())
        .collect();
    assert_eq!(btn_classes_ab.len(), 2, "v1 and v2 Btn must have distinct class hashes");
    assert_eq!(
        btn_classes_ab, btn_classes_ba,
        "diamond class hashes must be 100% independent of import order"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn three_hop_transitive_packages_style_extends_triggers_and_safe_package_assets() {
    let root = temp_dir("three_hop");
    let kit = root.join("node_modules/@mothership/kit");
    fs::create_dir_all(kit.join("pc")).unwrap();
    fs::create_dir_all(kit.join("assets")).unwrap();
    fs::write(kit.join("assets/brand.woff2"), b"fake-woff2-bytes").unwrap();
    fs::write(
        kit.join("package.json"),
        r#"{ "name": "@mothership/kit", "version": "0.2.0", "paperclip": { "dir": "pc" } }"#,
    )
    .unwrap();
    fs::write(
        kit.join("pc/buttons.pc"),
        r#"target html
public font brandFont {
  family: "BrandSans"
  src: "../assets/brand.woff2"
}
public trigger hovered { ":hover" }
public style basePill {
  borderRadius: 999px
  padding: 6px 12px
}
public component KitButton {
  variant hovered trigger { hovered }
  render button root {
    style extends basePill {
      fontFamily: "BrandSans"
    }
    style variant hovered {
      opacity: 0.9
    }
    slot children
  }
}
"#,
    )
    .unwrap();

    let forms = root.join("node_modules/@acme/forms");
    fs::create_dir_all(forms.join("pc")).unwrap();
    fs::write(
        forms.join("package.json"),
        r#"{ "name": "@acme/forms", "version": "1.0.0", "paperclip": { "dir": "pc" } }"#,
    )
    .unwrap();
    fs::write(
        forms.join("pc/login.pc"),
        r#"target html
import "@mothership/kit/buttons" as kit

public component LoginForm {
  render form root {
    style extends kit.basePill {
      display: flex
    }
    kit.KitButton { text "Sign in" }
  }
}
"#,
    )
    .unwrap();

    let app_dir = root.join("app");
    fs::create_dir_all(&app_dir).unwrap();
    let page_pc = app_dir.join("page.pc");
    fs::write(
        &page_pc,
        "target html\nimport \"@acme/forms/login\" as forms\npublic component Page { render div root { forms.LoginForm {} } }\n",
    )
    .unwrap();

    let loader = PackageFileLoader::for_path(&page_pc);
    let graph = PcGraph::load(&page_pc.to_string_lossy(), &loader).unwrap();
    assert_eq!(graph.documents.len(), 3);

    let asset_resolver = paperclip::FsAssetResolver::new(
        &app_dir,
        paperclip::AssetPolicy {
            embed_max_bytes: Some(0),
            out_dir: Some("dist/assets".to_string()),
            ..paperclip::AssetPolicy::default()
        },
    );
    let out = lower_html_css_with_options(
        &graph,
        &HtmlLowerOptions {
            asset_resolver: &asset_resolver,
            ..HtmlLowerOptions::default()
        },
    )
    .unwrap();

    // `style extends kit.basePill` flattened across 3 hops
    assert!(out.css.contains("border-radius: 999px"), "CSS:\n{}", out.css);
    // `../assets/brand.woff2` resolved from package and sanitized with zero `..` escape!
    assert_eq!(out.emitted_assets.len(), 1, "expected 1 emitted font asset");
    assert!(
        !out.emitted_assets[0].0.contains(".."),
        "emitted asset path must never contain `..`: {}",
        out.emitted_assets[0].0
    );
    assert_eq!(out.emitted_assets[0].0, "dist/assets/assets/brand.woff2");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn actionable_typo_diagnostics_and_circular_package_import_detection() {
    let root = temp_dir("diagnostics");
    let kit = root.join("node_modules/@mothership/kit");
    fs::create_dir_all(kit.join("pc")).unwrap();
    fs::write(
        kit.join("package.json"),
        r#"{ "name": "@mothership/kit", "paperclip": { "dir": "pc" } }"#,
    )
    .unwrap();
    fs::write(kit.join("pc/buttons.pc"), "target html\n").unwrap();
    fs::write(kit.join("pc/cards.pc"), "target html\n").unwrap();

    let lodash = root.join("node_modules/lodash");
    fs::create_dir_all(&lodash).unwrap();
    fs::write(lodash.join("package.json"), r#"{ "name": "lodash" }"#).unwrap();

    // Circular packages: @cyc/a <-> @cyc/b
    let cyc_a = root.join("node_modules/@cyc/a");
    let cyc_b = root.join("node_modules/@cyc/b");
    fs::create_dir_all(cyc_a.join("pc")).unwrap();
    fs::create_dir_all(cyc_b.join("pc")).unwrap();
    fs::write(cyc_a.join("package.json"), r#"{ "name": "@cyc/a", "paperclip": { "dir": "pc" } }"#).unwrap();
    fs::write(cyc_b.join("package.json"), r#"{ "name": "@cyc/b", "paperclip": { "dir": "pc" } }"#).unwrap();
    fs::write(cyc_a.join("pc/a.pc"), "target html\nimport \"@cyc/b/b\" as b\n").unwrap();
    fs::write(cyc_b.join("pc/b.pc"), "target html\nimport \"@cyc/a/a\" as a\n").unwrap();

    fs::write(
        root.join("package.json"),
        r#"{ "name": "app", "dependencies": { "@mothership/kit": "1.0.0", "lodash": "4.0.0" } }"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("src")).unwrap();

    // 1. Typoed package name -> suggests `@mothership/kit`
    let typo_pkg = root.join("src/typo_pkg.pc");
    fs::write(&typo_pkg, "target html\nimport \"@mothership/kiit/buttons\" as b\n").unwrap();
    let loader = PackageFileLoader::for_path(&typo_pkg);
    let err = PcGraph::load(&typo_pkg.to_string_lossy(), &loader).unwrap_err();
    assert!(
        err.contains("Did you mean") && err.contains("@mothership/kit"),
        "expected package typo suggestion, got: {err}"
    );

    // 2. Typoed subpath inside valid package -> suggests `buttons`
    let typo_sub = root.join("src/typo_sub.pc");
    fs::write(&typo_sub, "target html\nimport \"@mothership/kit/butons\" as b\n").unwrap();
    let err = PcGraph::load(&typo_sub.to_string_lossy(), &loader).unwrap_err();
    assert!(
        err.contains("Did you mean") && err.contains("buttons"),
        "expected subpath typo suggestion, got: {err}"
    );

    // 3. Non-Paperclip package -> explains missing config
    let non_pc = root.join("src/non_pc.pc");
    fs::write(&non_pc, "target html\nimport \"lodash/chunk\" as l\n").unwrap();
    let err = PcGraph::load(&non_pc.to_string_lossy(), &loader).unwrap_err();
    assert!(
        err.contains("lodash") && err.contains("paperclip"),
        "expected non-paperclip explanation, got: {err}"
    );

    // 4. Circular cross-package import -> clean circular error
    let cyc_entry = root.join("src/cyc.pc");
    fs::write(&cyc_entry, "target html\nimport \"@cyc/a/a\" as a\n").unwrap();
    let err = PcGraph::load(&cyc_entry.to_string_lossy(), &loader).unwrap_err();
    assert!(
        err.to_lowercase().contains("circular"),
        "expected circular import error, got: {err}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn real_pc_react_cli_and_strict_tsc_typecheck_on_mothership_kit_monorepo() {
    let root = temp_dir("real_tsc");
    let kit_root = root.join("packages/mothership-kit");
    let kit_pc = kit_root.join("pc");
    fs::create_dir_all(&kit_pc).unwrap();
    fs::write(
        kit_root.join("package.json"),
        r#"{
  "name": "@mothership/kit",
  "version": "0.2.0",
  "type": "module",
  "paperclip": { "dir": "pc" },
  "exports": {
    "./pc/*": "./pc/*"
  }
}"#,
    )
    .unwrap();
    fs::write(
        kit_pc.join("theme.pc"),
        "target html\npublic token surface = #faf9f6\npublic token accent = #3a7d5c\n",
    )
    .unwrap();
    fs::write(
        kit_pc.join("buttons.pc"),
        r#"target html
import "./theme.pc" as theme

public type ButtonKind = "primary" | "secondary"

public component KitButton {
  prop label: string = "Click"
  variant kind = primary | secondary
  render button root(type: "button") {
    style {
      background: theme.surface
      padding: 8px
    }
    style variant primary {
      background: theme.accent
    }
    text label
    slot children
  }
}
"#,
    )
    .unwrap();

    let app_root = root.join("apps/desktop");
    let app_ui = app_root.join("src/ui");
    fs::create_dir_all(&app_ui).unwrap();
    fs::write(
        app_root.join("package.json"),
        r#"{
  "name": "@mothership/desktop",
  "type": "module",
  "dependencies": { "@mothership/kit": "workspace:*" }
}"#,
    )
    .unwrap();
    symlink_dir(&kit_root, &app_root.join("node_modules/@mothership/kit"));

    fs::write(
        app_ui.join("chat.pc"),
        r#"target html
import "@mothership/kit/theme" as kitTheme
import "@mothership/kit/buttons" as buttons

public component SendButton {
  prop kind: buttons.ButtonKind = "primary"
  render buttons.KitButton(kind: "primary", label: "Send") {
    override root {
      style {
        minWidth: 72px
        background: kitTheme.surface
      }
    }
  }
}
"#,
    )
    .unwrap();

    // Run the REAL `pc-react` CLI on BOTH packages/mothership-kit/pc and apps/desktop/src/ui
    let pc_react_bin = env!("CARGO_BIN_EXE_pc-react");
    let kit_status = std::process::Command::new(pc_react_bin)
        .args(["--dir", &kit_pc.to_string_lossy()])
        .output()
        .expect("run pc-react on kit");
    assert!(
        kit_status.status.success(),
        "pc-react kit failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&kit_status.stdout),
        String::from_utf8_lossy(&kit_status.stderr),
    );
    let app_status = std::process::Command::new(pc_react_bin)
        .args(["--dir", &app_ui.to_string_lossy()])
        .output()
        .expect("run pc-react on app");
    assert!(
        app_status.status.success(),
        "pc-react app failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&app_status.stdout),
        String::from_utf8_lossy(&app_status.stderr),
    );
    assert!(
        String::from_utf8_lossy(&app_status.stderr).trim().is_empty(),
        "valid exports should produce zero warnings, got: {}",
        String::from_utf8_lossy(&app_status.stderr)
    );

    // Verify strict `tsc --noEmit` passes against the real generated `.pc.tsx` files!
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let tsc_bin = repo_root.join("node_modules/.bin/tsc");
    if tsc_bin.exists() {
        // Symlink React types at the monorepo root so BOTH `packages/mothership-kit` and `apps/desktop` resolve `react`!
        let react_types = repo_root.join("libs/ui/node_modules/@types/react");
        if react_types.exists() {
            symlink_dir(&react_types, &root.join("node_modules/@types/react"));
            symlink_dir(
                &repo_root.join("libs/ui/node_modules/react"),
                &root.join("node_modules/react"),
            );
            fs::write(
                app_root.join("src/App.tsx"),
                r#"import { SendButton } from "./ui/chat.pc.tsx";
export function App() {
  return <SendButton kind="secondary" />;
}
"#,
            )
            .unwrap();
            fs::write(
                app_root.join("src/css.d.ts"),
                "declare module '*.css' {}\n",
            )
            .unwrap();
            fs::write(
                app_root.join("tsconfig.json"),
                r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "jsx": "react-jsx",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}"#,
            )
            .unwrap();
            let tsc = std::process::Command::new(&tsc_bin)
                .args(["-p", &app_root.join("tsconfig.json").to_string_lossy()])
                .output()
                .expect("run tsc");
            assert!(
                tsc.status.success(),
                "strict tsc --noEmit failed on generated multi-package .pc.tsx!\nstdout:\n{}\nstderr:\n{}\nchat.pc.tsx:\n{}",
                String::from_utf8_lossy(&tsc.stdout),
                String::from_utf8_lossy(&tsc.stderr),
                fs::read_to_string(app_ui.join("chat.pc.tsx")).unwrap_or_default(),
            );
        }
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn studio_interface_groups_discovered_package_components_with_bare_auto_import() {
    let root = temp_dir("studio_interface_pkg_library");
    let kit_dir = root.join("node_modules/@acme/ui");
    fs::create_dir_all(kit_dir.join("pc")).unwrap();
    fs::write(
        kit_dir.join("package.json"),
        r#"{ "name": "@acme/ui", "version": "1.2.0", "paperclip": { "dir": "pc" } }"#,
    )
    .unwrap();
    fs::write(
        kit_dir.join("pc/buttons.pc"),
        "target html\npublic component KitButton { render button { text \"Go\" } }\n",
    )
    .unwrap();
    fs::write(
        root.join("package.json"),
        r#"{ "name": "app", "dependencies": { "@acme/ui": "1.2.0" } }"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("pc")).unwrap();
    let app_pc = root.join("pc/app.pc");
    fs::write(
        &app_pc,
        "target html\npublic component App { render div { text \"Hi\" } }\n",
    )
    .unwrap();

    let loader = PackageFileLoader::for_path(&app_pc);
    let mut graph = PcGraph::load(&app_pc.to_string_lossy(), &loader).unwrap();
    let mut workspace_docs = std::collections::BTreeMap::new();
    for pkg in loader.discover_direct_packages() {
        for (abs_path, _) in PackageFileLoader::list_package_pc_files(&pkg) {
            let key = paperclip::semantic::normalize_path(&abs_path.to_string_lossy());
            if let Ok(src) = fs::read_to_string(&abs_path) {
                let mod_id = pkg.module_id_for_file(&abs_path);
                if let Ok(doc) = paperclip::parse_document(&src, &mod_id) {
                    graph.file_packages.insert(key.clone(), pkg.clone());
                    workspace_docs.insert(key, doc);
                }
            }
        }
    }

    let iface = paperclip::infer_workspace_graph_interface(&graph, &workspace_docs).unwrap();
    let kit_btn = iface
        .components
        .iter()
        .find(|c| c.name == "KitButton")
        .expect("KitButton discovered in Studio component interface");
    assert_eq!(kit_btn.package.as_deref(), Some("@acme/ui"));
    assert!(kit_btn.read_only, "node_modules package must be marked read_only");
    assert_eq!(
        kit_btn.suggested_import_path.as_deref(),
        Some("@acme/ui/buttons"),
        "drag-to-auto-import must suggest bare package specifier, not relative ../"
    );

    let local_app = iface
        .components
        .iter()
        .find(|c| c.name == "App")
        .expect("local App component");
    assert_eq!(local_app.package, None);
    assert!(!local_app.read_only);

    let _ = fs::remove_dir_all(&root);
}
