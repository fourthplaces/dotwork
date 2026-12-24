import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { spawnSync } from 'node:child_process';
import test from 'node:test';

const checker = join(import.meta.dirname, 'check-walls.mjs');
function check(files) {
  const root = mkdtempSync(join(tmpdir(), 'dotwork-walls-'));
  try {
    for (const folder of ['libs/stage-protocol', 'libs/a2ui', 'libs/bundler-core', 'libs/vite', 'libs/live-bar', 'libs/particle-shapes', 'libs/particle-host', 'libs/render-host', 'libs/player', 'libs/code-runtime', 'libs/html-host', 'libs/pc-dom', 'libs/ui', 'libs/studio', 'designers/dotwork-web/app', 'designers/dotwork-desktop']) {
      mkdirSync(join(root, folder), { recursive: true });
    }
    for (const [path, text] of Object.entries(files)) {
      const full = join(root, path);
      mkdirSync(dirname(full), { recursive: true });
      writeFileSync(full, text);
    }
    const run = spawnSync(process.execPath, [checker, '--root', root], { encoding: 'utf8' });
    assert.ifError(run.error);
    return { status: run.status, output: run.stdout + run.stderr };
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

test('both designers may use shared libraries including @dotwork/ui and @dotwork/studio', () => {
  const run = check({
    'libs/stage-protocol/package.json': '{"name":"@dotwork/stage-protocol"}',
    'libs/ui/package.json': '{"name":"@dotwork/ui"}',
    'libs/ui/src/index.ts': "export { view } from './view.ts';",
    'libs/ui/src/metal.ts': "export { view } from './view.ts';",
    'libs/ui/src/view.ts': 'export const view = 1;',
    'designers/dotwork-web/app/src/main.ts': "import { view } from '@dotwork/ui/metal';",
    'designers/dotwork-desktop/src/App.ts': "import { view } from '@dotwork/ui/metal';",
    'designers/native-studio/host.js': "import '@dotwork/stage-protocol';",
  });
  assert.equal(run.status, 0, run.output);
});

for (const statement of [
  "import '../../designers/dotwork-web/app/view.js';",
  "export { view } from '../../designers/dotwork-web/app/view.js';",
  "const view = import('../../designers/dotwork-web/app/view.js');",
  "const view = require('../../designers/dotwork-web/app/view.js');",
]) {
  test(`wall 13 rejects shared scripts importing a designer: ${statement}`, () => {
    const run = check({ 'libs/tools/build.js': statement });
    assert.equal(run.status, 1, run.output);
    assert.match(run.output, /wall 13/);
  });
}

test('wall 13 resolves package aliases and manifest dependencies', () => {
  const run = check({
    'designers/dotwork-web/app/package.json': '{"name":"@dotwork/web-designer"}',
    'libs/helper/src/index.ts': "import type { View } from '@dotwork/web-designer';",
    'libs/helper/package.json': '{"name":"helper","devDependencies":{"@dotwork/web-designer":"workspace:*"}}',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 13  libs\/helper\/src\/index.ts/);
  assert.match(run.output, /wall 13  libs\/helper\/package.json/);
});

test('wall 14 rejects cross-designer paths and package aliases', () => {
  const run = check({
    'designers/dotwork-web/app/package.json': '{"name":"@dotwork/web-designer"}',
    'designers/native-studio/host.js': "import '../dotwork-web/app/view.js';\nimport '@dotwork/web-designer';",
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 14/g) ?? []).length, 2, run.output);
});

test('walls cover Cargo path dependencies, Swift packages and module imports', () => {
  const run = check({
    'libs/rust/core/Cargo.toml': '[dependencies]\nshell = { path = "../../../designers/native" }',
    'designers/native/Engine/Package.swift': 'let package = Package(name: "NativeEngine")',
    'libs/swift/Package.swift': '.package(path: "../../designers/native/Engine")',
    'libs/swift/Bridge.swift': 'import NativeEngine',
    'designers/web/Cargo.toml': '[dependencies]\nshell = { path = "../native" }',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 13/g) ?? []).length, 3, run.output);
  assert.match(run.output, /wall 14/);
});

test('walls cover stylesheet imports and C headers', () => {
  const run = check({
    'libs/helper/style.css': '@import "../../designers/dotwork-desktop/src/styles.css";',
    'libs/native/bridge.h': '#include "../../designers/native-studio/BridgeKit/bridge.h"',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 13/g) ?? []).length, 2, run.output);
});

test('moved studio domains still enforce sibling imports, purity and dispatch ownership', () => {
  const run = check({
    'libs/studio/src/domains/stage/stageLogic.ts': "import '../canvas/state.ts';\nconst t = Date.now();",
    'libs/studio/src/domains/stage/hostPort.ts': "dispatch({ type: 'canvas/Changed' });",
    'libs/particle-shapes/src/bad.js': "import '../../render-host/src/index.ts';",
  });
  assert.equal(run.status, 1, run.output);
  for (const wall of [1, 6, 7, 12]) assert.match(run.output, new RegExp(`wall ${wall} `));
});

