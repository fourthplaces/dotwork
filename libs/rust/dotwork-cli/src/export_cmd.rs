//! `dotwork export <in>... --target web --to <folder>`
//!
//! Compiles or loads one or more skins, modules, `.dotwork` bundles, or `dotwork/skin` `.pc`
//! files and exports a standalone static web player folder (`index.html`, `dotwork-player.js`,
//! and `<name>.dotwork`) atomically via `dotwork_compiler::export::web_player`.

#![forbid(unsafe_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use dotwork_compiler::export::{
    bundle_for_book, bundle_from_module_dir, bundle_from_skin_source_with_remix,
    compile as compile_bundle, typescript, web_player, write_atomic, Artwork, BuildOptions,
    Container, ExportError, PackedBundle, Remix, Runners, SlotFill,
};
use dotwork_runtime::schema::skin::SKIN_FILE;
use dotwork_runtime::schema::Platform;
use serde_json::{json, Value};

use crate::config::DotworkConfig;
use crate::{discover_spices, infer_mime, parse_kv, parse_scalar};

pub struct ExportArgs {
    pub inputs: Vec<PathBuf>,
    pub target: String,
    pub to: PathBuf,
    pub title: Option<String>,
    pub name: Option<String>,
    pub player_js: Option<PathBuf>,
    pub spices: Option<PathBuf>,
    pub container: Container,
    pub remix: Remix,
}

/// Sanitize an arbitrary document id or file stem into a valid `web_player` artwork stem:
/// letters, digits, `-`, `_`, `.`, not starting with `.`.
pub fn sanitize_artwork_stem(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    while out.starts_with('.') {
        out.remove(0);
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "artwork".to_string()
    } else {
        trimmed
    }
}

