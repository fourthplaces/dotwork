# Paperclip v2 Editor Extension (`pc-lsp`)

Syntax highlighting, live diagnostics, completions, inline color swatches, hover cards, go-to-definition, cross-file rename, `pc-fmt` formatting, document outline, and Dotwork Studio CodeLenses for Paperclip v2 (`.pc`) files.

## 1. Build `pc-lsp`

From the Dotwork repo root:

```sh
RUSTC_WRAPPER='' cargo build --release --manifest-path libs/rust/Cargo.toml --bin pc-lsp
```

The binary is written to `libs/rust/target/release/pc-lsp` (or install it onto your `PATH` with `cargo install --path libs/rust/paperclip-lsp`).

## 2. VS Code & Cursor

Zero npm dependencies required — launch directly with the extension folder:

```sh
code --extensionDevelopmentPath="$PWD/editors/vscode-paperclip" .
# or for Cursor:
cursor --extensionDevelopmentPath="$PWD/editors/vscode-paperclip" .
```

Or symlink `editors/vscode-paperclip` into `~/.vscode/extensions/dotwork.paperclip-lang-0.1.0` (or `~/.cursor/extensions/...`).

Settings:
- `paperclip.lspPath` — optional explicit path to `pc-lsp` (auto-discovers `libs/rust/target/{release,debug}/pc-lsp` and `PATH` by default).
- `paperclip.studioUrl` — base URL for `"Open in Dotwork Studio"` and `"Preview Variants"` CodeLenses (default: `http://127.0.0.1:8651/studio/`).

## 3. Zed

Add to your Zed `settings.json`:

```json
{
  "lsp": {
    "pc-lsp": {
      "binary": {
        "path": "pc-lsp",
        "arguments": ["--stdio"]
      }
    }
  },
  "languages": {
    "Paperclip": {
      "language_servers": ["pc-lsp"]
    }
  }
}
```

## 4. Neovim (0.11+ `vim.lsp.config` / `nvim-lspconfig`)

```lua
vim.filetype.add({ extension = { pc = "paperclip" } })

vim.lsp.config("pc_lsp", {
  cmd = { "pc-lsp", "--stdio" },
  filetypes = { "paperclip" },
  root_markers = { "dotwork.json", "project.json", ".git" },
})
vim.lsp.enable("pc_lsp")
```
