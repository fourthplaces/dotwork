#!/usr/bin/env node
/**
 * Builds and serves the 3-Arm Dotwork Designer Experiment (Arm A React 19 vs Arm B Metal+TS vs Arm C Metal+Rust WASM).
 */

import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import zlib from "node:zlib";
import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";

const EXP = import.meta.dirname;
const DOTWORK = path.resolve(EXP, "../..");
const DIST = path.join(EXP, "dist");
const require = createRequire(import.meta.url);
const pnpmDir = path.join(DOTWORK, "node_modules/.pnpm");
const esbuildPkg = fs.readdirSync(pnpmDir).find((d) => d.startsWith("esbuild@"));
if (!esbuildPkg) throw new Error("esbuild not found in node_modules/.pnpm");
const esbuild = require(path.join(pnpmDir, esbuildPkg, "node_modules/esbuild"));

const PC_REACT = path.join(DOTWORK, "libs/rust/target/debug/pc-react");

function run(cmd, args) {
  const res = spawnSync(cmd, args, { encoding: "utf8", maxBuffer: 20 * 1024 * 1024 });
  if (res.status !== 0) {
    throw new Error(`Command failed: ${cmd} ${args.join(" ")}\n${res.stdout}\n${res.stderr}`);
  }
}

fs.rmSync(DIST, { recursive: true, force: true });
fs.mkdirSync(DIST, { recursive: true });

// 1. Compile designer.pc -> designer.pc.tsx + designer.pc.css for Arm A
run(PC_REACT, [path.join(EXP, "designer.pc")]);

// 2. Copy WASM binary into dist
fs.copyFileSync(path.join(EXP, "pkg-wasm/designer_wasm_bg.wasm"), path.join(DIST, "designer_wasm_bg.wasm"));
fs.copyFileSync(path.join(EXP, "mounts/designer.pc.css"), path.join(DIST, "designer.pc.css"));

// 3. Bundle Arm A (React 19.3.1 prod + pc-react)
const mountShimPath = path.join(DIST, "paperclip_mount_shim.tsx");
fs.writeFileSync(
  mountShimPath,
  `import React from "react";
export function PaperclipMount(props: any) {
  return React.createElement("div", { className: props.className, "data-pc-target": props.target, "data-pc-component": props.component });
}
`,
);
await esbuild.build({
  entryPoints: [path.join(EXP, "arm_a_react.tsx")],
  bundle: true,
  minify: true,
  format: "esm",
  alias: { "@paperclip/mount": mountShimPath },
  define: { "process.env.NODE_ENV": '"production"' },
  nodePaths: [path.join(DOTWORK, "libs/ui/node_modules"), path.join(DOTWORK, "node_modules")],
  loader: { ".css": "empty" },
  outfile: path.join(DIST, "arm_a.bundle.mjs"),
});

// 4. Bundle Arm B (Paperclip Metal + TS .machine — ZERO React)
await esbuild.build({
  entryPoints: [path.join(EXP, "arm_b_metal_ts.ts")],
  bundle: true,
  minify: true,
  format: "esm",
  outfile: path.join(DIST, "arm_b.bundle.mjs"),
});

// 5. Bundle Arm C (Paperclip Metal + Rust WASM glue — ZERO React)
const armCEntry = path.join(DIST, "arm_c_entry.ts");
fs.writeFileSync(
  armCEntry,
  `export { initWasm, WasmDesignerCore, mountArmC } from "${path.join(EXP, "arm_c_metal_wasm.ts")}";
export { createLayerIcon, createDesignerWorkbench, createNodeRow } from "${path.join(EXP, "mounts/designer.pc.dom.mjs")}";
export { mountApp } from "${path.join(EXP, "mounts/designer_exp.metal.mjs")}";
export { registerTargetAdapter } from "${path.join(DOTWORK, "libs/pc-dom/src/index.ts")}";
`,
);
await esbuild.build({
  entryPoints: [armCEntry],
  bundle: true,
  minify: true,
  format: "esm",
  outfile: path.join(DIST, "arm_c.bundle.mjs"),
});