test('wall 2 + wall 7b + wall 9 ban legacy dual systems, legacy event buses, in command escape hatches, impure .pure.ts, and container hostPort imports', () => {
  const run = check({
    'libs/studio/src/app/cow.ts': 'export function produceCow(x: unknown) { return x; }\n',
    'libs/studio/src/app/reducer.ts': 'export const rootReducer = (s: unknown) => s;\n',
    'libs/studio/src/app/events.ts': 'export type DotworkEvent = { type: "ui/noop" };\n',
    'libs/studio/src/app/machineTypes.ts': 'export type LegacyMachine = unknown;\n',
    'libs/studio/src/domains/stage/events.ts': 'export type StageEvent = { type: "stage/noop" };\n',
    'libs/studio/src/domains/stage/reducer.ts': 'export function stageReducer() {}\n',
    'libs/studio/src/domains/stage/engine.ts': 'export function stageEngine() {}\n',
    'designers/dotwork-desktop/src/machine/events.ts': 'export type DesktopEvent = { type: "desktop/noop" };\n',
    'designers/dotwork-desktop/src/App.tsx': 'export const x = useDesktopSend();\nexport function route(event: { type: string }) { switch (event.type) { default: return; } }\nexport const sub = subscribeHostFocus;\n',
    'libs/studio/src/containers/Bad.tsx': "import '../domains/stage/hostPort.ts';\nexport const send = useSend();\nexport const m = createMachine({ initialState: {} });\n",
    'libs/studio/machines/bad.machine': 'context bad (layer: domain) { in command(kind: string) }\n',
    'libs/studio/src/machines/contexts/bad.pure.ts': 'export const bad = () => Date.now();\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 2 .*app\/cow\.ts/, run.output);
  assert.match(run.output, /wall 2 .*app\/reducer\.ts/, run.output);
  assert.match(run.output, /wall 2 .*app\/events\.ts/, run.output);
  assert.match(run.output, /wall 2 .*app\/machineTypes\.ts/, run.output);
  assert.match(run.output, /wall 2 .*domains\/stage\/events\.ts/, run.output);
  assert.match(run.output, /wall 2 .*domains\/stage\/reducer\.ts/, run.output);
  assert.match(run.output, /wall 2 .*domains\/stage\/engine\.ts/, run.output);
  assert.match(run.output, /wall 2 .*machine\/events\.ts/, run.output);
  assert.match(run.output, /wall 2 .*App\.tsx.*useDesktopSend/, run.output);
  assert.match(run.output, /wall 2 .*App\.tsx.*switch \(event\.type\)/, run.output);
  assert.match(run.output, /wall 2 .*App\.tsx.*subscribeHostFocus/, run.output);
  assert.match(run.output, /wall 2 .*containers\/Bad\.tsx.*useSend/, run.output);
  assert.match(run.output, /wall 2 .*containers\/Bad\.tsx.*createMachine/, run.output);
  assert.match(run.output, /wall 9 .*containers\/Bad\.tsx/, run.output);
  assert.match(run.output, /wall 2 .*machines\/bad\.machine/, run.output);
  assert.match(run.output, /wall 7 .*contexts\/bad\.pure\.ts/, run.output);
});

test('wall 15 keeps libs/rust/dotwork-runtime pure and zero-I/O and forbids dotwork-player-ffi in dotwork-wasm', () => {
  const run = check({
    'libs/rust/dotwork-runtime/Cargo.toml': '[dependencies]\nwgpu = "24"\nnaga = "24"\n',
    'libs/rust/dotwork-runtime/src/bad.rs': 'use std::fs;\nuse dotwork_studio::Host;\n',
    'libs/rust/dotwork-wasm/Cargo.toml': '[dependencies]\ndotwork-player-ffi.workspace = true\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 15/g) ?? []).length, 5, run.output);
});

test('wall 16 enforces zero external host leakage in libs/ and designers/dotwork-web/', () => {
  const run = check({
    'libs/rust/dotwork-core/src/leak.rs': '// layerthing reference\n',
    'libs/player/src/leak.ts': 'export const ext = ".layerthing";\n',
    'designers/dotwork-web/app/src/leak.ts': 'export const s = "LTDials";\n',
    'libs/spices/leak.wgsl': '// lt_vertex\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 16/g) ?? []).length, 4, run.output);
});

test('wall 17 keeps libs/studio portable with zero hardcoded /api/, localStorage, or window.history', () => {
  const run = check({
    'libs/studio/src/bad.ts': 'export function bad() { localStorage.setItem("x", "1"); window.history.replaceState(null, "", "/"); return fetch("/api/projects"); }\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 17/g) ?? []).length, 3, run.output);
});

test('wall 5 rejects deep imports into any shared library internal src/ or wasm/ paths', () => {
  const run = check({
    'designers/dotwork-web/app/src/main.tsx': "import { x } from '../../../../libs/render-host/wasm/pkg-studio/runtime_wasm.js';\nimport { y } from '../../../../libs/studio/src/app/reducer.ts';\n",
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 5 /g) ?? []).length, 2, run.output);
});

test('wall 21b + wall 9b + wall 13 enforce dumb-UI browser API purity, container purity, and vite/bundler-core coverage', () => {
  const run = check({
    'libs/ui/src/views/BadTile.tsx': 'export const Bad = () => document.documentElement.getAttribute("data-pc-variant");\n',
    'libs/ui/src/views/BadNet.tsx': 'export const go = () => fetch("/api/x");\n',
    'libs/studio/src/containers/BadContainer.tsx': 'export const Bad = () => { window.addEventListener("keydown", () => {}); return null; };\n',
    'libs/studio/src/DotworkStudio.tsx': 'import { ShortcutsModal } from "@dotwork/ui"; export const x = ShortcutsModal;\n',
    'designers/dotwork-desktop/src/components/BadView.tsx': 'export const x = () => localStorage.getItem("k");\n',
    'libs/vite/src/badImport.ts': 'import "../../../designers/dotwork-web/app/main.ts";\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 21 .*libs\/ui\/src\/views\/BadTile\.tsx/, run.output);
  assert.match(run.output, /wall 21 .*libs\/ui\/src\/views\/BadNet\.tsx/, run.output);
  assert.match(run.output, /wall 9 .*libs\/studio\/src\/containers\/BadContainer\.tsx/, run.output);
  assert.match(run.output, /wall 9 .*libs\/studio\/src\/DotworkStudio\.tsx/, run.output);
  assert.match(run.output, /wall 21 .*designers\/dotwork-desktop\/src\/components\/BadView\.tsx/, run.output);
  assert.match(run.output, /wall 13 .*libs\/vite\/src\/badImport\.ts/, run.output);
});

test('wall 21 rejects useEffect in non-allowlisted libs/ui views and allows pure useReducer', () => {
  const bad = check({
    'libs/ui/src/views/panels/InspectorView.tsx': 'export function InspectorView() { useEffect(() => {}, []); return null; }\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 21 /);

  const good = check({
    'libs/ui/src/views/panels/InspectorView.tsx': 'export function InspectorView() { const [s, d] = useReducer((x) => x, 0); return [s, d]; }\n',
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 18c keeps libs/rust/paperclip-lsp free of dotwork-* deps and references', () => {
  const run = check({
    'libs/rust/paperclip-lsp/Cargo.toml': '[dependencies]\ndotwork-paperclip.workspace = true\n',
    'libs/rust/paperclip-lsp/src/bad.rs': 'use dotwork_paperclip::dotwork_schema_registry;\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 18 /g) ?? []).length, 2, run.output);
});

test('wall 18 + wall 18f protect paperclip core and paperclip-mount isolation including renamed deps, table headers, and grouped/aliased std imports', () => {
  const bad = check({
    'libs/rust/paperclip/Cargo.toml': '[dependencies]\npm = { package = "paperclip-mount", path = "../paperclip-mount" }\n[dependencies.dotwork-runtime]\npath = "../dotwork-runtime"\n',
    'libs/rust/paperclip-mount/Cargo.toml': '[dependencies]\ndw = { package = "dotwork-runtime", path = "../dotwork-runtime" }\n[dependencies.dotwork-env]\npath = "../dotwork-env"\n',
    'libs/rust/paperclip-mount/src/bad_io.rs': 'use std::{collections::{BTreeMap, HashMap}, fs};\npub fn leak() { let _ = dotwork_runtime::foo(); }\n',
    'libs/rust/paperclip-mount/src/bad_alias.rs': 'use std as st;\npub fn alias() { let _ = st::fs::read("x"); }\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 18 .*libs\/rust\/paperclip\/Cargo\.toml/, bad.output);
  assert.match(bad.output, /wall 18 .*libs\/rust\/paperclip-mount\/Cargo\.toml/, bad.output);
  assert.match(bad.output, /wall 18 .*libs\/rust\/paperclip-mount\/src\/bad_io\.rs.*zero-I\/O/, bad.output);
  assert.match(bad.output, /wall 18 .*libs\/rust\/paperclip-mount\/src\/bad_io\.rs.*Dotwork-agnostic/, bad.output);
  assert.match(bad.output, /wall 18 .*libs\/rust\/paperclip-mount\/src\/bad_alias\.rs.*zero-I\/O/, bad.output);

  const good = check({
    'libs/rust/paperclip-mount/Cargo.toml': '[dependencies]\nserde.workspace = true\nserde_json.workspace = true\n',
    'libs/rust/paperclip-mount/src/pure.rs': 'use std::collections::BTreeMap;\npub fn ok() -> usize { 1 }\n',
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 19 forbids retired dotwork-studio, StudioHost, pkg-studio, and pkg-reader references', () => {
  const run = check({
    'libs/rust/dotwork-server/Cargo.toml': '[dependencies]\ndotwork-studio.workspace = true\n',
    'libs/rust/dotwork-server/src/bad.rs': 'pub struct X(StudioHost);\n',
    'libs/player/src/bad.ts': "import { x } from '@dotwork/render-host/reader';\n",
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 19 /g) ?? []).length, 3, run.output);
});

test('wall 5 + wall 15 + wall 18e + wall 19 forbid desktop CSS, /conversations/, dotwork-paperclip subprocesses, and WebKit in DotworkPlayer', () => {
  const run = check({
    'designers/dotwork-desktop/src/styles.css': '.desk { color: red; }',
    'designers/dotwork-desktop/src/chat.ts': 'fetch(`${ep}/conversations/main`);',
    'libs/studio/src/session/badChat.ts': 'fetch(`${ep}/conversations/main`);',
    'libs/rust/dotwork-paperclip/src/bad_env.rs': 'use std::process::Command; pub fn run() { let _ = Command::new("sh"); }\n',
    'libs/swift/Sources/DotworkPlayer/Bad.swift': 'import Foundation\nimport WebKit\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 5 .*designers\/dotwork-desktop\/src\/styles\.css/, run.output);
  assert.match(run.output, /wall 19 .*designers\/dotwork-desktop\/src\/chat\.ts/, run.output);
  assert.match(run.output, /wall 19 .*libs\/studio\/src\/session\/badChat\.ts/, run.output);
  assert.match(run.output, /wall 18 .*libs\/rust\/dotwork-paperclip\/src\/bad_env\.rs/, run.output);
  assert.match(run.output, /wall 15 .*libs\/swift\/Sources\/DotworkPlayer\/Bad\.swift/, run.output);
});

test('wall 22 + wall 23 + wall 24 enforce surface isolation, zero inline JS in Rust, and view/controller purity', () => {
  const run = check({
    'libs/studio/src/TargetLeak.ts': 'export const isCustom = (targetId: string) => targetId.startsWith("custom/");\n',
    'libs/ui/src/views/stage/Bolted.tsx': 'export const X = () => <iframe src="/surface/a.pc" />;\n',
    'libs/code-runtime/src/webSurfaceHost.ts': 'export const s = "allow-scripts allow-modals";\n',
    'libs/rust/dotwork-server/src/bad_surface.rs': 'const H: &str = "<script type=\\"module\\">function defineWebEngine(){}</script>";\n',
    'libs/code-runtime/src/bad_cast.ts': 'export const f = ({ kind: "ready" } as unknown as RendererFact); window.postMessage({}, "*");\n',
    'examples/paperclip/engines/demo/engine.ts': 'window.addEventListener("keydown", () => new AudioContext());\n',
    'examples/paperclip/engines/demo/model.ts': 'import { c } from "./controller.ts"; export const x = c;\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 20 .*libs\/studio\/src\/TargetLeak\.ts/, run.output);
  assert.match(run.output, /wall 22 .*libs\/ui\/src\/views\/stage\/Bolted\.tsx/, run.output);
  assert.match(run.output, /wall 22 .*libs\/code-runtime\/src\/webSurfaceHost\.ts/, run.output);
  assert.match(run.output, /wall 23 .*libs\/rust\/dotwork-server\/src\/bad_surface\.rs/, run.output);
  assert.match(run.output, /wall 24 .*libs\/code-runtime\/src\/bad_cast\.ts/, run.output);
  assert.match(run.output, /wall 24 .*examples\/paperclip\/engines\/demo\/engine\.ts/, run.output);
  assert.match(run.output, /wall 24 .*examples\/paperclip\/engines\/demo\/model\.ts/, run.output);
});

test('hardened walls resist string-URL comment blinding, workspace dep bypass, and nested-paren wildcard postMessage', () => {
  const run = check({
    'libs/studio/src/UrlBlind.ts': 'export const u = "https://example.com"; localStorage.setItem("a", "b");\n',
    'libs/rust/dotwork-runtime/Cargo.toml': '[package]\nname = "dotwork-runtime"\n[dependencies]\nwgpu.workspace = true\n',
    'libs/code-runtime/src/bad_nested.ts': 'export const send = (w: Window, x: unknown) => w.postMessage(JSON.stringify(x), "*");\n',
    'designers/dotwork-desktop/src/bad_post.ts': 'export const send = (w: Window) => w.parent.postMessage({ ok: true }, "*");\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 17 .*libs\/studio\/src\/UrlBlind\.ts/, run.output);
  assert.match(run.output, /wall 15 .*libs\/rust\/dotwork-runtime\/Cargo\.toml/, run.output);
  assert.match(run.output, /wall 24 .*libs\/code-runtime\/src\/bad_nested\.ts/, run.output);
  assert.match(run.output, /wall 24 .*designers\/dotwork-desktop\/src\/bad_post\.ts/, run.output);
});

test('wall 5b keeps libs/a2ui host-agnostic, React-free in protocol/store, and SSR-isolated in server.ts', () => {
  const run = check({
    'libs/a2ui/src/protocol.ts': "import React from 'react';\nexport const x = React;\n",
    'libs/a2ui/src/store.ts': "import { x } from '@dotwork/studio';\nexport const y = x;\n",
    'libs/a2ui/src/react.tsx': "import { renderToStaticMarkup } from 'react-dom/server';\nexport const z = renderToStaticMarkup;\n",
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 5 .*libs\/a2ui\/src\/protocol\.ts:.*React-free/, run.output);
  assert.match(run.output, /wall 5 .*libs\/a2ui\/src\/store\.ts:.*host-agnostic/, run.output);
  assert.match(run.output, /wall 5 .*libs\/a2ui\/src\/react\.tsx:.*react-dom\/server/, run.output);
});

test('wall 15c/15d keeps dotwork-designer-core pure zero-I/O, isolated from dotwork-wasm, and DotworkDesigner WebKit-free', () => {
  const run = check({
    'libs/rust/dotwork-designer-core/Cargo.toml': '[dependencies]\ndotwork-server.workspace = true\ntokio = "1"\n',
    'libs/rust/dotwork-designer-core/src/bad.rs': 'use std::fs;\nuse wgpu::Device;\n',
    'libs/rust/dotwork-designer-wasm/Cargo.toml': '[dependencies]\ndotwork-player-ffi.workspace = true\n',
    'libs/rust/dotwork-wasm/Cargo.toml': '[dependencies]\ndotwork-designer-core.workspace = true\n',
    'libs/swift/Sources/DotworkDesigner/BadWebView.swift': 'import WebKit\nlet w: WKWebView? = nil\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.equal((run.output.match(/wall 15/g) ?? []).length, 7, run.output);
  assert.match(run.output, /wall 15 .*BadWebView\.swift.*WebKit/, run.output);
});

test('wall 18d + wall 20c/20d prevent target arg leaks, hero-peel protocol leaks, and shadow editGroup', () => {
  const run = check({
    'libs/rust/paperclip/src/schema.rs': 'pub const COMMON_INSTANCE_ARGS: &[&str] = &["id", "mode", "at"];\n',
    'libs/rust/dotwork-server/src/exploration/protocol.rs': 'pub trait HostCapabilities { fn peel_hero(&self); }\n',
    'libs/rust/dotwork-server/src/vision.rs': 'pub enum HeroRole { SkyBase }\n',
    'libs/rust/dotwork-server/src/sessions/brushwork_transforms.rs': 'fn hold_group_edits() {}\n',
    'libs/studio/src/session/brushworkTransform.ts': 'export const backplateGroupSiblings = () => [];\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 18 .*paperclip\/src\/schema\.rs/, run.output);
  assert.match(run.output, /wall 20 .*exploration\/protocol\.rs/, run.output);
  assert.match(run.output, /wall 20 .*vision\.rs/, run.output);
  assert.match(run.output, /wall 20 .*brushwork_transforms\.rs/, run.output);
  assert.match(run.output, /wall 20 .*brushworkTransform\.ts/, run.output);
});

test('wall 20e + wall 3b enforce Studio Bring-Your-Own-View and Brushwork-free render-host', () => {
  const run = check({
    'libs/studio/src/DotworkStudio.tsx': 'const onCanvasMount = () => createMainStageHost({});\n',
    'libs/studio/src/containers/Stage.tsx': 'export const Stage = (p: { onCanvasMount: () => void }) => p;\n',
    'libs/studio/src/session/pcActions.ts': 'export const x = brushworkEnginePlugin.targetId;\n',
    'libs/studio/src/session/wsSessionSync.ts': 'export const x = activeProj.engine === "particle";\n',
    'libs/render-host/src/brushworkWasm.ts': 'export const x = "pkg-brushwork";\n',
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 20 .*DotworkStudio\.tsx/, run.output);
  assert.match(run.output, /wall 20 .*Stage\.tsx/, run.output);
  assert.match(run.output, /wall 20 .*pcActions\.ts/, run.output);
  assert.match(run.output, /wall 20 .*wsSessionSync\.ts/, run.output);
  assert.match(run.output, /wall 3 .*render-host\/src\/brushworkWasm\.ts/, run.output);
});

test('wall 15e + wall 19b keep dotwork-runtime Brushwork-free, dotwork-brushwork pure, and stage-protocol BookDocument-free', () => {
  const run = check({
    'libs/rust/dotwork-runtime/Cargo.toml': '[dependencies]\ndotwork-brushwork.workspace = true\n',
    'libs/rust/dotwork-runtime/src/lib.rs': 'pub mod brushwork;\npub fn from_book() {}\n',
    'libs/rust/dotwork-runtime/src/schema/book.rs': 'pub struct BookDocument;\n',
    'libs/rust/dotwork-brushwork/src/bad.rs': 'use std::fs;\nuse wgpu::Device;\n',
    'libs/rust/dotwork-wasm/Cargo.toml': '[dependencies]\ndotwork-brushwork.workspace = true\n',
    'libs/stage-protocol/src/protocol.ts':
      "export type BookDocument = { scenes: unknown[]; suggestedLook?: string };\nexport type RenderedEntity = { id: string };\nexport type Adapter<TBook> = { b: TBook };\nexport type Cmd = { kind: 'transitionState' } | { kind: 'bindDriver' } | { kind: 'setBook'; dotCount: number } | { kind: 'bookLoaded' } | { kind: 'setLookOverrides' };\n",
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 15 .*dotwork-runtime\/Cargo\.toml/, run.output);
  assert.match(run.output, /wall 15 .*dotwork-runtime\/src\/lib\.rs/, run.output);
  assert.match(run.output, /wall 15 .*dotwork-runtime\/src\/schema\/book\.rs/, run.output);
  assert.match(run.output, /wall 15 .*dotwork-brushwork\/src\/bad\.rs/, run.output);
  assert.match(run.output, /wall 15 .*dotwork-wasm\/Cargo\.toml/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*BookDocument/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*RenderedEntity/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*transitionState/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*bindDriver/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*suggestedLook/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*setBook/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*bookLoaded/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*setLookOverrides/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*dotCount/, run.output);
  assert.match(run.output, /wall 19 .*stage-protocol\/src\/protocol\.ts.*TBook/, run.output);
});

test('wall 2 forbids direct immer and legacy @fourthplaces/machine imports (zero dual systems)', () => {
  const run = check({
    'libs/studio/src/bad.ts':
      "import { produce } from 'immer';\nimport { createMachine } from '@fourthplaces/machine';\nexport const x = [produce, createMachine];\n",
    'designers/dotwork-desktop/src/bad.tsx':
      "import { useSelector } from '@fourthplaces/machine/react';\nexport const y = useSelector;\n",
  });
  assert.equal(run.status, 1, run.output);
  assert.match(run.output, /wall 2 .*libs\/studio\/src\/bad\.ts.*immer/, run.output);
  assert.match(run.output, /wall 2 .*libs\/studio\/src\/bad\.ts.*@fourthplaces\/machine/, run.output);
  assert.match(run.output, /wall 2 .*designers\/dotwork-desktop\/src\/bad\.tsx.*@fourthplaces\/machine\/react/, run.output);
});

test('wall 2c rejects dead pub facts, unhandled inputs, and uncalled inputs in .machine files', () => {
  const bad = check({
    'libs/studio/machines/demo.machine': `context demo (layer: domain) {
  in handledAndCalled()
  in neverHandled()
  in neverCalled()
  pub fact ghostEvent()
  machine core {
    initial state idle {
      on handledAndCalled -> idle
      on neverCalled -> idle
    }
  }
}\n`,
    'libs/studio/src/caller.ts': 'export const run = (demo: any) => demo.in.handledAndCalled();\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 2 .*demo\.machine.*dead pub fact 'ghostEvent'/, bad.output);
  assert.match(bad.output, /wall 2 .*demo\.machine.*dead input 'neverHandled'/, bad.output);
  assert.match(bad.output, /wall 2 .*demo\.machine.*dead input 'neverCalled'/, bad.output);

  const good = check({
    'libs/studio/machines/demo.machine': `context demo (layer: domain) {
  in ping()
  pub fact pong()
  machine core {
    initial state idle {
      on ping -> idle emit pub pong()
    }
  }
}\n`,
    'libs/studio/src/caller.ts': 'export const run = (demo: any) => demo.in.ping();\n',
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 2d rejects module-level mutable state and unannotated mutable closures in guarded files', () => {
  const bad = check({
    'libs/studio/src/domains/stage/hostPort.ts': `let leakedGlobal = 0;
const leakedMap = new Map<string, number>();
const leakedObj = { rev: 0 };
export function touchGlobal() {
  leakedGlobal += 1;
  leakedMap.set('a', 1);
  leakedObj.rev += 1;
}
export function makePort() {
  let hiddenFlag = false;
  const hiddenSet = new Set<string>();
  const hiddenBox = { count: 0 };
  return () => {
    hiddenFlag = !hiddenFlag;
    hiddenSet.add('x');
    hiddenBox.count++;
    return hiddenFlag;
  };
}\n`,
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /module-level mutable state 'leakedGlobal'/, bad.output);
  assert.match(bad.output, /module-level mutable state 'leakedMap'/, bad.output);
  assert.match(bad.output, /module-level mutable state 'leakedObj'/, bad.output);
  assert.match(bad.output, /unannotated mutable closure 'hiddenFlag'/, bad.output);
  assert.match(bad.output, /unannotated mutable closure 'hiddenSet'/, bad.output);
  assert.match(bad.output, /unannotated mutable closure 'hiddenBox'/, bad.output);

  const good = check({
    'libs/studio/src/domains/stage/hostPort.ts': `export function makePort() {
  // @wall-allow-block: io-handle
  let socket: unknown = null;
  const inflight = new Map<string, AbortController>();
  return (id: string, next: unknown) => {
    socket = next;
    inflight.set(id, new AbortController());
    return socket;
  };
}\n`,
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 2d rejects direct StageHost.authoring mutations in designer/hostPort.ts, wsSessionSync.ts, DotworkStudio.tsx and post-await host re-acquisition', () => {
  const bad = check({
    'libs/studio/src/domains/designer/hostPort.ts': `export async function applyAi(getActiveHost: () => any) {
  await Promise.resolve();
  const h = getActiveHost();
  h.authoring.setControl('k', 1);
}\n`,
    'libs/studio/src/session/wsSessionSync.ts': `export function onWs(host: any) {
  host.authoring.fireCue('burst');
}\n`,
    'libs/studio/src/DotworkStudio.tsx': `export function onRelease(host: any) {
  host.authoring.setParam('glow', 2);
}\n`,
    'designers/dotwork-desktop/src/machine/projectDrawerMachine.ts': `export function makeDrawer() {
  // @wall-allow: io-handle
  let activeHtmlHost: any = null;
  return async () => {
    await Promise.resolve();
    activeHtmlHost.loadDoc('stale');
  };
}\n`,
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /designer\/hostPort\.ts.*StageHost\.authoring\.setControl/, bad.output);
  assert.match(bad.output, /wsSessionSync\.ts.*StageHost\.authoring\.fireCue/, bad.output);
  assert.match(bad.output, /DotworkStudio\.tsx.*StageHost\.authoring\.setParam/, bad.output);
  assert.match(bad.output, /designer\/hostPort\.ts.*post-await `getActiveHost\(\)`/, bad.output);
  assert.match(bad.output, /projectDrawerMachine\.ts.*post-await `activeHtmlHost`/, bad.output);

  const good = check({
    'designers/dotwork-desktop/src/machine/projectDrawerMachine.ts': `export function makeDrawer() {
  // @wall-allow: io-handle
  let activeHtmlHost: any = null;
  return async () => {
    const targetHost = activeHtmlHost;
    await Promise.resolve();
    if (activeHtmlHost !== targetHost) return;
    targetHost.loadDoc('fresh');
  };
}\n`,
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 2d rejects raw timers in shells/ports/.io.ts and raw React state hooks in designer shells', () => {
  const bad = check({
    'libs/studio/src/DotworkStudio.tsx': 'export const run = () => setTimeout(() => {}, 1000);\n',
    'libs/studio/src/machines/contexts/session.io.ts': 'export const run = () => window.setInterval(() => {}, 1000);\n',
    'libs/studio/src/containers/BadUseDotwork.tsx': 'export function C() { return useDotwork((s) => s); }\n',
    'libs/studio/src/containers/BadUseState.tsx': 'export function C() { const [x] = useState(0); return x; }\n',
    'designers/dotwork-web/app/src/main.tsx': 'export function App() { const [x] = useState(0); const [y] = React.useReducer((a) => a, 0); return [x, y]; }\n',
    'designers/dotwork-desktop/src/Panel.tsx': 'export function Panel() { const [x] = useState(0); return x; }\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /DotworkStudio\.tsx.*raw `setTimeout\(\)`/, bad.output);
  assert.match(bad.output, /session\.io\.ts.*raw `setInterval\(\)`/, bad.output);
  assert.match(bad.output, /BadUseDotwork\.tsx.*global `useDotwork` hook is retired/, bad.output);
  assert.match(bad.output, /BadUseState\.tsx.*container uses useState/, bad.output);
  assert.match(bad.output, /dotwork-web\/app\/src\/main\.tsx.*raw React `useState\(\)`/, bad.output);
  assert.match(bad.output, /dotwork-web\/app\/src\/main\.tsx.*raw React `useReducer\(\)`/, bad.output);
  assert.match(bad.output, /dotwork-desktop\/src\/Panel\.tsx.*raw React `useState\(\)`/, bad.output);
});

test('wall 2 rejects .machine importing React .tsx views and wall 2d allows read-only let captures', () => {
  const bad = check({
    'designers/dotwork-desktop/machines/types.machine':
      'types desktopTypes {\n  value type Foo from "../../View.tsx"\n}\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /types\.machine.*imports React view module '\.\.\/\.\.\/View\.tsx'/, bad.output);

  const good = check({
    'libs/studio/src/studio/studioRuntime.ts': `export function makeRuntime(cond: boolean) {
  let initialLabel = 'a';
  if (cond) initialLabel = 'b';
  return { getLabel: () => initialLabel };
}\n`,
  });
  assert.equal(good.status, 0, good.output);
});

test('comment stripper handles regex literals and ignores commented-out imports', () => {
  const regexThenViolation = check({
    'libs/studio/src/regexCheck.ts':
      'export const r = /\'/;\nexport const bad = fetch("/api/sessions");\n',
  });
  assert.equal(regexThenViolation.status, 1, regexThenViolation.output);
  assert.match(regexThenViolation.output, /wall 17.*regexCheck\.ts/, regexThenViolation.output);

  const commentedImport = check({
    'libs/studio/src/commented.ts':
      '// import { x } from "../../designers/dotwork-web/app/src/main.tsx";\nexport const ok = 1;\n',
  });
  assert.equal(commentedImport.status, 0, commentedImport.output);
});

test('wall 25 enforces zero-React pc-dom purity and zero-sidecar MountedTarget boundaries', () => {
  const bad = check({
    'libs/pc-dom/src/bad.ts': "import React from 'react';\nimport { x } from '@dotwork/ui';\nexport const v = [React, x];\n",
    'libs/ui/src/surfaces/BadTools.ts': "import React from 'react';\nexport const x = (bus: unknown) => telemetryBus;\n",
    'libs/ui/src/widgets/BadPicker.ts': "import { stage } from '../../../studio/src/machines/contexts/stage.gen.ts';\nexport const y = stage;\n",
    'libs/ui/src/dom/badHelper.ts': "import { createRoot } from 'react-dom/client';\nexport const r = createRoot;\n",
    'libs/studio/src/runtime/badIsland.ts': "import { createMachineGroup } from '../machines/runtime.ts';\nexport const g = createMachineGroup();\n",
    'libs/studio/src/runtime/badUiDom.ts': "export const b = () => document.createElement('button');\n",
    'designers/dotwork-web/app/src/badReact.ts': "import React from 'react';\nexport const r = React;\n",
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/pc-dom\/src\/bad\.ts.*react/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/pc-dom\/src\/bad\.ts.*@dotwork\/ui/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/ui\/src\/surfaces\/BadTools\.ts.*react/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/ui\/src\/surfaces\/BadTools\.ts.*telemetryBus/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/ui\/src\/widgets\/BadPicker\.ts.*stage\.gen\.ts/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/ui\/src\/dom\/badHelper\.ts.*react-dom\/client/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/studio\/src\/runtime\/badIsland\.ts.*createMachineGroup/, bad.output);
  assert.match(bad.output, /wall 25 .*libs\/studio\/src\/runtime\/badUiDom\.ts.*raw UI DOM/, bad.output);
  assert.match(bad.output, /wall 25 .*designers\/dotwork-web\/app\/src\/badReact\.ts.*react/, bad.output);

  const good = check({
    'libs/pc-dom/src/ok.ts': 'export const ok = () => document.createElement("div");\n',
    'libs/ui/src/surfaces/GoodSurface.ts': "import type { MountedTarget } from '@dotwork/pc-dom';\nexport const make: () => MountedTarget = () => ({ update() {}, destroy() {} });\n",
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 26 forbids raw UI emoji in Studio .pc/widgets and duplicate static data-testid within a .pc component', () => {
  const bad = check({
    'libs/ui/src/studio-ui.dotproj/pc/bad-panel.pc': `target html
public component BadPanel {
  render div root {
    button a(data-testid: "dup-btn") { text "🔒" }
    button b(data-testid: "dup-btn") { text "OK" }
  }
}
`,
    'libs/ui/src/widgets/badWidget.ts': 'export const icon = "💧";\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 26 .*bad-panel\.pc.*raw UI emoji/, bad.output);
  assert.match(bad.output, /wall 26 .*bad-panel\.pc.*duplicates static data-testid "dup-btn"/, bad.output);
  assert.match(bad.output, /wall 26 .*badWidget\.ts.*raw UI emoji/, bad.output);

  const good = check({
    'libs/ui/src/studio-ui.dotproj/pc/good-panel.pc': `target html
public component GoodPanel {
  prop aTestId = "ok-btn"
  prop bTestId = ""
  render div root {
    button a(data-testid: aTestId) { text "OK" }
    button b(data-testid: bTestId) { text "OK" }
    // @wall-allow: reaction-emoji
    span rx { text "🔥" }
  }
}
`,
    'libs/ui/src/widgets/goodWidget.ts': 'export const svg = "<svg></svg>";\n',
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 27 enforces pure Paperclip styling for Web Studio (no handwritten Studio CSS or legacy class: dw-* hooks)', () => {
  const bad = check({
    'libs/ui/src/styles/stage.css': '.dw-stage { color: red; }\n',
    'libs/ui/src/styles/desktop.css': '.desk-root { display: flex; }\n',
    'libs/ui/src/styles.css': "@import './styles/stage.css';\n.dw-leak { display: flex; }\n",
    'libs/ui/src/studio-ui.dotproj/pc/bad-bar.pc': `target html
public component BadBar {
  render div root(class: "dw-presence-bar") {
    text "hi"
  }
}
`,
    'designers/dotwork-desktop/src/BadView.ts': "import React from 'react';\nimport { DesktopWindow } from '@dotwork/ui';\nexport const x = [React, DesktopWindow];\n",
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 27 .*libs\/ui\/src\/styles\/stage\.css/, bad.output);
  assert.match(bad.output, /wall 27 .*libs\/ui\/src\/styles\/desktop\.css/, bad.output);
  assert.match(bad.output, /wall 27 .*libs\/ui\/src\/styles\.css.*handwritten stylesheet/, bad.output);
  assert.match(bad.output, /wall 27 .*libs\/ui\/src\/styles\.css.*component class '\.dw-leak'/, bad.output);
  assert.match(bad.output, /wall 27 .*bad-bar\.pc.*legacy handwritten class/, bad.output);
  assert.match(bad.output, /wall 25 .*designers\/dotwork-desktop\/src\/BadView\.ts.*imports react/, bad.output);
  assert.match(bad.output, /wall 25 .*designers\/dotwork-desktop\/src\/BadView\.ts.*legacy '@dotwork\/ui'/, bad.output);

  const good = check({
    'libs/ui/src/styles/live-bar-overlays.css': '.dw-toast { z-index: 60; }\n',
    'libs/ui/src/styles.css': "@import './studio-ui.dotproj/pc/tokens.pc.css';\nhtml, body { margin: 0; }\n",
    'libs/ui/src/studio-ui.dotproj/pc/good-bar.pc': `target html
public component GoodBar {
  render div root(data-testid: "top-bar") {
    style { display: flex }
    text "hi"
  }
}
`,
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 15f keeps dotwork-workspace-core strictly pure zero-I/O (parsed TOML + source checks)', () => {
  const bad = check({
    'libs/rust/dotwork-workspace-core/Cargo.toml': [
      '[package]',
      'name = "dotwork-workspace-core"',
      '[dependencies]',
      'tokio = "1"',
      'rusqlite = "0.32"',
      'dotwork-server.workspace = true',
      'sneaky_http = { package = "axum", version = "0.8" }',
      '[dependencies."reqwest"]',
      'version = "0.12"',
      "[target.'cfg(unix)'.dev-dependencies]",
      'sneaky_gpu = { version = "24", package = "wgpu" }',
      '[build-dependencies."dotwork-headless-render"]',
      'path = "../dotwork-headless-render"',
      '',
    ].join('\n'),
    'libs/rust/dotwork-workspace-core/src/bad.rs':
      'use std::fs;\nuse std::net::TcpStream;\nuse std::process::Command;\nuse std as s;\nuse std::time::SystemTime;\npub fn f() { let _ = fs::read("x"); let _ = TcpStream::connect("127.0.0.1:1"); let _ = Command::new("sh"); let _ = s::fs::read("y"); let _ = SystemTime::now(); }\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*tokio/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*rusqlite/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*dotwork-server/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*axum/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*reqwest/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*wgpu/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/Cargo\.toml.*dotwork-headless-render/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/src\/bad\.rs.*std::fs/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/src\/bad\.rs.*std::net/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/src\/bad\.rs.*std::process/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/src\/bad\.rs.*aliased std/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-core\/src\/bad\.rs.*SystemTime/, bad.output);

  // Positive control: comments mentioning forbidden crates or non-dependency sections must NOT false-positive.
  const good = check({
    'libs/rust/dotwork-workspace-core/Cargo.toml': [
      '[package]',
      'name = "dotwork-workspace-core"',
      'description = "Pure core — zero tokio, axum, wgpu, or dotwork-server"',
      '# tokio = "1"',
      '[dependencies]',
      'serde = { version = "1", features = ["derive"] }',
      '',
    ].join('\n'),
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 15g keeps dotwork-workspace-store free of axum, dotwork-server, and GPU crates (parsed TOML)', () => {
  const bad = check({
    'libs/rust/dotwork-workspace-store/Cargo.toml': [
      '[dependencies]',
      'axum = "0.8"',
      'dotwork-server.workspace = true',
      'aliased_ffi = { package = "dotwork-player-ffi", path = "../dotwork-player-ffi" }',
      '[dependencies."wgpu"]',
      'version = "24"',
      "[target.'cfg(target_os = \"macos\")'.dependencies]",
      'paperclip-html = { path = "../paperclip-html" }',
      '',
    ].join('\n'),
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-store\/Cargo\.toml.*axum/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-store\/Cargo\.toml.*dotwork-server/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-store\/Cargo\.toml.*dotwork-player-ffi/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-store\/Cargo\.toml.*wgpu/, bad.output);
  assert.match(bad.output, /wall 15 .*dotwork-workspace-store\/Cargo\.toml.*paperclip-html/, bad.output);
});

test('wall 29 forbids retired sessions/disk_tx.rs, escape hatch, set_preview_png_silent, duplicate CAS writer, and direct Bucket 1 mutations (with #[cfg(test)] exemption)', () => {
  const bad = check({
    'libs/rust/dotwork-server/src/sessions/disk_tx.rs': 'pub fn legacy() {}\n',
    'libs/rust/dotwork-server/src/sessions/bad_escape.rs':
      'pub fn f(w: &mut W) { w.legacy_installed_mut_escape_hatch(); s.set_preview_png_silent(&[]); }\n',
    'libs/rust/dotwork-server/src/sessions/export.rs':
      'pub fn imp(s: &mut S, d: D) { s.designs.push(d); }\n',
    'libs/rust/dotwork-server/src/sessions/room_commands.rs':
      'pub fn cmd(s: &mut S) { s.active_design_id = "x".into(); }\n',
    'libs/rust/dotwork-server/src/history_engine/persist.rs':
      'fn write_head_atomic() {}\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 29 .*sessions\/disk_tx\.rs/, bad.output);
  assert.match(bad.output, /wall 29 .*bad_escape\.rs.*legacy_installed_mut_escape_hatch/, bad.output);
  assert.match(bad.output, /wall 29 .*bad_escape\.rs.*set_preview_png_silent/, bad.output);
  assert.match(bad.output, /wall 29 .*export\.rs.*designs\.push/, bad.output);
  assert.match(bad.output, /wall 29 .*room_commands\.rs.*active_design_id/, bad.output);
  assert.match(bad.output, /wall 29 .*persist\.rs.*write_head_atomic/, bad.output);

  // Positive control: #[cfg(test)] modules are explicitly exempted.
  const good = check({
    'libs/rust/dotwork-server/src/sessions/ok_test_only.rs':
      'pub fn ok() {}\n#[cfg(test)]\nmod tests { fn t() { /* legacy_installed_mut_escape_hatch */ } }\n',
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 30 enforces 27-surface privacy projection boundaries across routes, MCP, presence, and history', () => {
  const bad = check({
    'libs/rust/dotwork-server/src/mcp/bad_dispatch.rs':
      'pub fn f(obs: &Obs) { for p in &obs.staging.proposals {} }\n',
    'libs/rust/dotwork-server/src/session_routes/bad_route.rs':
      'pub fn r(h: &H, s: &S) { let _ = h.refs().clone(); let _ = h.beats(); let _ = s.history().beats(); }\n',
    'libs/rust/dotwork-server/src/sessions/presence.rs':
      'pub fn obs(s: &S) -> O { O { staging: s.staging.clone() } }\n',
    'libs/rust/dotwork-server/src/sessions/history.rs':
      'pub fn takes(s: &S) { let _ = s.workspace.history().refs().clone(); let _ = summarize_active_takes(s.workspace.history()); }\n',
    'libs/rust/dotwork-server/src/session_routes/sources_and_pc.rs':
      'pub async fn get_exploration_artifact() { let _ = "private, immutable, max-age=31536000"; }\n',
    'libs/rust/dotwork-server/src/session_routes/ws_routes.rs':
      'pub async fn stream(ev: Ev) { let _ = serde_json::to_string(&ev); }\n',
    'libs/rust/dotwork-server/src/channel_routes.rs':
      'pub fn row(event: Ev) -> V { json!({ "payload": event.payload }) }\n',
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 30 .*bad_dispatch\.rs.*obs\.staging\.proposals/, bad.output);
  assert.match(bad.output, /wall 30 .*bad_route\.rs.*\.refs\(\)\.clone/, bad.output);
  assert.match(bad.output, /wall 30 .*bad_route\.rs.*\.beats\(\)/, bad.output);
  assert.match(bad.output, /wall 30 .*presence\.rs.*s\.staging\.clone/, bad.output);
  assert.match(bad.output, /wall 30 .*history\.rs.*\.refs\(\)\.clone/, bad.output);
  assert.match(bad.output, /wall 30 .*history\.rs.*summarize_active_takes/, bad.output);
  assert.match(bad.output, /wall 30 .*sources_and_pc\.rs.*private, no-store/, bad.output);
  assert.match(bad.output, /wall 30 .*ws_routes\.rs.*serde_json::to_string/, bad.output);
  assert.match(bad.output, /wall 30 .*channel_routes\.rs.*event\.payload/, bad.output);

  // Positive control: projection/ and mutation/ internals may inspect raw graph state directly.
  const good = check({
    'libs/rust/dotwork-server/src/projection/ok_view.rs':
      'pub fn v(h: &H) { let _ = h.refs().clone(); let _ = h.beats(); }\n',
  });
  assert.equal(good.status, 0, good.output);
});

test('wall 31 enforces shrink-only LOC ceilings across decomposed server and client modules', () => {
  const bad = check({
    'libs/rust/dotwork-server/src/sessions/live_draft.rs': 'pub fn monolith() {}\n',
    'libs/vite/src/depGraph.ts': `${'// line\n'.repeat(160)}export const x = 1;\n`,
    'libs/rust/dotwork-server/src/sessions/mod.rs': `${'// line\n'.repeat(1520)}pub struct S;\n`,
  });
  assert.equal(bad.status, 1, bad.output);
  assert.match(bad.output, /wall 31 .*sessions\/live_draft\.rs/, bad.output);
  assert.match(bad.output, /wall 31 .*libs\/vite\/src\/depGraph\.ts.*150 LOC/, bad.output);
  assert.match(bad.output, /wall 31 .*sessions\/mod\.rs.*1500 LOC/, bad.output);

  const good = check({
    'libs/vite/src/depGraph.ts': 'export class PcDepGraph {}\n',
    'libs/rust/dotwork-server/src/sessions/mod.rs': 'pub struct S;\n',
  });
  assert.equal(good.status, 0, good.output);
});
