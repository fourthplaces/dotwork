/* tslint:disable */
/* eslint-disable */

export function buildExplorationStartRequestJson(state_json: string, options_json: string): string;

export function decideEscapeJson(ctx_json: string): string;

export function formatShortcutLabel(shortcut: string, is_mac: boolean, hold: boolean): string;

export function searchQuickFindJson(items_json: string, raw_query: string): string;

export function selectExplorationControlsJson(state_json: string): string;

export function transitionEditSessionJson(state_json: string, event_json: string): string;

export function transitionExplorationJson(state_json: string, event_json: string): string;

export function transitionKeymapJson(active_holds_json: string, commands_json: string, env_json: string, event_json: string): string;

export function transitionSelectionJson(state_json: string, event_json: string, ctx_json: string): string;

export function transitionToolJson(state_json: string, event_json: string): string;

/**
 * Seam 2: pure workspace shell transition. An empty `state_json` uses `WorkspaceState::default()`.
 * Returns `WorkspaceTransitionResult` JSON (`{ state, effects, changed, keyHandled }`).
 */
export function transitionWorkspaceJson(state_json: string, event_json: string): string;

export function validateHitFenceJson(expected_json: string, incoming_json: string): boolean;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly buildExplorationStartRequestJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly decideEscapeJson: (a: number, b: number) => [number, number, number, number];
    readonly formatShortcutLabel: (a: number, b: number, c: number, d: number) => [number, number];
    readonly searchQuickFindJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly selectExplorationControlsJson: (a: number, b: number) => [number, number, number, number];
    readonly transitionEditSessionJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly transitionExplorationJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly transitionKeymapJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number, number];
    readonly transitionSelectionJson: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly transitionToolJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly transitionWorkspaceJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly validateHitFenceJson: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