/// Load or compile any supported input (`.dotwork`, `skin.json`/dir, `module.json`/dir, or `.pc`
/// skin) into a `PackedBundle` targeting `platforms`.
pub fn load_or_compile_bundle(
    input_path: &Path,
    platforms: Vec<Platform>,
    spices_arg: Option<&Path>,
    remix: &Remix,
) -> Result<PackedBundle, String> {
    let is_skin_file =
        input_path.is_file() && input_path.file_name() == Some(OsStr::new(SKIN_FILE));
    let is_module_file =
        input_path.is_file() && input_path.file_name() == Some(OsStr::new("module.json"));
    let is_pc_file =
        input_path.is_file() && input_path.extension().and_then(OsStr::to_str) == Some("pc");

    let mut effective_remix = remix.clone();
    if effective_remix.platforms.is_none() {
        effective_remix.platforms = Some(platforms.clone());
    }

    if is_pc_file {
        let graph = paperclip::PcGraph::load_fs(input_path)
            .map_err(|e| format!("failed to load {}: {e}", input_path.display()))?;
        let target = graph
            .entry_doc()
            .map(|d| d.effective_target().to_string())
            .unwrap_or_else(|_| "html".to_string());
        let dir = input_path.parent().unwrap_or(Path::new("."));
        let options = BuildOptions { platforms, ..BuildOptions::default() };

        if target == "dotwork/brushwork" {
            let lowered = dotwork_paperclip::lower_book(&graph, None).map_err(|e| {
                format!("failed to lower {} as dotwork/brushwork: {e}", input_path.display())
            })?;
            let stem = input_path
                .file_stem()
                .and_then(OsStr::to_str)
                .unwrap_or("brushwork");
            let packed = bundle_for_book(&lowered, &sanitize_artwork_stem(stem), &options)
                .map_err(|e| format!("brushwork bundle build failed: {e}"))?;
            return Ok(packed);
        }

        if target != "dotwork/skin" {
            return Err(format!(
                "{} targets \"{target}\", not a standalone .dotwork skin or brushwork book (use `--target react` for `target html`).",
                input_path.display()
            ));
        }

        let lowered = dotwork_paperclip::lower_skin(&graph, None)
            .map_err(|e| format!("failed to lower {} as dotwork/skin: {e}", input_path.display()))?;
        let (virtual_skin, remapped) = dotwork_paperclip::prepare_virtual_skin_entries(dir, &lowered);
        let skin_json = serde_json::to_vec(&virtual_skin)
            .map_err(|e| format!("serialize lowered skin: {e}"))?;
        let virtual_skin_path = dir.join(SKIN_FILE);
        let spices = discover_spices(dir, spices_arg);
        let read = |path: &Path| {
            if path == virtual_skin_path {
                Ok(skin_json.clone())
            } else {
                let target_path = remapped.get(path).map(PathBuf::as_path).unwrap_or(path);
                std::fs::read(target_path).map_err(|e| ExportError::Io {
                    path: target_path.to_path_buf(),
                    message: e.to_string(),
                })
            }
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            dir,
            &read,
            spices.as_deref(),
            &options,
            &effective_remix,
            Runners::new(),
        )
        .map_err(|e| format!("skin compile failed: {e}"))?;
        return Ok(packed);
    }

    if input_path.is_file() && !is_skin_file && !is_module_file {
        let base = PackedBundle::read_file(input_path)
            .map_err(|e| format!("read {}: {e}", input_path.display()))?;
        let has_remix = !effective_remix.params.is_empty()
            || !effective_remix.roles.is_empty()
            || !effective_remix.slots.is_empty()
            || effective_remix.scene.is_some()
            || effective_remix.seed.is_some();
        if has_remix {
            let (remixed, _) = compile_bundle(&base, &effective_remix, &Runners::new())
                .map_err(|e| format!("compile failed: {e}"))?;
            return Ok(remixed);
        }
        return Ok(base);
    }

    let dir = if input_path.is_dir() {
        input_path.to_path_buf()
    } else {
        input_path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let spices = discover_spices(&dir, spices_arg);
    let options = BuildOptions { platforms, ..BuildOptions::default() };

    if dir.join(SKIN_FILE).is_file() {
        let read = |path: &Path| {
            std::fs::read(path)
                .map_err(|e| ExportError::Io { path: path.to_path_buf(), message: e.to_string() })
        };
        let (packed, _) = bundle_from_skin_source_with_remix(
            &dir,
            &read,
            spices.as_deref(),
            &options,
            &effective_remix,
            Runners::new(),
        )
        .map_err(|e| format!("skin compile failed: {e}"))?;
        Ok(packed)
    } else if dir.join("module.json").is_file() {
        let (base, _) = bundle_from_module_dir(&dir, spices.as_deref(), &options, Runners::new())
            .map_err(|e| format!("module compile failed: {e}"))?;
        let has_remix = !effective_remix.params.is_empty()
            || !effective_remix.roles.is_empty()
            || !effective_remix.slots.is_empty()
            || effective_remix.scene.is_some()
            || effective_remix.seed.is_some();
        if has_remix {
            let (remixed, _) = compile_bundle(&base, &effective_remix, &Runners::new())
                .map_err(|e| format!("remix failed: {e}"))?;
            Ok(remixed)
        } else {
            Ok(base)
        }
    } else {
        Err(format!(
            "{} is neither a .dotwork bundle, a skin folder (skin.json), a module folder (module.json), nor a .pc file.",
            input_path.display()
        ))
    }
}

/// Locate the built `@dotwork/player` JS bundle (`--player`, `dotwork.toml`, or walking upward).
pub fn discover_player_js(explicit: Option<&Path>, start_dir: &Path) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        return Err(format!("Player bundle not found at {}.", p.display()));
    }

    let cfg = DotworkConfig::load(start_dir);
    let configured = cfg.resolve_path(&cfg.export.player_js);
    if configured.is_file() {
        return Ok(configured);
    }

    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        for rel in [
            "libs/player/dist/dotwork-player.js",
            "libs/player/dist/dotwork-player-shader.js",
        ] {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        cur = dir.parent();
    }

    Err(format!(
        "Could not find built dotwork-player.js (checked {} and libs/player/dist/dotwork-player.js). \
         Build it with `pnpm --filter @dotwork/player build` or pass `--player <path/to/dotwork-player.js>`.",
        configured.display()
    ))
}

