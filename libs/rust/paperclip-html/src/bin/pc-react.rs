#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use paperclip::{FsFileLoader, PcGraph};
use paperclip_html::{emit_react_dts, emit_react_tsx, lower_html_css};

fn collect_pc_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|ent| ent.path()))
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_pc_files(&p, out)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("pc") {
            out.push(p);
        }
    }
    Ok(())
}

fn check_or_write(path: &str, content: &str, check_only: bool) -> Result<bool, String> {
    if check_only {
        let existing = fs::read_to_string(path).unwrap_or_default();
        return Ok(existing == content);
    }
    fs::write(path, content).map_err(|e| format!("failed to write {path}: {e}"))?;
    Ok(true)
}

fn main() {
    let mut emit_dts = false;
    let mut check_only = false;
    let mut files: Vec<String> = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dts" => emit_dts = true,
            "--check" => check_only = true,
            "--dir" => {
                let Some(dir) = args.next() else {
                    eprintln!("pc-react: --dir requires a directory path");
                    std::process::exit(1);
                };
                let mut found = Vec::new();
                if let Err(e) = collect_pc_files(Path::new(&dir), &mut found) {
                    eprintln!("pc-react: {e}");
                    std::process::exit(1);
                }
                for p in found {
                    files.push(p.to_string_lossy().into_owned());
                }
            }
            _ => files.push(arg),
        }
    }
    if files.is_empty() {
        eprintln!("Usage: pc-react [--dts] [--check] [--dir <directory>] [<file.pc> ...]");
        std::process::exit(1);
    }

    let loader = FsFileLoader;
    let mut drifted = Vec::new();
    for path_str in files {
        let path = Path::new(&path_str);
        let graph = PcGraph::load(&path_str, &loader).unwrap_or_else(|e| {
            eprintln!("pc-react: failed to load {path_str}: {e}");
            std::process::exit(1);
        });
        let lowered = lower_html_css(&graph).unwrap_or_else(|e| {
            eprintln!("pc-react: failed to lower {path_str}: {e}");
            std::process::exit(1);
        });
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("component.pc");
        let css_path = format!("{path_str}.css");
        let tsx_path = format!("{path_str}.tsx");
        let css_import = format!("./{file_name}.css");
        let tsx_content = emit_react_tsx(&lowered, &css_import);

        match check_or_write(&css_path, &lowered.css, check_only) {
            Ok(true) => {}
            Ok(false) => drifted.push(css_path.clone()),
            Err(e) => {
                eprintln!("pc-react: {e}");
                std::process::exit(1);
            }
        }
        match check_or_write(&tsx_path, &tsx_content, check_only) {
            Ok(true) => {}
            Ok(false) => drifted.push(tsx_path.clone()),
            Err(e) => {
                eprintln!("pc-react: {e}");
                std::process::exit(1);
            }
        }
        if emit_dts {
            let dts_path = format!("{path_str}.d.ts");
            let dts_content = emit_react_dts(&lowered);
            match check_or_write(&dts_path, &dts_content, check_only) {
                Ok(true) => {}
                Ok(false) => drifted.push(dts_path),
                Err(e) => {
                    eprintln!("pc-react: {e}");
                    std::process::exit(1);
                }
            }
        }
        if !check_only {
            println!("compiled {path_str} -> {tsx_path} + {css_path}");
        }
    }

    if !drifted.is_empty() {
        eprintln!("pc-react: generated files are out of sync with .pc sources:");
        for f in &drifted {
            eprintln!("  - {f}");
        }
        eprintln!("Run `pnpm pc:build` to regenerate.");
        std::process::exit(1);
    }
}
