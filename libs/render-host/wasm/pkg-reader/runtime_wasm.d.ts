/* tslint:disable */
/* eslint-disable */

export class WasmRenderPlayer {
  free(): void;
  [Symbol.dispose](): void;
  constructor(bundle_json: string);
  getInterfaceJson(): string;
  setPublicParamJson(id: string, raw_value_json: string): string;
  setRoleColorJson(role: string, hex: string): string;
  setInputJson(slot: string, input_json: string): string;
  fireCueJson(cue_id: string, clock_json: string): string;
  setCueBeatsJson(beats_json: string): void;
  setDriverJson(driver: string, value_json: string, clock_json: string): string;
  goToSceneJson(scene_id: string, transition_json: string | null | undefined, clock_json: string): string;
  rollJson(seed: string, mode_json: string, policy_json: string, locked_json: string): string;
  resetSim(): void;
  tickJson(viewport_json: string, clock_json: string): string;
}

export function evaluateProjectTimelineJson(entries_json: string, t_secs: number): string;

export function seedToVec4(seed: string): Float32Array;

export function upgradeLegacyModuleJson(raw_json: string): string;

export function upgradeProjectJson(raw_json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly seedToVec4: (a: number, b: number) => [number, number];
  readonly upgradeLegacyModuleJson: (a: number, b: number) => [number, number, number, number];
  readonly upgradeProjectJson: (a: number, b: number) => [number, number, number, number];
  readonly evaluateProjectTimelineJson: (a: number, b: number, c: number) => [number, number, number, number];
  readonly __wbg_wasmrenderplayer_free: (a: number, b: number) => void;
  readonly wasmrenderplayer_from_bundle_json: (a: number, b: number) => [number, number, number];
  readonly wasmrenderplayer_getInterfaceJson: (a: number) => [number, number, number, number];
  readonly wasmrenderplayer_setPublicParamJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
  readonly wasmrenderplayer_setRoleColorJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
  readonly wasmrenderplayer_setInputJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
  readonly wasmrenderplayer_fireCueJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
  readonly wasmrenderplayer_setCueBeatsJson: (a: number, b: number, c: number) => [number, number];
  readonly wasmrenderplayer_setDriverJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
  readonly wasmrenderplayer_goToSceneJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
  readonly wasmrenderplayer_rollJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => [number, number, number, number];
  readonly wasmrenderplayer_resetSim: (a: number) => void;
  readonly wasmrenderplayer_tickJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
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
