/* tslint:disable */
/* eslint-disable */

export class WasmDotworkPlayer {
    free(): void;
    [Symbol.dispose](): void;
    activeScene(): string | undefined;
    advance(dt_secs: number): void;
    arenaLen(): number;
    arenaPtr(): number;
    clearParam(id: string): void;
    drawableSize(): Uint32Array;
    driverValue(id: string): number | undefined;
    earliestTime(): number;
    evalFrame(): number;
    fireCue(id: string): boolean;
    frameJson(): string;
    framePlanJson(): string;
    frameRate(): number;
    static fromBytes(bytes: Uint8Array | number[], options_json?: string | null): WasmDotworkPlayer;
    goToScene(id: string, transition_json?: string | null): void;
    interfaceJson(): string;
    isCalm(): boolean;
    isPlaying(): boolean;
    mediaJson(): string;
    static memory(): any;
    constructor(bundle_json: string, options_json?: string | null);
    openFramePlan(y_sign: number, offset_alignment: number): number;
    pause(): void;
    play(): void;
    posterJson(): string;
    static preflightJson(bundle_json: string, capabilities_json?: string | null): string;
    renderFrameAtJson(secs: number): string;
    rollJson(seed: string | null | undefined, mode: string): string;
    runtimeClass(): string;
    seed(): string;
    setCalm(calm: boolean): void;
    setDriver(id: string, value: number): void;
    setParamJson(id: string, value_json: string): string;
    setParamNumber(id: string, value: number): number;
    setRole(role: string, colour: string): string;
    setSlotJson(id: string, input_json: string): void;
    setStatesJson(states_json: string): void;
    setSurface(width_pts: number, height_pts: number, scale: number, mm_per_point?: number | null): void;
    setTime(secs: number): void;
    skinHash(): string | undefined;
    snapshotJson(): string;
    statusLen(): number;
    statusPtr(): number;
    takeEventsJson(): string;
    time(): number;
}

export class WasmRenderPlayer {
    free(): void;
    [Symbol.dispose](): void;
    fireCueJson(cue_id: string, clock_json: string): string;
    constructor(bundle_json: string);
    getInterfaceJson(): string;
    goToSceneJson(scene_id: string, transition_json: string | null | undefined, clock_json: string): string;
    resetSim(): void;
    rollJson(seed: string, mode_json: string, policy_json: string, locked_json: string): string;
    setCueBeatsJson(beats_json: string): void;
    setDriverJson(driver: string, value_json: string, clock_json: string): string;
    setInputJson(slot: string, input_json: string): string;
    setPublicParamJson(id: string, raw_value_json: string): string;
    setRoleColorJson(role: string, hex: string): string;
    tickJson(viewport_json: string, clock_json: string): string;
}

export class WasmRenderStudio {
    free(): void;
    [Symbol.dispose](): void;
    commandCatalogJson(): string;
    evaluateLiveJson(viewport_json: string, clock_json: string): string;
    executeJson(actor: string, origin_json: string, command_json: string): string;
    exportBundleJson(): string;
    getDocumentJson(): string;
    invokeCommandJson(actor: string, origin_json: string, name: string, args_json: string): string;
    constructor(studio_doc_json: string, modules_array_json: string);
    registerBundledAssetJson(hash_str: string, asset_json: string, bind_slot?: string | null): void;
    registerCompiledShaderJson(module_id: string, shader_json: string): void;
}

export class WasmStudioProject {
    free(): void;
    [Symbol.dispose](): void;
    evaluateTimelineJson(t_secs: number): string;
    executeJson(cmd_json: string): string;
    constructor(project_json: string);
    snapshotJson(): string;
}

export function evaluateProjectTimelineJson(entries_json: string, t_secs: number): string;

export function seedToVec4(seed: string): Float32Array;

export function upgradeLegacyModuleJson(raw_json: string): string;

