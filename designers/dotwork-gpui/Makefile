.PHONY: pc test desktop run-desktop run-desktop-embed web serve-web

ROOT := $(abspath ../..)
PC_GPUI := $(ROOT)/libs/rust/target/debug/pc-gpui
PC_SRC := $(ROOT)/libs/ui/src/studio-ui.dotproj/pc
PC_OUT := crates/dotwork-gpui-studio/src/pc

pc:
	cd $(ROOT)/libs/rust && RUSTC_WRAPPER='' cargo build -p paperclip-gpui --bin pc-gpui
	$(PC_GPUI) $(PC_SRC)/tokens.pc --out $(PC_OUT)/tokens.rs
	$(PC_GPUI) $(PC_SRC)/primitives.pc --out $(PC_OUT)/primitives.rs
	$(PC_GPUI) $(PC_SRC)/inspector-controls.pc --out $(PC_OUT)/inspector_controls.rs
	$(PC_GPUI) $(PC_SRC)/left-sidebar.pc --out $(PC_OUT)/left_sidebar.rs
	$(PC_GPUI) $(PC_SRC)/right-panel.pc --out $(PC_OUT)/right_panel.rs
	$(PC_GPUI) $(PC_SRC)/stage-chrome.pc --out $(PC_OUT)/stage_chrome.rs
	$(PC_GPUI) $(PC_SRC)/studio-workspace.pc --out $(PC_OUT)/studio_workspace.rs
	$(PC_GPUI) $(PC_SRC)/board-home.pc --out $(PC_OUT)/board_home.rs

test:
	RUSTC_WRAPPER='' cargo test -p dotwork-studio-machine -p dotwork-gpui-web

desktop:
	DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer RUSTC_WRAPPER='' cargo build -p dotwork-gpui-desktop

run-desktop:
	DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer RUSTC_WRAPPER='' cargo run -p dotwork-gpui-desktop

run-desktop-embed:
	DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer RUSTC_WRAPPER='' cargo run -p dotwork-gpui-desktop -- --embed

web:
	RUSTC_WRAPPER='' wasm-pack build crates/dotwork-gpui-web --target web --out-dir ../../web/pkg --dev --no-opt

serve-web: web
	python3 -m http.server 4180 --directory web
