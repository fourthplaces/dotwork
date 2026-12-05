#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::Path;

use paperclip::{FsFileLoader, PcGraph};
use paperclip_html::{emit_react_dts, emit_react_tsx, lower_html_css};

fn main() {
    let mut emit_dts = false;
    let mut files = Vec::new();
    for arg in env::args().skip(1) {
        if arg == "--dts" {
            emit_dts = true;
        } else {
            files.push(arg);
        }
    }
    if files.is_empty() {
        eprintln!("Usage: pc-react [--dts] <file.pc> [...]");
        std::process::exit(1);
    }

    let loader = FsFileLoader;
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

        fs::write(&css_path, &lowered.css).unwrap_or_else(|e| {
            eprintln!("pc-react: failed to write {css_path}: {e}");
            std::process::exit(1);
        });
        fs::write(&tsx_path, emit_react_tsx(&lowered, &css_import)).unwrap_or_else(|e| {
            eprintln!("pc-react: failed to write {tsx_path}: {e}");
            std::process::exit(1);
        });
        if emit_dts {
            let dts_path = format!("{path_str}.d.ts");
            fs::write(&dts_path, emit_react_dts(&lowered)).unwrap_or_else(|e| {
                eprintln!("pc-react: failed to write {dts_path}: {e}");
                std::process::exit(1);
            });
        }
        println!("compiled {path_str} -> {tsx_path} + {css_path}");
    }
}