export function upgradeProjectJson(raw_json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wasmdotworkplayer_free: (a: number, b: number) => void;
    readonly __wbg_wasmrenderplayer_free: (a: number, b: number) => void;
    readonly __wbg_wasmrenderstudio_free: (a: number, b: number) => void;
    readonly __wbg_wasmstudioproject_free: (a: number, b: number) => void;
    readonly evaluateProjectTimelineJson: (a: number, b: number, c: number) => [number, number, number, number];
    readonly seedToVec4: (a: number, b: number) => [number, number];
    readonly upgradeLegacyModuleJson: (a: number, b: number) => [number, number, number, number];
    readonly upgradeProjectJson: (a: number, b: number) => [number, number, number, number];
    readonly wasmdotworkplayer_activeScene: (a: number) => [number, number];
    readonly wasmdotworkplayer_advance: (a: number, b: number) => void;
    readonly wasmdotworkplayer_arenaLen: (a: number) => number;
    readonly wasmdotworkplayer_arenaPtr: (a: number) => number;
    readonly wasmdotworkplayer_clearParam: (a: number, b: number, c: number) => [number, number];
    readonly wasmdotworkplayer_drawableSize: (a: number) => [number, number];
    readonly wasmdotworkplayer_driverValue: (a: number, b: number, c: number) => [number, number];
    readonly wasmdotworkplayer_earliestTime: (a: number) => number;
    readonly wasmdotworkplayer_evalFrame: (a: number) => [number, number, number];
    readonly wasmdotworkplayer_fireCue: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmdotworkplayer_frameJson: (a: number) => [number, number];
    readonly wasmdotworkplayer_framePlanJson: (a: number) => [number, number, number, number];
    readonly wasmdotworkplayer_frameRate: (a: number) => number;
    readonly wasmdotworkplayer_fromBytes: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmdotworkplayer_goToScene: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmdotworkplayer_interfaceJson: (a: number) => [number, number];
    readonly wasmdotworkplayer_isCalm: (a: number) => number;
    readonly wasmdotworkplayer_isPlaying: (a: number) => number;
    readonly wasmdotworkplayer_mediaJson: (a: number) => [number, number];
    readonly wasmdotworkplayer_memory: () => any;
    readonly wasmdotworkplayer_new: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmdotworkplayer_openFramePlan: (a: number, b: number, c: number) => [number, number, number];
    readonly wasmdotworkplayer_pause: (a: number) => void;
    readonly wasmdotworkplayer_play: (a: number) => void;
    readonly wasmdotworkplayer_posterJson: (a: number) => [number, number];
    readonly wasmdotworkplayer_preflightJson: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly wasmdotworkplayer_renderFrameAtJson: (a: number, b: number) => [number, number, number, number];
    readonly wasmdotworkplayer_rollJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmdotworkplayer_runtimeClass: (a: number) => [number, number];
    readonly wasmdotworkplayer_seed: (a: number) => [number, number];
    readonly wasmdotworkplayer_setCalm: (a: number, b: number) => void;
    readonly wasmdotworkplayer_setDriver: (a: number, b: number, c: number, d: number) => [number, number];
    readonly wasmdotworkplayer_setParamJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmdotworkplayer_setParamNumber: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmdotworkplayer_setRole: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmdotworkplayer_setSlotJson: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmdotworkplayer_setStatesJson: (a: number, b: number, c: number) => [number, number];
    readonly wasmdotworkplayer_setSurface: (a: number, b: number, c: number, d: number, e: number, f: number) => void;
    readonly wasmdotworkplayer_setTime: (a: number, b: number) => void;
    readonly wasmdotworkplayer_skinHash: (a: number) => [number, number];
    readonly wasmdotworkplayer_snapshotJson: (a: number) => [number, number];
    readonly wasmdotworkplayer_statusLen: (a: number) => number;
    readonly wasmdotworkplayer_statusPtr: (a: number) => number;
    readonly wasmdotworkplayer_takeEventsJson: (a: number) => [number, number];
    readonly wasmdotworkplayer_time: (a: number) => number;
    readonly wasmrenderplayer_fireCueJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmrenderplayer_from_bundle_json: (a: number, b: number) => [number, number, number];
    readonly wasmrenderplayer_getInterfaceJson: (a: number) => [number, number, number, number];
    readonly wasmrenderplayer_goToSceneJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly wasmrenderplayer_resetSim: (a: number) => void;
    readonly wasmrenderplayer_rollJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => [number, number, number, number];
    readonly wasmrenderplayer_setCueBeatsJson: (a: number, b: number, c: number) => [number, number];
    readonly wasmrenderplayer_setDriverJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly wasmrenderplayer_setInputJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmrenderplayer_setPublicParamJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmrenderplayer_setRoleColorJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmrenderplayer_tickJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmrenderstudio_commandCatalogJson: (a: number) => [number, number, number, number];
    readonly wasmrenderstudio_evaluateLiveJson: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly wasmrenderstudio_executeJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly wasmrenderstudio_exportBundleJson: (a: number) => [number, number, number, number];
    readonly wasmrenderstudio_getDocumentJson: (a: number) => [number, number, number, number];
    readonly wasmrenderstudio_invokeCommandJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => [number, number, number, number];
    readonly wasmrenderstudio_new: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly wasmrenderstudio_registerBundledAssetJson: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number];
    readonly wasmrenderstudio_registerCompiledShaderJson: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly wasmstudioproject_evaluateTimelineJson: (a: number, b: number) => [number, number, number, number];
    readonly wasmstudioproject_executeJson: (a: number, b: number, c: number) => [number, number, number, number];
    readonly wasmstudioproject_new: (a: number, b: number) => [number, number, number];
    readonly wasmstudioproject_snapshotJson: (a: number) => [number, number, number, number];
    readonly dotwork_player_advance: (a: number, b: number) => void;
    readonly dotwork_player_clear_param: (a: number, b: number) => number;
    readonly dotwork_player_create_from_json: (a: number, b: number, c: number) => number;
    readonly dotwork_player_destroy: (a: number) => void;
    readonly dotwork_player_eval_frame_into: (a: number, b: number, c: number, d: number, e: number, f: number) => number;
    readonly dotwork_player_fire_cue: (a: number, b: number) => number;
    readonly dotwork_player_go_to_scene_json: (a: number, b: number, c: number) => number;
    readonly dotwork_player_interface_json: (a: number) => number;
    readonly dotwork_player_last_error: () => number;
    readonly dotwork_player_media_json: (a: number) => number;
    readonly dotwork_player_open_frame_plan: (a: number, b: number, c: number, d: number, e: number) => number;
    readonly dotwork_player_passes_json: (a: number) => number;
    readonly dotwork_player_preflight_json: (a: number, b: number) => number;
    readonly dotwork_player_roll_json: (a: number, b: number, c: number) => number;
    readonly dotwork_player_set_calm: (a: number, b: number) => void;
    readonly dotwork_player_set_driver: (a: number, b: number, c: number) => number;
    readonly dotwork_player_set_param_json: (a: number, b: number, c: number) => number;
    readonly dotwork_player_set_playing: (a: number, b: number) => void;
    readonly dotwork_player_set_role: (a: number, b: number, c: number) => number;
    readonly dotwork_player_set_states_json: (a: number, b: number) => number;
    readonly dotwork_player_set_surface: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly dotwork_player_set_time: (a: number, b: number) => void;
    readonly dotwork_player_string_free: (a: number) => void;
    readonly dotwork_player_take_events_json: (a: number) => number;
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
