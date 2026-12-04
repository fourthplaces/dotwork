# LayerThing import into Dotwork

Phase 0 imports a source snapshot from `git@github.com:fourthplaces/layerthing.git`,
commit `7961c57ccecbf1014043a8b7dd79df0dfb255835` ("Roadmap: ways to make the graph
a better view of what a look is doing"). The code is owned in this repository;
there is no submodule or runtime dependency on another checkout.

The native shell and temporary Swift engine live in `designers/layerthing-macos/`.
Upstream `Bridge/`, `Spices/`, and `examples/` live at the Dotwork root under
`libs/bridge/`, `libs/spices/`, and `examples/`. XcodeGen bundles the shared resource
folders directly. `LTSourceRoot` names the Dotwork root for development resource
watching, examples, Help, and the CLI path. Generated Xcode projects and build
products are ignored.

The original 36 App test files are retained. Swift 6.2.4 required explicit numeric
types in viewport rounding and in three test helpers (resampler RMS, board
positions/dial JSON, and graph positions). Their formulas, expected values, and assertions
are unchanged. Engine example/export tests were relocated to the shared assets.
No engine behavior or native UI was replaced in this phase.

`libs/bridge/states.vectors.json` is byte-identical to upstream. Its test harness
now supports Node as well as JavaScriptCore. JavaScriptCore compares exactly;
Node allows four relative machine epsilons for state and curve results because
V8's transcendental math differs in the last few bits. Dial clamp checks remain
exact on both runtimes. Neither vectors nor evaluated engine code were changed.

Run verification from the Dotwork root:

```sh
pnpm install
pnpm check:dotwork
node libs/bridge/states.test.js
AGENT_NAME=dotwork make -C designers/layerthing-macos agent-verify
AGENT_NAME=dotwork cargo test --manifest-path libs/rust/dotwork-brushwork/Cargo.toml --locked
```

The App tests are hostless. Engine socket tests create their own temporary
sockets and explicitly disable app auto-launch. Do not run `make run` against
the designer's app. Any later app smoke test must use the isolated headless
procedure in the root unified-engine plan.

Phase 1 creates the nine-crate Rust workspace and ports the core. The current
Swift engine and checked-in WASM binaries remain the parity baselines until the
later phase gates approve their replacements.

## Phase 0 verification — 2026-12-03

- Frozen pnpm install and `pnpm check:dotwork`: passed (Walls 1–14, ten boundary
  regression tests, TypeScript, embed bundle, all configured web tests, and Vite build).
- Bridge vectors: 8,926 checks passed in both Node and JavaScriptCore.
- `AGENT_NAME=dotwork make ... agent-verify`: passed; 205 App tests in 37 reported
  suites and 127 Engine tests. All 36 original App test source files remain present.
- Renamed Brushwork sandbox: `cargo test --locked` compiled successfully (no tests
  exist in this prototype yet).
- Six migrated Python resource routes returned HTTP 200 using an isolated temporary
  project directory. Personal local projects were never opened or modified.
- Agent bundle ID, document handler rank, bundled resources, and `LTSourceRoot` verified.
- Staged-source audit: zero legacy branding, protected personal files, or generated build outputs.
