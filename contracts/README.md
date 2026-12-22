# Executable Contracts — Dotwork

> Visible determinism anchor pointing to Dotwork's canonical compiler specs, walls, and platform parity contracts.

| Contract | File | What It Locks | Verify Command |
|---|---|---|---|
| Architecture walls (1–27) | `scripts/check-walls.mjs` | Crate/package isolation, zero `dotwork-*` in `paperclip`, zero `wgpu`/`naga`/`std::fs` in `dotwork-runtime`, `.machine` shell boundary | `node scripts/check-walls.mjs && pnpm test:walls` |
| Custom engine protocol | `docs/ENGINE_SPEC.md` (`scripts/generate-engine-spec.mjs`) | Pluggable `engines/<name>/` schema, host protocol, zero core bleed | `node scripts/generate-engine-spec.mjs` & `git diff --exit-code docs/ENGINE_SPEC.md` |
| Tinkertank statecharts | `.tinkertank-rev`, `pnpm machine:check` | Studio/Desktop `.machine` compiled statecharts | `pnpm machine:check` |
| Paperclip `.pc` & mount artifacts | `.dotwork/AGENT.md`, `pnpm pc:build` | `.pc` grammar, `--dw-*` tokens, `binding.evidence.v1` | `RUSTC_WRAPPER='' pnpm check:fast` |
| 4-platform `portable-gpu` & Metal/WASM budgets | `scripts/build-rust-wasm.sh`, `scripts/build-swift-xcframeworks.sh` | `<1 MB` `pkg-player` WASM, Metal/Web/Android golden parity | `RUSTC_WRAPPER='' DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer pnpm check:all` |
