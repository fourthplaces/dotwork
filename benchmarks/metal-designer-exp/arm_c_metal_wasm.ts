import initWasm, { WasmDesignerCore } from "./pkg-wasm/designer_wasm.js";
import { mountApp } from "./mounts/designer_exp.metal.mjs";
import { createWasmContextBridge } from "../../libs/pc-dom/src/index.ts";

export { initWasm, WasmDesignerCore };

export interface ArmCOptions {
  virtualized?: boolean;
  naiveFullCopy?: boolean;
}

/**
 * Arm C: Real Rust `paperclip` `Arc<Document>` + Rust `.machine` WASM core wired
 * straight into compiled `mountApp` via `createWasmContextBridge` + `opts.virtual`
 * (ZERO manual DOM bypass, ZERO manual dirty-bit plumbing!).
 */
export function mountArmC(rootEl: HTMLElement, core: WasmDesignerCore, opts: ArmCOptions = {}) {
  const virtualized = Boolean(opts.virtualized);
  const naiveFullCopy = Boolean(opts.naiveFullCopy);

  const bridge = createWasmContextBridge(core, {
    ui: { bit: 1 << 0, pull: () => JSON.parse(core.view_ui_json()) },
    draft: { bit: 1 << 1, pull: () => JSON.parse(core.view_draft_json()) },
    inspector: { bit: 1 << 3, pull: () => ({ rows: JSON.parse(core.view_inspector_json()) }) },
    tree: virtualized
      ? { bit: 1 << 2, pull: () => ({ rows: [] }) }
      : {
          bit: 1 << 2,
          pull: () => ({ rows: JSON.parse(core.view_tree_full_json()) }),
          patch: naiveFullCopy
            ? undefined
            : (prev) => {
                const p = JSON.parse(core.view_tree_patch_json());
                if (p.full) return { rows: p.rows };
                if (p.indices.length === 0) return prev;
                const next = prev.rows.slice();
                for (let i = 0; i < p.indices.length; i++) next[p.indices[i]] = p.rows[i];
                return { rows: next };
              },
        },
  });

  const mounted = mountApp(
    rootEl,
    bridge,
    virtualized
      ? {
          virtual: {
            layerTree: {
              scrollPort: "treeScroll",
              itemHeight: 28,
              overscan: 4,
              window: {
                total: () => core.tree_len(),
                slice: (start: number, count: number) =>
                  naiveFullCopy
                    ? JSON.parse(core.view_tree_full_json()).slice(start, start + count)
                    : JSON.parse(core.view_tree_window_json(start, count)),
              },
            },
          },
        }
      : undefined,
  );
  if (virtualized && mounted.nodes.treeScroll) {
    (mounted.nodes.treeScroll as HTMLElement).style.height = "420px";
  }

  return {
    nodes: mounted.nodes,
    dispatch(ev: string, payload: any = {}) {
      if (ev === "scroll" && mounted.nodes.treeScroll) {
        const scroller = mounted.nodes.treeScroll as HTMLElement;
        scroller.scrollTop = payload.scrollTop ?? 0;
        scroller.dispatchEvent(new Event("scroll"));
        return;
      }
      bridge.send(ev, payload);
      mounted.flushSync();
    },
    destroy() {
      mounted.destroy();
    },
  };
}