function measureFile(p) {
  const buf = fs.readFileSync(p);
  return { raw: buf.length, gz: zlib.gzipSync(buf).length };
}

const sizes = {
  css: measureFile(path.join(DIST, "designer.pc.css")),
  armA_js: measureFile(path.join(DIST, "arm_a.bundle.mjs")),
  armB_js: measureFile(path.join(DIST, "arm_b.bundle.mjs")),
  armC_js: measureFile(path.join(DIST, "arm_c.bundle.mjs")),
  armC_wasm: measureFile(path.join(DIST, "designer_wasm_bg.wasm")),
};

const loc = (rel) => fs.readFileSync(path.join(EXP, rel), "utf8").split("\n").length;
const authoringLoc = {
  shared_pc: loc("designer.pc") + loc("shader.pc"),
  shared_machine: loc("designer.machine"),
  shared_rail: loc("designer.rail"),
  armA_handwritten_ts: loc("arm_a_react.tsx"),
  armB_handwritten_ts: loc("arm_b_metal_ts.ts"),
  armC_handwritten_rs: loc("rust-core/src/lib.rs"),
  armC_handwritten_ts_bridge: loc("arm_c_metal_wasm.ts"),
};

console.log("Bundle sizes (minified):");
console.log(`  Shared CSS:                 ${sizes.css.raw} B raw / ${sizes.css.gz} B gz`);
console.log(`  Arm A (React 19 + pc-react):${sizes.armA_js.raw} B raw / ${sizes.armA_js.gz} B gz`);
console.log(`  Arm B (Metal + TS machine): ${sizes.armB_js.raw} B raw / ${sizes.armB_js.gz} B gz`);
console.log(`  Arm C (Metal + WASM glue):  ${sizes.armC_js.raw} B raw / ${sizes.armC_js.gz} B gz + WASM ${sizes.armC_wasm.raw} B raw / ${sizes.armC_wasm.gz} B gz`);

