//! Pack one inline Brushwork `BookDocument` (JSON on stdin) into a `.dotwork` ZIP on stdout.
//!
//! RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-compiler \
//!     --example pack_brushwork < book.json > study.dotwork
use std::io::{self, Write};

use dotwork_compiler::export::{bundle_for_book, BuildOptions, Container};
use dotwork_runtime::schema::book::BookDocument;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let book: BookDocument = serde_json::from_reader(io::stdin().lock())?;
    let packed = bundle_for_book(&book, "brushwork-study", &BuildOptions::default())?;
    let bytes = packed.to_bytes(Container::Zip)?;
    io::stdout().lock().write_all(&bytes)?;
    Ok(())
}