fn collect_html_mounted_files(node: &paperclip_html::HtmlNode, out: &mut Vec<(String, String)>) {
    match node {
        paperclip_html::HtmlNode::MountedTarget {
            source_file,
            component_name,
            ..
        } => {
            if !out.iter().any(|(f, c)| f == source_file && c == component_name) {
                out.push((source_file.clone(), component_name.clone()));
            }
        }
        paperclip_html::HtmlNode::Element { children, .. } => {
            for ch in children {
                collect_html_mounted_files(ch, out);
            }
        }
        paperclip_html::HtmlNode::SlotStart { .. }
        | paperclip_html::HtmlNode::SlotEnd { .. }
        | paperclip_html::HtmlNode::Text { .. } => {}
    }
}

fn execute_react_export(args: &ExportArgs) -> Result<Value, String> {
    if args.inputs.is_empty() {
        return Err("React export needs at least one `target html` `.pc` input.".to_string());
    }
    std::fs::create_dir_all(&args.to)
        .map_err(|e| format!("create output dir {}: {e}", args.to.display()))?;

    let mut written_files: Vec<String> = Vec::new();
    let mut compiled_bundles: Vec<String> = Vec::new();

    for input_path in &args.inputs {
        let graph = paperclip::PcGraph::load_fs(input_path)
            .map_err(|e| format!("failed to load {}: {e}", input_path.display()))?;
        let lowered = paperclip_html::lower_html_css(&graph)
            .map_err(|e| format!("failed to lower {}: {e}", input_path.display()))?;
        let mc = dotwork_paperclip::dotwork_mount_codegen_for_graph(&graph);

        let stem = sanitize_artwork_stem(
            args.name
                .as_deref()
                .filter(|_| args.inputs.len() == 1)
                .or_else(|| input_path.file_stem().and_then(OsStr::to_str))
                .unwrap_or("component"),
        );
        let css_name = format!("{stem}.css");
        let tsx_name = format!("{stem}.tsx");
        let tsx = paperclip_html::emit_react_tsx_with(&lowered, &format!("./{css_name}"), &mc);

        // Scope default `:root { ... }` token declarations with zero-specificity `:where(:root)`
        // so exported React components work standalone while never overriding a host app's `:root` theme.
        let scoped_css = if lowered.css.starts_with(":root {") {
            lowered.css.replacen(":root {", ":where(:root) {", 1)
        } else {
            lowered.css.replace("\n:root {", "\n:where(:root) {")
        };

        let css_path = args.to.join(&css_name);
        let tsx_path = args.to.join(&tsx_name);
        write_atomic(&css_path, scoped_css.as_bytes())
            .map_err(|e| format!("write {}: {e}", css_path.display()))?;
        write_atomic(&tsx_path, tsx.as_bytes())
            .map_err(|e| format!("write {}: {e}", tsx_path.display()))?;
        written_files.push(tsx_name);
        written_files.push(css_name);

        // Compile every cross-target child `.pc` mounted by this HTML file into a sibling `.dotwork` + `.d.ts`!
        let mut mounts = Vec::new();
        for comp in &lowered.components {
            collect_html_mounted_files(&comp.root, &mut mounts);
        }
        for (_, frame_node) in &lowered.frames {
            collect_html_mounted_files(frame_node, &mut mounts);
        }
        for (source_file, component_name) in mounts {
            let child_path = PathBuf::from(&source_file);
            if !child_path.is_file() {
                continue;
            }
            let child_stem = sanitize_artwork_stem(
                child_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or(&component_name),
            );
            let bundle_file = format!("{child_stem}.dotwork");
            if compiled_bundles.contains(&bundle_file) {
                continue;
            }
            let packed = load_or_compile_bundle(
                &child_path,
                vec![Platform::Web],
                args.spices.as_deref(),
                &args.remix,
            )?;
            let out_bundle = args.to.join(&bundle_file);
            packed
                .write_file(&out_bundle, args.container)
                .map_err(|e| format!("write {}: {e}", out_bundle.display()))?;
            compiled_bundles.push(bundle_file.clone());
            written_files.push(bundle_file);

            if let Ok(dts) = typescript(&packed.bundle, &component_name) {
                let dts_name = format!("{child_stem}.dotwork.d.ts");
                let dts_path = args.to.join(&dts_name);
                let _ = write_atomic(&dts_path, dts.as_bytes());
                written_files.push(dts_name);
            }
        }
    }

    Ok(json!({
        "ok": true,
        "target": "react",
        "to": args.to.display().to_string(),
        "files": written_files,
        "bundles": compiled_bundles,
    }))
}