const html = `<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>Dotwork Designer Experiment: Arm A (React 19) vs Arm B (Metal+TS) vs Arm C (Metal+Rust WASM)</title>
  <link rel="stylesheet" href="./designer.pc.css" />
  <style>
    body { margin: 0; font-family: ui-monospace, SFMono-Regular, monospace; background: #090b0f; color: #e2e8f0; padding: 16px; }
    pre { background: #111827; padding: 14px; border-radius: 8px; font-size: 12px; overflow: auto; max-height: 45vh; }
    .stage { position: relative; width: 960px; height: 500px; overflow: hidden; margin-top: 8px; border: 1px solid #1e293b; }
  </style>
</head>
<body>
  <h3>Dotwork Designer Fair 4-Arm Benchmark · Opt React vs Direct-DOM × (TS vs Rust WASM)</h3>
  <pre id="out">Running...</pre>
  <div id="stage-live" class="stage"></div>
  <script type="module">
    const tPageStart = performance.now();
    const SIZES = ${JSON.stringify(sizes)};
    const LOC = ${JSON.stringify(authoringLoc)};

    const tImpA0 = performance.now();
    const { mountArmA, mountArmCReactWasm } = await import("./arm_a.bundle.mjs");
    const tImpA = performance.now() - tImpA0;

    const tImpB0 = performance.now();
    const { mountArmB } = await import("./arm_b.bundle.mjs");
    const tImpB = performance.now() - tImpB0;

    const tImpC0 = performance.now();
    const {
      initWasm,
      WasmDesignerCore,
      mountArmC: mountArmD,
      createLayerIcon,
      createDesignerWorkbench,
      mountApp,
      registerTargetAdapter,
    } = await import("./arm_c.bundle.mjs");
    await initWasm("./designer_wasm_bg.wasm");
    const tImpC = performance.now() - tImpC0;

    function nextPaint() {
      return new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    }

    // Register real custom MountedTarget adapter to verify zero-React GPU lifecycle!
    let gpuMounts = 0, gpuUpdates = 0, gpuDestroys = 0;
    registerTargetAdapter("dotwork/skin", (el, spec) => {
      gpuMounts++;
      el.setAttribute("data-gpu-mounted", spec.component);
      return {
        update() { gpuUpdates++; },
        destroy() { gpuDestroys++; },
      };
    });

    function pct(arr, p) {
      const s = [...arr].sort((a, b) => a - b);
      const idx = Math.min(s.length - 1, Math.floor((p / 100) * s.length));
      return Number(s[idx].toFixed(3));
    }
    function stats(arr) {
      return { p50: pct(arr, 50), p95: pct(arr, 95), p99: pct(arr, 99) };
    }
    function heapMb() {
      const mem = performance.memory;
      return mem ? Number((mem.usedJSHeapSize / (1024 * 1024)).toFixed(2)) : null;
    }

    // Parse real 1,000-node and 10,000-node .pc documents in Rust paperclip!
    const tParse1k0 = performance.now();
    const core1kSeed = new WasmDesignerCore(1000);
    const parse1kMs = Number((performance.now() - tParse1k0).toFixed(2));
    const snap1k = JSON.parse(core1kSeed.export_doc_snapshot_json());

    const tParse10k0 = performance.now();
    const core10kSeed = new WasmDesignerCore(10000);
    const parse10kMs = Number((performance.now() - tParse10k0).toFixed(2));
    const snap10k = JSON.parse(core10kSeed.export_doc_snapshot_json());

    const WARMUP = 5;
    const ITERS = 20;
    const FILTER_STR = "folder_1_match_query"; // 20 chars

    function run1kBench(label, mountFactory, stageEl) {
      const m = {
        mount1k: [],
        select1: [],
        collapse500: [],
        expand500: [],
        filter20Chars: [],
        sort1k: [],
        whenToggle: [],
      };
      const totalRuns = WARMUP + ITERS;
      for (let r = 0; r < totalRuns; r++) {
        stageEl.textContent = "";
        let t0 = performance.now();
        const app = mountFactory(stageEl);
        const dtMount = performance.now() - t0;

        t0 = performance.now();
        app.dispatch("selectNode", { id: "item_250" });
        const dtSel = performance.now() - t0;

        t0 = performance.now();
        app.dispatch("toggleFolder", { id: "folder_0" });
        const dtCol = performance.now() - t0;

        t0 = performance.now();
        app.dispatch("toggleFolder", { id: "folder_0" });
        const dtExp = performance.now() - t0;

        // Type 20 characters into filter input while 1k tree + inspector are mounted
        let filterPerChar = [];
        for (let c = 1; c <= FILTER_STR.length; c++) {
          const tc0 = performance.now();
          app.dispatch("filterChanged", { value: FILTER_STR.slice(0, c) });
          filterPerChar.push(performance.now() - tc0);
        }
        // Reset filter back to empty before sort
        app.dispatch("filterChanged", { value: "" });

        t0 = performance.now();
        app.dispatch("sortToggled", {});
        const dtSort = performance.now() - t0;

        // Flush layout from sort1k before measuring whenToggle (so autofocus doesn't inherit sort1k's dirty 1k layout!)
        void stageEl.offsetHeight;

        t0 = performance.now();
        app.dispatch("openAddStyle", {});
        app.dispatch("addStyleCancelled", {});
        const dtWhen = performance.now() - t0;

        if (r >= WARMUP) {
          m.mount1k.push(dtMount);
          m.select1.push(dtSel);
          m.collapse500.push(dtCol);
          m.expand500.push(dtExp);
          m.filter20Chars.push(...filterPerChar);
          m.sort1k.push(dtSort);
          m.whenToggle.push(dtWhen);
        }
        app.destroy();
      }
      return {
        label,
        mount1k: stats(m.mount1k),
        select1: stats(m.select1),
        collapse500: stats(m.collapse500),
        expand500: stats(m.expand500),
        filterKeystroke: stats(m.filter20Chars),
        sort1k: stats(m.sort1k),
        whenToggle: stats(m.whenToggle),
      };
    }

    function run10kBench(label, mountFactory, stageEl) {
      const m = { mount10k: [], select1: [], collapse500: [], scrollJump: [], filterKeystroke: [] };
      let liveDomNodes = 0;
      const totalRuns = WARMUP + ITERS;
      for (let r = 0; r < totalRuns; r++) {
        stageEl.textContent = "";
        let t0 = performance.now();
        const app = mountFactory(stageEl);
        const dtMount = performance.now() - t0;
        if (r === totalRuns - 1) {
          liveDomNodes = stageEl.querySelectorAll("*").length;
        }

        t0 = performance.now();
        app.dispatch("selectNode", { id: "item_12" });
        const dtSel = performance.now() - t0;

        t0 = performance.now();
        app.dispatch("toggleFolder", { id: "folder_0" });
        const dtCol = performance.now() - t0;
        app.dispatch("toggleFolder", { id: "folder_0" });

        t0 = performance.now();
        app.dispatch("scroll", { scrollTop: 140000 });
        const dtScroll = performance.now() - t0;

        const keyTimes = [];
        for (let c = 1; c <= 10; c++) {
          const tc0 = performance.now();
          app.dispatch("filterChanged", { value: "item_12345".slice(0, c) });
          keyTimes.push(performance.now() - tc0);
        }

        if (r >= WARMUP) {
          m.mount10k.push(dtMount);
          m.select1.push(dtSel);
          m.collapse500.push(dtCol);
          m.scrollJump.push(dtScroll);
          m.filterKeystroke.push(...keyTimes);
        }
        app.destroy();
      }
      return {
        label,
        liveDomNodes,
        mount10k: stats(m.mount10k),
        select1: stats(m.select1),
        collapse500: stats(m.collapse500),
        scrollJump: stats(m.scrollJump),
        filterKeystroke: stats(m.filterKeystroke),
      };
    }

    const stageLive = document.getElementById("stage-live");

    // Run 1k benchmarks across all 4 fair arms (Optimized React vs Direct-DOM × TS vs Rust WASM!)
    const bench1k = {
      armA_optReact_ts: run1kBench("Arm A (Opt React 19 + TS)", (el) => mountArmA(el, snap1k, false), stageLive),
      armB_dom_ts: run1kBench("Arm B (Direct-DOM + TS .machine)", (el) => mountArmB(el, snap1k, false), stageLive),
      armC_optReact_wasm: run1kBench("Arm C (Opt React 19 + Rust WASM)", (el) => { core1kSeed.reset(); return mountArmCReactWasm(el, core1kSeed, false); }, stageLive),
      armD_dom_wasm: run1kBench("Arm D (Direct-DOM + Rust WASM)", (el) => { core1kSeed.reset(); return mountArmD(el, core1kSeed, { virtualized: false, naiveFullCopy: false }); }, stageLive),
    };

    // Steady-state heap at 1k
    const h1kA = (() => { const a = mountArmA(stageLive, snap1k, false); const h = heapMb(); a.destroy(); return h; })();
    const h1kB = (() => { const b = mountArmB(stageLive, snap1k, false); const h = heapMb(); b.destroy(); return h; })();
    const h1kC = (() => { core1kSeed.reset(); const c = mountArmCReactWasm(stageLive, core1kSeed, false); const h = heapMb(); c.destroy(); return h; })();
    const h1kD = (() => { core1kSeed.reset(); const d = mountArmD(stageLive, core1kSeed, { virtualized: false }); const h = heapMb(); d.destroy(); return h; })();

    // Run 10k virtualized benchmarks across all 4 fair arms (real flexShrink=0 280,028px viewport & 140k deep scroll!)
    const bench10k = {
      armA_optReact_ts_virtual: run10kBench("Arm A (Opt React 19 + TS virtual)", (el) => mountArmA(el, snap10k, true), stageLive),
      armB_dom_ts_virtual: run10kBench("Arm B (Direct-DOM + TS virtual)", (el) => mountArmB(el, snap10k, true), stageLive),
      armC_optReact_wasm_windowed: run10kBench("Arm C (Opt React 19 + Rust WASM windowed)", (el) => { core10kSeed.reset(); return mountArmCReactWasm(el, core10kSeed, true); }, stageLive),
      armD_dom_wasm_windowed: run10kBench("Arm D (Direct-DOM + Rust WASM windowed)", (el) => { core10kSeed.reset(); return mountArmD(el, core10kSeed, { virtualized: true, naiveFullCopy: false }); }, stageLive),
    };

    // Measure visible post-RAF paint latency for 10k deep scroll + collapse (5 samples per arm)
    async function measureVisiblePaint10k(mountFactory) {
      stageLive.textContent = "";
      const app = mountFactory(stageLive);
      await nextPaint();
      const scrollPaints = [];
      const collapsePaints = [];
      for (let i = 0; i < 5; i++) {
        let t0 = performance.now();
        app.dispatch("scroll", { scrollTop: i % 2 === 0 ? 140000 : 0 });
        await nextPaint();
        scrollPaints.push(performance.now() - t0);

        t0 = performance.now();
        app.dispatch("toggleFolder", { id: "folder_0" });
        await nextPaint();
        collapsePaints.push(performance.now() - t0);
      }
      app.destroy();
      return { scrollPaintMs: stats(scrollPaints), collapsePaintMs: stats(collapsePaints) };
    }

    const visiblePaint10k = {
      armA_optReact_ts: await measureVisiblePaint10k((el) => mountArmA(el, snap10k, true)),
      armB_dom_ts: await measureVisiblePaint10k((el) => mountArmB(el, snap10k, true)),
      armC_optReact_wasm: await measureVisiblePaint10k((el) => { core10kSeed.reset(); return mountArmCReactWasm(el, core10kSeed, true); }),
      armD_dom_wasm: await measureVisiblePaint10k((el) => { core10kSeed.reset(); return mountArmD(el, core10kSeed, { virtualized: true }); }),
    };

    const h10kA = (() => { const a = mountArmA(stageLive, snap10k, true); const h = heapMb(); a.destroy(); return h; })();
    const h10kB = (() => { const b = mountArmB(stageLive, snap10k, true); const h = heapMb(); b.destroy(); return h; })();
    const h10kC = (() => { core10kSeed.reset(); const c = mountArmCReactWasm(stageLive, core10kSeed, true); const h = heapMb(); c.destroy(); return h; })();
    const h10kD = (() => { core10kSeed.reset(); const d = mountArmD(stageLive, core10kSeed, { virtualized: true }); const h = heapMb(); d.destroy(); return h; })();

    // ── CORRECTNESS, CRAFT & 500x LEAK AUDIT ────────────────────────────────
    const craft = {};

    // 1. 500x Mount/Unmount Leak Test
    {
      const host = document.createElement("div");
      document.body.appendChild(host);
      const mini = snap1k.slice(0, 25);
      for (let i = 0; i < 500; i++) {
        const b = mountArmB(host, mini, false);
        b.destroy();
      }
      craft.leak500x = {
        pass: host.childNodes.length === 0,
        remainingChildNodes: host.childNodes.length,
      };
      host.remove();
    }

    // 2. SVG Root Namespace + Default Dynamic Attribute Test (Codex P1 #A repro!)
    {
      const iconDefault = createLayerIcon();
      const defaultStroke = iconDefault.root.firstChild?.getAttribute("stroke");
      const icon = createLayerIcon({ stroke: "#38bdf8" });
      const pathEl = icon.root.firstChild;
      craft.svgNamespaceAndDefaultAttr = {
        pass: icon.root instanceof SVGElement &&
              icon.root.namespaceURI === "http://www.w3.org/2000/svg" &&
              pathEl instanceof SVGPathElement &&
              pathEl.getAttribute("stroke") === "#38bdf8" &&
              defaultStroke === "#60a5fa",
        ns: icon.root.namespaceURI,
        defaultStroke,
      };
      iconDefault.destroy();
      icon.destroy();
    }

    // 3. MountedTarget zero-React GPU lifecycle
    {
      gpuMounts = 0; gpuUpdates = 0; gpuDestroys = 0;
      const wb = createDesignerWorkbench({ shaderIntensity: 0.75 });
      wb.update({ shaderIntensity: 0.9 });
      wb.destroy();
      craft.mountedTargetGpu = {
        pass: gpuMounts === 1 && gpuUpdates === 1 && gpuDestroys === 1,
        gpuMounts, gpuUpdates, gpuDestroys,
      };
    }

    // 4. Shadow DOM delegated row click (e.composedPath()) + Taint safeUrl XSS check
    {
      const outer = document.createElement("div");
      document.body.appendChild(outer);
      const shadow = outer.attachShadow({ mode: "open" });
      const mini = snap1k.slice(0, 10).map((n, i) =>
        i === 2 ? { ...n, docUrl: "javascript:alert(1)" } : n
      );
      const b = mountArmB(shadow, mini, false);
      const links = [...shadow.querySelectorAll("a")];
      const hasJsHref = links.some((a) => (a.getAttribute("href") || "").startsWith("javascript:"));
      const sanitizedBlank = links.some((a) => a.getAttribute("href") === "about:blank");
      const beforeRows = shadow.querySelectorAll("button").length;
      // Click deleteBtn on the 3rd row inside Shadow DOM
      const delBtns = [...shadow.querySelectorAll("button")].filter((btn) => btn.textContent === "×");
      delBtns[2].click();
      const afterRows = shadow.querySelectorAll("button").length;
      craft.shadowDomDelegatedAndTaint = {
        pass: !hasJsHref && sanitizedBlank && afterRows < beforeRows,
        hasJsHref,
        sanitizedBlank,
        deletedRowInShadowDom: afterRows < beforeRows,
      };
      b.destroy();
      outer.remove();
    }

    // 5. CJK IME + Inline commit/cancel + when autofocus & slot fallback restore
    {
      const host = document.createElement("div");
      document.body.appendChild(host);
      const mini = snap1k.slice(0, 10);
      const b = mountArmB(host, mini, false);
      const inputs = host.querySelectorAll("input");
      const filterIn = inputs[0];
      const renameIn = inputs[1];

      // CJK IME guard on filterIn
      filterIn.dispatchEvent(new CompositionEvent("compositionstart"));
      filterIn.value = "ni";
      filterIn.dispatchEvent(new Event("input", { bubbles: true }));
      const queryDuringIme = b.ctx.views.draft().filterQuery;
      filterIn.value = "你";
      filterIn.dispatchEvent(new CompositionEvent("compositionend"));
      const queryAfterIme = b.ctx.views.draft().filterQuery;

      // Inline commit + cancel on renameIn
      renameIn.value = "RenamedHero";
      renameIn.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      const labelAfterCommit = b.ctx.views.ui().selectedLabel;
      renameIn.value = "AbortedEdit";
      renameIn.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      const revertedAfterCancel = renameIn.value === "RenamedHero";

      // when ui.addingStyle open -> autofocus -> close -> fallback restored
      b.dispatch("openAddStyle");
      const formOpen = host.querySelector("form") !== null;
      const autoFocused = document.activeElement?.getAttribute("placeholder") === "property";
      b.dispatch("addStyleCancelled");
      const formClosed = host.querySelector("form") === null;
      const fallbackRestored = host.textContent.includes("Press + Style to add a declaration");

      craft.imeCommitCancelAndWhenFallback = {
        pass: queryDuringIme === "" &&
              queryAfterIme === "你" &&
              labelAfterCommit === "RenamedHero" &&
              revertedAfterCancel &&
              formOpen && autoFocused && formClosed && fallbackRestored,
        queryDuringIme,
        queryAfterIme,
        labelAfterCommit,
        revertedAfterCancel,
        formOpen,
        autoFocused,
        formClosed,
        fallbackRestored,
      };
      b.destroy();
      host.remove();
    }

      // 6. when Zombie-Child Diamond Test (strictly asserts childStaleReads === 0!)
      {
        const host = document.createElement("div");
        document.body.appendChild(host);
        let childStaleReads = 0;
        let closed = false;
        let ui = { phase: "addingStyle", statusText: "ok", selectedLabel: "x", addingStyle: true };
        let draft = { filterQuery: "", renameDraft: "", newPropName: "gap", newPropValue: "8px" };
        const subs = { ui: new Set(), draft: new Set(), tree: new Set(), inspector: new Set() };
        const mockCtx = {
          views: {
            ui: () => ui,
            draft: () => {
              // AddStyleForm is the ONLY consumer of newPropName; read-track via getter!
              return {
                ...draft,
                get newPropName() {
                  if (closed) childStaleReads++;
                  return draft.newPropName;
                },
              };
            },
            tree: () => ({ rows: [] }),
            inspector: () => ({ rows: [] }),
          },
          subscribeView: (n, fn) => { subs[n].add(fn); return () => subs[n].delete(fn); },
          send() {},
          canAccept: () => true,
          getStateEpoch: () => 1,
        };
        const m = mountApp(host, mockCtx);
        closed = true;
        draft = { ...draft, newPropName: "STALE" };
        for (const fn of subs.draft) fn();
        ui = { ...ui, phase: "idle", addingStyle: false };
        for (const fn of subs.ui) fn();
        m.flushSync();
        const formUnmounted = host.querySelector("form") === null;
        craft.whenZombieChildDiamond = {
          pass: formUnmounted && childStaleReads === 0,
          formUnmounted,
          childStaleReads,
        };
        m.destroy();
        host.remove();
      }

      // 7. Codex P0 #1 Repro: Rejected machine event in addingStyle MUST NOT delete a document node!
      {
        stageLive.textContent = "";
        core1kSeed.reset();
        const app = mountArmD(stageLive, core1kSeed, { virtualized: false });
        const rowsBefore = core1kSeed.tree_len();
        app.dispatch("openAddStyle");
        const canAcceptDelete = core1kSeed.can_accept("deleteNode");
        const delBtns = [...stageLive.querySelectorAll("button")].filter((b) => b.textContent === "×");
        delBtns[2]?.click();
        const rowsAfter = core1kSeed.tree_len();
        craft.codexP0_rejectedDeleteNoOp = {
          pass: canAcceptDelete === false && rowsAfter === rowsBefore,
          canAcceptDelete,
          rowsBefore,
          rowsAfter,
        };
        app.destroy();
      }

      // 8. Codex P0 #2 Repro: True 140,000px deep scroll (flexShrink=0) + filter clamp (zero stale rows!)
      {
        stageLive.textContent = "";
        core10kSeed.reset();
        const app = mountArmD(stageLive, core10kSeed, { virtualized: true });
        await nextPaint();
        const scroller = app.nodes.treeScroll;
        const viewport = scroller?.querySelector("div");
        const actualViewportHeight = viewport ? Math.round(viewport.getBoundingClientRect().height) : 0;
        app.dispatch("scroll", { scrollTop: 140000 });
        await nextPaint();
        const actualScrollTop = scroller ? Math.round(scroller.scrollTop) : 0;
        const textAt140k = scroller?.textContent ?? "";
        const landedNear5000 = /item_499|item_500|node_499|node_500/.test(textAt140k);

        // Now filter while deeply scrolled -> MUST clamp scrollTop & show ONLY matching rows!
        app.dispatch("filterChanged", { value: "item_12" });
        await nextPaint();
        const scrollAfterFilter = scroller ? Math.round(scroller.scrollTop) : 0;
        const textAfterFilter = scroller?.textContent ?? "";
        const hasStale4995 = /item_4995|node_4995/.test(textAfterFilter);
        const hasMatch12 = textAfterFilter.includes("item_12");
        craft.codexP0_deepScroll140kAndClamp = {
          pass: actualViewportHeight >= 280000 && actualScrollTop === 140000 && landedNear5000 && !hasStale4995 && hasMatch12,
          actualViewportHeight,
          actualScrollTop,
          landedNear5000,
          scrollAfterFilter,
          hasStale4995,
          hasMatch12,
          firstRowSample: textAt140k.slice(0, 60),
        };
        app.destroy();
      }

      // 9. Codex P1 Repro: Blur-commit after live onInput draft sync!
      {
        stageLive.textContent = "";
        const mini = snap1k.slice(0, 10);
        const b = mountArmB(stageLive, mini, false);
        const renameIn = stageLive.querySelectorAll("input")[1];
        renameIn.dispatchEvent(new Event("focus"));
        renameIn.value = "BlurredRename";
        renameIn.dispatchEvent(new Event("input", { bubbles: true }));
        renameIn.dispatchEvent(new Event("blur"));
        const committedLabel = b.ctx.views.ui().selectedLabel;
        craft.codexP1_blurCommitAfterLiveInput = {
          pass: committedLabel === "BlurredRename",
          committedLabel,
        };
        b.destroy();
      }

      // 10. Codex P1 Repro: Live fallback node identity preserved across clear/restore!
      {
        const wb = createDesignerWorkbench();
        const originalEmptyEl = wb.nodes.emptyTree;
        const tmp = document.createElement("div");
        tmp.textContent = "row";
        wb.slots.layerTree.clearRaw();
        wb.slots.layerTree.insertBeforeEnd(tmp);
        wb.slots.layerTree.clear();
        const visibleEl = wb.slots.layerTree.start.nextSibling;
        craft.codexP1_liveFallbackIdentity = {
          pass: originalEmptyEl !== undefined && visibleEl === originalEmptyEl,
          sameNodeRef: visibleEl === originalEmptyEl,
        };
        wb.destroy();
      }

      // 11. Unified row-level IME + Enter commit + Escape revert inside each (StyleDeclRow)
      {
        stageLive.textContent = "";
        core1kSeed.reset();
        const app = mountArmD(stageLive, core1kSeed, { virtualized: false });
        // Find first StyleDeclRow input inside inspectorList
        const allInputs = [...stageLive.querySelectorAll("input")];
        const styleIn = allInputs[2]; // [0]=filter, [1]=rename, [2]=first StyleDeclRow input
        const initialVal = styleIn?.value ?? "";
        styleIn.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
        // IME Enter must NOT commit
        styleIn.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
        styleIn.value = "ime-temp";
        styleIn.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
        const committedDuringIme = core1kSeed.view_inspector_json().includes("ime-temp");
        styleIn.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
        // Escape MUST revert to initialVal
        styleIn.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        const revertedOnEsc = styleIn.value === initialVal;
        // Real Enter commits "grid" straight into Rust DesignerMachine
        styleIn.value = "grid";
        styleIn.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
        const committedInRust = core1kSeed.view_inspector_json().includes('"valueText":"grid"');
        craft.rowLevelImeCommitCancel = {
          pass: !committedDuringIme && revertedOnEsc && committedInRust,
          initialVal,
          committedDuringIme,
          revertedOnEsc,
          committedInRust,
        };
        app.destroy();
      }

    const report = {
      sizes: SIZES,
      authoringLoc: LOC,
      coldLoadMs: {
        armA_import: Number(tImpA.toFixed(2)),
        armB_import: Number(tImpB.toFixed(2)),
        armC_import_plus_wasm_init: Number(tImpC.toFixed(2)),
        rust_parse_1k_pc_ms: parse1kMs,
        rust_parse_10k_pc_ms: parse10kMs,
        total_since_page_start: Number((performance.now() - tPageStart).toFixed(2)),
      },
      bench1k,
      bench10k,
      visiblePaint10k,
      heapMb: {
        at1k: { armA: h1kA, armB: h1kB, armC: h1kC, armD: h1kD },
        at10k: { armA: h10kA, armB: h10kB, armC: h10kC, armD: h10kD },
      },
      craft,
      allCraftPassed: Object.values(craft).every((c) => c.pass),
    };

    window.__EXP_REPORT__ = report;
    document.getElementById("out").textContent = JSON.stringify(report, null, 2);
  </script>
</body>
</html>
`;

fs.writeFileSync(path.join(DIST, "index.html"), html);

if (process.argv.includes("--build-only")) {
  process.exit(0);
}

const port = 4215;
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json; charset=utf-8",
};
const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];
  const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
  const full = path.join(DIST, rel);
  if (!full.startsWith(DIST) || !fs.existsSync(full)) {
    res.writeHead(404);
    res.end("Not found");
    return;
  }
  res.writeHead(200, { "Content-Type": MIME[path.extname(full)] || "application/octet-stream" });
  fs.createReadStream(full).pipe(res);
});
server.listen(port, "127.0.0.1", () => {
  console.log(`EXP_SERVER_READY http://127.0.0.1:${port}`);
});
