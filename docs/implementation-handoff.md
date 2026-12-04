# Dotwork implementation handoff

Phase 1 passed its verification gates at `87e4545`. The latest verified `dev` commit, `9ebd9cc`, adds the regression contract for the eight shipped starter modules. The branch containing this document, `codex/phase-2-progress`, holds the subsequent Phase 2 implementation. The initial handoff was `ff87589`. Its full Rust and web gates fail. Phases 3–5 and both issue sign-offs are open.

## What has been verified

| Scope | Result |
| --- | --- |
| Phase 1 shared core | 505 Rust tests passed, as did strict workspace Clippy and `pnpm check:dotwork`. Coverage includes schema upgrades, shader compilation, evaluation, studio commands and undo, the filesystem workspace store, and skin compilation. |
| Phase 1 macOS baseline | Isolated `agent-verify` passed 205 app tests and 127 engine tests. A headless run on a temporary board opened two pages and 11 canvases and produced a 1080 × 1350 PNG. These counts predate native migration. |
| Shipped WebAssembly | All nine render-host tests passed again at this checkpoint against the vendored binaries. The golden fixture exercises studio and reader behavior across Currents, Tide, Screen, Poster, Omono, Specks, Riso Print and LayerThing Pop. Browser smoke coverage of those originals and Twin Orbs predates the new UI. |
| Rust project session | 94 targeted Rust tests passed across the evaluator, timeline and studio. A separate replay compared the native project session to the shipped WASM and matched all 27 snapshots or timeline samples, including removal selection, transition defaults, the exact hold boundary, undo and redo. |
| Replacement reader | The optimized Rust reader is installed in `libs/render-host/wasm/pkg-reader`. All nine render-host tests passed with this reader and the shipped studio, including the eight-starter golden fixture. The reader build passed 23 native tests and strict Clippy. In a separate WASM run, the host opened the same Currents artwork from ZIP and JSON, matched the 512-byte uniform arenas across 600 frames, retained a stable arena pointer and reproduced a sampled frame after seeking. |
| Web architecture and state parity | All 15 architecture walls passed. The shared state suite passed all 8,926 checks. The full web gate then stopped during TypeScript compilation. |
| Native player experiments | Packaged Currents scenes produced frames on Apple Metal and Android GLES/Vulkan. A Rust arena benchmark measured 10,000 frames with zero allocations at 0.661 μs/frame. A temporary Android build produced an API 29 AAR for arm64-v8a and x86_64. The shipping Swift and Android bindings still need integration and their own acceptance runs. |

## Phase 2 work to resume

1. **Rebuild the two WASM packages.** The reader now passes the golden checks for first-frame revision, per-layer carry, preparation flags and driver crossing cues. Finish the studio exports, run `scripts/build-rust-wasm.sh`, and run the existing golden tests against both rebuilt packages together. Keep the fixture from `9ebd9cc` as the reference.
2. **Finish the workspace server.** Configuration, host, events and routes are in `libs/rust/dotwork-server/src/`. The crate declares missing `server` and `watch` modules and a missing `dotwork-serve` binary entry point. Exercise HTTP commands, snapshots, SSE/WebSocket changes, save conflicts and external reloads through a roots-only server. Separately exercise arbitrary path opening through the native document host.
3. **Connect the Web Designer.** The board container, pages, graph, dial controls, artwork and activity drawer are present. `designers/dotwork-web/app/src/main.tsx` still needs to provide `onBoardStageElement` and `onArtworkElement` to the app. Verify open/edit/save/reopen against the running server, including undo, attributed activity and revert. Run browser QA on the rebuilt WASM, the example board, and Twin Orbs.
4. **Finish the consumer player.** `libs/player/src/` contains bundle/container reading, ZIP handling, clock, layout and engine code. The package declares core, React, custom-element and embed entry points whose files are missing. Finish those APIs and test imports in a consumer app, SSR poster layout, deterministic frame rendering, progressive assets and runtime trust enforcement.

Reproduce the Phase 2 checks from the repository root. The full Rust tests and Clippy currently stop at the missing modules. The full web check stops at the two missing callbacks.

```sh
RUSTC_WRAPPER='' cargo test --manifest-path libs/rust/Cargo.toml --workspace
RUSTC_WRAPPER='' cargo clippy --manifest-path libs/rust/Cargo.toml --workspace --all-targets -- -D warnings
RUSTC_WRAPPER='' cargo check --manifest-path libs/rust/Cargo.toml -p dotwork-wasm --no-default-features --target wasm32-unknown-unknown
RUSTC_WRAPPER='' cargo test --manifest-path libs/rust/Cargo.toml -p dotwork-eval --test timeline -p dotwork-studio --lib
node libs/bridge/states.test.js
pnpm --filter @dotwork/render-host test
pnpm check:dotwork
```

## Remaining acceptance gates

- **Phase 3.** Complete the unified CLI and its `layerthing` alias, including `serve`, `compile`, `export`, `render`, `check`, `workspace`, `call`, `commands` and `mcp`. Complete the panic-contained C ABI, the generalized frame arena and the Metal buffer write. Verify Swift 6.2 worker callbacks using `private nonisolated static let eventTrampoline: DotworkEventCallback` and a main-actor hop. Test the debug static-library link, release XCFramework and Swift round trip. Verify the shipping Android JNI/Compose integration separately from the temporary AAR.
- **Phase 4.** Move the native designer over one subsystem at a time in plan order. Start with formats and validation, then evaluation and shaders, authoring and undo, CLI/socket/MCP/export, and Brushwork. After each step run `AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify`. Use a temporary copy of the example board and the agent app with `-LTHeadless YES -LTSocket /tmp/lt-dotwork/x.sock` for the command and screenshot smoke test.
- **Phase 5.** Open the same board, WGSL modules and Brushwork book in both designers. Record results for every row of the feature parity matrix. Add and run the root `pnpm check:all` gate and document the toolchains. [Implementation plan and feature matrix](unified-engine-and-designers-plan.md)
- **Issue #1.** Verify the pure-data JSON/ZIP round trip with inherited config and dependency-hashed Medium → Prepare → Bake → Live stages. Cover all ten stress cases, including progressive Brushwork chunks, press metadata and receipts, multi-pass composition, freeze policy and roles, aspect and physical scale, subscriptions and live video, shortest-arc camera springs, SSR and frame sampling, runtime trust, and skin upgrades. Verify the canonical skin and spring contract called out in the issue comment. [Export and player specification](export-and-player-api.md) · [Skin DSL and springs](skin-dsl-and-springs.md) · [Issue #1 acceptance comment](https://github.com/fourthplaces/dotwork/issues/1#issuecomment-7405343910)
- **Issue #2.** Verify configured gallery roots, arbitrary native document opening, revision conflicts and content-addressed blobs through the production clients. Exercise the CLI, server, Swift bridge and generalized frame arena together before closing the issue. [Studio host and Swift FFI specification](studio-host-and-swift-ffi.md) · [Issue #2 acceptance comment](https://github.com/fourthplaces/dotwork/issues/2#issuecomment-7405344556)
