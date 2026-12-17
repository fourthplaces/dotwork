#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::{AssetPolicy, FsAssetResolver, PackageFileLoader, ParsedDocCache, PcGraph};
use paperclip_html::{
    emit_dom_js, emit_dom_ts, lower_html_css_with_options, render_output_css, DomCodegenOptions,
    HtmlLowerOptions,
};

fn usage() {
    eprintln!(
        "pc-dom — Compile Paperclip (.pc) directly to zero-React Direct-DOM ES modules\n\
         \n\
         Usage:\n\
         \x20 pc-dom <file.pc> [--out-dir <dir>] [--js] [--runtime <specifier>] [--token-prefix <prefix>]\n\
         \n\
         Outputs:\n\
         \x20 <stem>.pc.dom.ts (or .pc.dom.mjs with --js)\n\
         \x20 <stem>.pc.css\n"
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        usage();
        std::process::exit(if args.is_empty() { 2 } else { 0 });
    }

    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut out_dir: Option<PathBuf> = None;
    let mut emit_js = false;
    let mut runtime = "@dotwork/pc-metal".to_string();
    let mut token_prefix: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" | "-o" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            "--js" | "--mjs" => {
                emit_js = true;
            }
            "--runtime" => {
                i += 1;
                if let Some(r) = args.get(i) {
                    runtime = r.clone();
                }
            }
            "--token-prefix" => {
                i += 1;
                token_prefix = args.get(i).cloned();
            }
            a if a.starts_with('-') => {
                eprintln!("unknown flag: {a}");
                std::process::exit(2);
            }
            path => inputs.push(PathBuf::from(path)),
        }
        i += 1;
    }

    if inputs.is_empty() {
        eprintln!("error: provide at least one .pc input file");
        std::process::exit(2);
    }

    let mut cache = ParsedDocCache::default();

    for input in inputs {
        let abs = fs::canonicalize(&input).unwrap_or_else(|_| input.clone());
        let loader = PackageFileLoader::for_path(&abs);
        let graph = match PcGraph::load_cached(&abs.to_string_lossy(), &loader, &mut cache) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("pc-dom error loading {}: {e}", input.display());
                std::process::exit(1);
            }
        };
        let parent_dir = abs.parent().unwrap_or_else(|| Path::new("."));
        let resolver = FsAssetResolver::new(parent_dir, AssetPolicy::default());
        let lower_opts = HtmlLowerOptions {
            asset_resolver: &resolver,
            token_prefix: token_prefix.as_deref(),
            emit_imported_tokens: true,
            emit_imported_component_css: true,
            ..Default::default()
        };
        let lowered = match lower_html_css_with_options(&graph, &lower_opts) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("pc-dom error lowering {}: {e}", input.display());
                std::process::exit(1);
            }
        };
        let css = render_output_css(&lowered);

        let stem = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("module");
        let target_dir = out_dir.as_deref().unwrap_or(parent_dir);
        if let Err(e) = fs::create_dir_all(target_dir) {
            eprintln!("pc-dom failed creating {}: {e}", target_dir.display());
            std::process::exit(1);
        }

        let css_name = format!("{stem}.pc.css");
        let code_ext = if emit_js { ".pc.dom.mjs" } else { ".pc.dom.ts" };
        let code_name = format!("{stem}{code_ext}");

        let dom_opts = DomCodegenOptions {
            css_import_path: if emit_js { None } else { Some(format!("./{css_name}")) },
            runtime_import: runtime.clone(),
            emit_types: !emit_js,
            import_ext: code_ext.to_string(),
        };
        let code = if emit_js {
            emit_dom_js(&lowered, &dom_opts)
        } else {
            emit_dom_ts(&lowered, &dom_opts)
        };

        let css_path = target_dir.join(&css_name);
        let code_path = target_dir.join(&code_name);
        if let Err(e) = fs::write(&css_path, css) {
            eprintln!("pc-dom failed writing {}: {e}", css_path.display());
            std::process::exit(1);
        }
        if let Err(e) = fs::write(&code_path, code) {
            eprintln!("pc-dom failed writing {}: {e}", code_path.display());
            std::process::exit(1);
        }
        println!("wrote {} + {}", code_path.display(), css_path.display());
    }
}