pub fn execute_export(args: &ExportArgs) -> Result<Value, String> {
    if args.target == "react" {
        return execute_react_export(args);
    }
    if args.target != "web" {
        return Err(format!(
            "Unsupported export target \"{}\". Currently supported: web, react.",
            args.target
        ));
    }
    if args.inputs.is_empty() {
        return Err("Export needs at least one input (.dotwork, skin folder, module folder, or .pc).".to_string());
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let player_path = discover_player_js(args.player_js.as_deref(), &cwd)?;
    let player_js = std::fs::read(&player_path)
        .map_err(|e| format!("failed to read {}: {e}", player_path.display()))?;

    let mut bundles: Vec<(String, PackedBundle)> = Vec::with_capacity(args.inputs.len());
    for (idx, input_path) in args.inputs.iter().enumerate() {
        let packed = load_or_compile_bundle(
            input_path,
            vec![Platform::Web],
            args.spices.as_deref(),
            &args.remix,
        )?;
        let raw_stem = if args.inputs.len() == 1 {
            args.name.clone()
        } else {
            None
        }
        .or_else(|| {
            let id = packed
                .bundle
                .skin
                .document
                .id
                .strip_prefix("doc-")
                .unwrap_or(&packed.bundle.skin.document.id);
            (!id.is_empty()).then(|| id.to_string())
        })
        .or_else(|| {
            input_path
                .file_stem()
                .and_then(OsStr::to_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("artwork-{}", idx + 1));

        let mut stem = sanitize_artwork_stem(&raw_stem);
        let base_stem = stem.clone();
        let mut suffix = 2usize;
        while bundles.iter().any(|(existing, _)| existing == &stem) {
            stem = format!("{base_stem}-{suffix}");
            suffix += 1;
        }
        bundles.push((stem, packed));
    }

    let title = args.title.clone().unwrap_or_else(|| {
        bundles
            .first()
            .map(|(stem, _)| stem.clone())
            .unwrap_or_else(|| "Dotwork".to_string())
    });

    let artworks: Vec<Artwork<'_>> = bundles
        .iter()
        .map(|(stem, packed)| Artwork {
            name: stem.as_str(),
            bundle: packed,
            container: args.container,
        })
        .collect();

    let files = web_player(&args.to, &title, &player_js, &artworks)
        .map_err(|e| format!("web export failed: {e}"))?;

    Ok(json!({
        "ok": true,
        "target": "web",
        "to": args.to.display().to_string(),
        "title": title,
        "artworks": bundles.iter().map(|(s, p)| json!({
            "name": s,
            "file": format!("{s}.dotwork"),
            "skinHash": p.bundle.skin_hash,
        })).collect::<Vec<Value>>(),
        "files": files,
        "playerSource": player_path.display().to_string(),
    }))
}

pub fn run_export_cli(arguments: &[String]) -> u8 {
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut target = "web".to_string();
    let mut to: Option<PathBuf> = None;
    let mut title: Option<String> = None;
    let mut name: Option<String> = None;
    let mut player_js: Option<PathBuf> = None;
    let mut spices: Option<PathBuf> = None;
    let mut container = Container::Auto;
    let mut remix = Remix::default();

    let mut i = 0;
    while i < arguments.len() {
        let arg = arguments[i].as_str();
        let next = |idx: &mut usize, flag: &str| -> Result<&str, u8> {
            *idx += 1;
            arguments.get(*idx).map(String::as_str).ok_or_else(|| {
                eprintln!("{flag} requires a value.");
                2
            })
        };
        match arg {
            "--target" | "-t" => match next(&mut i, arg) {
                Ok(v) => target = v.to_string(),
                Err(c) => return c,
            },
            "--to" | "--out" | "-o" => match next(&mut i, arg) {
                Ok(v) => to = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--title" => match next(&mut i, arg) {
                Ok(v) => title = Some(v.to_string()),
                Err(c) => return c,
            },
            "--name" => match next(&mut i, arg) {
                Ok(v) => name = Some(v.to_string()),
                Err(c) => return c,
            },
            "--player" => match next(&mut i, arg) {
                Ok(v) => player_js = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--spices" => match next(&mut i, arg) {
                Ok(v) => spices = Some(PathBuf::from(v)),
                Err(c) => return c,
            },
            "--scene" => match next(&mut i, arg) {
                Ok(v) => remix.scene = Some(v.to_string()),
                Err(c) => return c,
            },
            "--seed" => match next(&mut i, arg) {
                Ok(v) => remix.seed = Some(v.to_string()),
                Err(c) => return c,
            },
            "--container" => match next(&mut i, arg) {
                Ok("auto") => container = Container::Auto,
                Ok("json") => container = Container::Json,
                Ok("zip") => container = Container::Zip,
                Ok(other) => {
                    eprintln!("Unknown container \"{other}\". Use auto, json, or zip.");
                    return 2;
                }
                Err(c) => return c,
            },
            "--set" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.params.insert(k.to_string(), parse_scalar(v));
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "--role" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        remix.roles.insert(k.to_string(), v.to_string());
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "--slot" => {
                let raw = match next(&mut i, arg) {
                    Ok(v) => v,
                    Err(c) => return c,
                };
                match parse_kv(raw) {
                    Ok((k, v)) => {
                        let p = Path::new(v);
                        let fill = if p.is_file() {
                            match std::fs::read(p) {
                                Ok(bytes) => SlotFill::Asset {
                                    mime_type: infer_mime(p).to_string(),
                                    bytes,
                                },
                                Err(e) => {
                                    eprintln!("read {}: {e}", p.display());
                                    return 1;
                                }
                            }
                        } else {
                            SlotFill::Text(v.to_string())
                        };
                        remix.slots.insert(k.to_string(), fill);
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        return 2;
                    }
                }
            }
            "-h" | "--help" => {
                println!(
                    "Usage: dotwork export <in>... --target web --to <folder> \
                     [--title <Title>] [--name <stem>] [--player <dotwork-player.js>] \
                     [--spices <dir>] [--container auto|json|zip] \
                     [--scene <id>] [--seed <seed>] [--set k=v] [--role r=#hex] [--slot k=v]"
                );
                return 0;
            }
            flag if flag.starts_with('-') => {
                eprintln!("Unknown flag \"{flag}\".");
                return 2;
            }
            positional => inputs.push(PathBuf::from(positional)),
        }
        i += 1;
    }

    let Some(to) = to else {
        eprintln!("Missing required --to <folder>.\nUsage: dotwork export <in> --target web --to <folder>");
        return 2;
    };
    if inputs.is_empty() {
        eprintln!("Usage: dotwork export <in> --target web --to <folder>");
        return 2;
    }

    let export_args = ExportArgs {
        inputs,
        target,
        to,
        title,
        name,
        player_js,
        spices,
        container,
        remix,
    };

    match execute_export(&export_args) {
        Ok(summary) => {
            println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
            0
        }
        Err(err) => {
            eprintln!("Export failed: {err}");
            1
        }
    }
}
