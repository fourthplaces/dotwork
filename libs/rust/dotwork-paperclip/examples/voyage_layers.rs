//! Compile the multi-file `examples/paperclip/boat-voyage/pc/passage.pc` Brushwork book for the
//! layer editor and print the plain Book JSON on stdout.
//!
//! ```sh
//! RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-paperclip \
//!   --example voyage_layers > dist/brushwork-comparison/voyage.json
//! ```
//!
//! `tests/voyage_layers.rs` includes this file so the tests and the example share one compile path.

use std::path::{Path, PathBuf};

use dotwork_paperclip::paperclip::{validate_graph, Diagnostic, DiagnosticSeverity, PcGraph};
use dotwork_paperclip::{dotwork_schema_registry, load_brushwork_paintings, lower_book_with_source_map, LoweredBook};

/// The boat-voyage example project (holds `pc/` and `assets/paintings/`).
pub fn voyage_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/paperclip/boat-voyage")
}

/// Load `entry` from disk with all its imports, reject schema errors, and lower it with the real
/// sampled paintings under `project_root/assets/paintings`.
pub fn compile_voyage(project_root: &Path, entry: &Path) -> Result<(PcGraph, LoweredBook), String> {
    let graph = PcGraph::load_fs(entry)?;
    let errors: Vec<Diagnostic> = validate_graph(&graph, &dotwork_schema_registry())
        .into_iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .collect();
    if !errors.is_empty() {
        return Err(format!("{}: schema errors: {errors:?}", entry.display()));
    }
    let paintings = load_brushwork_paintings(Some(project_root), None);
    let lowered = lower_book_with_source_map(&graph, None, &paintings)?;
    Ok((graph, lowered))
}

#[allow(dead_code)]
fn main() {
    let root = voyage_root();
    match compile_voyage(&root, &root.join("pc/passage.pc")) {
        Ok((_, lowered)) => println!("{}", lowered.book.to_json()),
        Err(e) => {
            eprintln!("voyage_layers: {e}");
            std::process::exit(1);
        }
    }
}
