//! `pc-lsp`: Paperclip v2 Language Server Protocol binary (stdio JSON-RPC 2.0),
//! preloaded with all first-party Dotwork & Paperclip target schemas (`html`, `swiftui`,
//! `compose`, `dotwork/skin`, `dotwork/brushwork`) plus automatic project `engines/*/schema.json` discovery.

#![forbid(unsafe_code)]

use std::io::{self, BufReader, BufWriter};
use std::process::ExitCode;

use dotwork_paperclip::{dotwork_linter_registry, dotwork_schema_registry};
use paperclip_lsp::LspServer;

fn main() -> ExitCode {
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("pc-lsp {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!(
                    "pc-lsp {} — Paperclip v2 Language Server (stdio JSON-RPC 2.0)",
                    env!("CARGO_PKG_VERSION")
                );
                println!("Usage: pc-lsp [--stdio] [--version] [--help]");
                return ExitCode::SUCCESS;
            }
            "--stdio" => {}
            other => {
                eprintln!("pc-lsp: ignoring unrecognized argument `{other}`");
            }
        }
    }

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let mut server =
        LspServer::with_registries(dotwork_schema_registry(), dotwork_linter_registry());

    match server.run_stdio(&mut reader, &mut writer) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("pc-lsp: fatal I/O error: {err}");
            ExitCode::from(1)
        }
    }
}
