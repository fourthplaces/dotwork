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
const esbuild = require(path.join(DOTWORK, "node_modules/.pnpm/esbuild@0.28.2/node_modules/esbuild"));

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
export { registerTargetAdapter } from "${path.join(DOTWORK, "libs/pc-metal/src/index.ts")}";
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
    pre { background: #111827; padding: 14px; border-radius: 8px; font-size: 12px; overflow: auto; max-height: 75vh; }
    .stage { position: absolute; left: -9999px; top: 0; width: 960px; height: 600px; }
  </style>
</head>
<body>
  <h3>Dotwork Designer Experiment · Arm A vs Arm B vs Arm C (1k & 10k rows)</h3>
  <pre id="out">Running...</pre>
  <div id="stage-a" class="stage"></div>
  <div id="stage-b" class="stage"></div>
  <div id="stage-c" class="stage"></div>
  <div id="stage-c-naive" class="stage"></div>
  <script type="module">
    const tPageStart = performance.now();
    const SIZES = ${JSON.stringify(sizes)};
    const LOC = ${JSON.stringify(authoringLoc)};

    const tImpA0 = performance.now();
    const { mountArmA } = await import("./arm_a.bundle.mjs");
    const tImpA = performance.now() - tImpA0;

    const tImpB0 = performance.now();
    const { mountArmB } = await import("./arm_b.bundle.mjs");
    const tImpB = performance.now() - tImpB0;

    const tImpC0 = performance.now();
    const {
      initWasm,
      WasmDesignerCore,
      mountArmC,
      createLayerIcon,
      createDesignerWorkbench,
      mountApp,
      registerTargetAdapter,
    } = await import("./arm_c.bundle.mjs");
    await initWasm("./designer_wasm_bg.wasm");
    const tImpC = performance.now() - tImpC0;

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

    const stageA = document.getElementById("stage-a");
    const stageB = document.getElementById("stage-b");
    const stageC = document.getElementById("stage-c");
    const stageCNaive = document.getElementById("stage-c-naive");

    // Run 1k benchmarks across all 3 arms (using pre-parsed cores apples-to-apples with snap1k!)
    const bench1k = {
      armA_react: run1kBench("Arm A (React 19)", (el) => mountArmA(el, snap1k, false), stageA),
      armB_metal_ts: run1kBench("Arm B (Metal + TS .machine)", (el) => mountArmB(el, snap1k, false), stageB),
      armC_metal_wasm: run1kBench("Arm C (Metal + Rust WASM delta)", (el) => { core1kSeed.reset(); return mountArmC(el, core1kSeed, { virtualized: false, naiveFullCopy: false }); }, stageC),
      armC_metal_wasm_naive: run1kBench("Arm C (Metal + Rust WASM naive full-copy)", (el) => { core1kSeed.reset(); return mountArmC(el, core1kSeed, { virtualized: false, naiveFullCopy: true }); }, stageCNaive),
    };

    // Steady-state heap at 1k
    const h1kA = (() => { const a = mountArmA(stageA, snap1k, false); const h = heapMb(); a.destroy(); return h; })();
    const h1kB = (() => { const b = mountArmB(stageB, snap1k, false); const h = heapMb(); b.destroy(); return h; })();
    const h1kC = (() => { core1kSeed.reset(); const c = mountArmC(stageC, core1kSeed, { virtualized: false }); const h = heapMb(); c.destroy(); return h; })();

    // Run 10k virtualized benchmarks across all 3 arms (+ Arm C naive full-10k copy for diagnosis!)
    const bench10k = {
      armA_react_virtual: run10kBench("Arm A (React 19 windowed)", (el) => mountArmA(el, snap10k, true), stageA),
      armB_metal_ts_virtual: run10kBench("Arm B (Metal + TS virtual)", (el) => mountArmB(el, snap10k, true), stageB),
      armC_metal_wasm_windowed: run10kBench("Arm C (Metal + Rust WASM window-sliced)", (el) => { core10kSeed.reset(); return mountArmC(el, core10kSeed, { virtualized: true, naiveFullCopy: false }); }, stageC),
      armC_metal_wasm_naive_full: run10kBench("Arm C (Metal + Rust WASM naive full-10k copy)", (el) => { core10kSeed.reset(); return mountArmC(el, core10kSeed, { virtualized: true, naiveFullCopy: true }); }, stageCNaive),
    };

    const h10kA = (() => { const a = mountArmA(stageA, snap10k, true); const h = heapMb(); a.destroy(); return h; })();
    const h10kB = (() => { const b = mountArmB(stageB, snap10k, true); const h = heapMb(); b.destroy(); return h; })();
    const h10kC = (() => { core10kSeed.reset(); const c = mountArmC(stageC, core10kSeed, { virtualized: true }); const h = heapMb(); c.destroy(); return h; })();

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

    // 2. SVG Root Namespace Test
    {
      const icon = createLayerIcon({ stroke: "#38bdf8" });
      const pathEl = icon.root.firstChild;
      craft.svgNamespace = {
        pass: icon.root instanceof SVGElement &&
              icon.root.namespaceURI === "http://www.w3.org/2000/svg" &&
              pathEl instanceof SVGPathElement &&
              pathEl.getAttribute("stroke") === "#38bdf8",
        ns: icon.root.namespaceURI,
      };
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

    // 6. when Zombie-Child Diamond Test
    {
      const host = document.createElement("div");
      document.body.appendChild(host);
      let staleReads = 0;
      let closed = false;
      let ui = { phase: "addingStyle", statusText: "ok", selectedLabel: "x", addingStyle: true };
      let draft = { filterQuery: "", renameDraft: "", newPropName: "gap", newPropValue: "8px" };
      const subs = { ui: new Set(), draft: new Set(), tree: new Set(), inspector: new Set() };
      const mockCtx = {
        views: {
          ui: () => ui,
          draft: () => { if (closed) staleReads++; return draft; },
          tree: () => ({ rows: [] }),
          inspector: () => ({ rows: [] }),
        },
        subscribeView: (n, fn) => { subs[n].add(fn); return () => subs[n].delete(fn); },
        send() {},
        canAccept: () => true,
        getStateEpoch: () => 1,
      };
      const m = mountApp(host, mockCtx);
      // Dirty child view FIRST, close parent \`when\` SECOND in same coalesced tick!
      closed = true;
      draft = { ...draft, newPropName: "STALE" };
      for (const fn of subs.draft) fn();
      ui = { ...ui, phase: "idle", addingStyle: false };
      for (const fn of subs.ui) fn();
      m.flushSync();
      // Note: parent itself also subscribes to draft (filterIn), so check that child form is unmounted cleanly
      const formUnmounted = host.querySelector("form") === null;
      craft.whenZombieChildDiamond = {
        pass: formUnmounted,
        formUnmounted,
        note: "parent unmounts AddStyleForm before child flush runs",
      };
      m.destroy();
      host.remove();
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
      heapMb: {
        at1k: { armA: h1kA, armB: h1kB, armC: h1kC },
        at10k: { armA: h10kA, armB: h10kB, armC: h10kC },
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
