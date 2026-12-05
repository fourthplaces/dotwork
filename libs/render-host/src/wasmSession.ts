// Per-canvas WasmRenderStudio session: owns pure Rust state, checkpoint-backed undo/redo,
// custom variant scene syncing, candidate leases, layer pins, and slot assets with zero DOM/RAF ownership.

import {
  exploreControls,
  type AuthoringSnapshot,
  type CanvasLayerItem,
  type InspectorSection,
  type PersistedSurfaceSnapshot,
  type PlaytestCandidateItem,
  type PlaytestCandidatePatchItem,
  type PlaytestStateSnapshot,
  type RollMode,
  type SavedVariantSpec,
  type VariantItem,
} from '@dotwork/stage-protocol';
import { WasmRenderStudio } from '../wasm/pkg-studio/runtime_wasm.js';
import type { RenderPlan, StudioDocument } from './runtime/types.js';
import { createDemoSourceCanvas, flatParamsFromPass } from './runtime/utils.js';
import { buildDefaultRenderDocument, type LoadedRenderModule } from './modules.js';
import { buildRenderInspectorSections } from './inspector.js';
import { exportStudioBundle, hashAssetSnippet, type BundleExportResult } from './bundleExport.js';

export interface EvalClockInput {
  transition_secs: number;
  cue_clock: { mode: 'free_running' | 'paused'; secs: number };
  ambient_secs: number;
  since_last_input_secs: number;
  calm: boolean;
}

export interface StudioCommandResult {
  outcome: { outcome: string; message?: string };
  facts: Array<Record<string, unknown>>;
}

interface SessionCheckpoint {
  docJson: string;
  slotTexts: Record<string, string>;
  pinnedLayerStates: Record<string, string>;
  activeSceneIndex: number;
}

interface PublishedSceneEntry {
  id: string;
  label: string;
  body?: {
    kind?: string;
    params?: Record<string, Record<string, unknown>>;
    states?: Record<string, Record<string, string>>;
  };
}

const MAX_UNDO_CHECKPOINTS = 50;
const MAX_PERSISTED_DATA_URL_CHARS = 262_144;

function formatPatchValue(val: unknown): string {
  if (typeof val === 'number') {
    return Math.abs(val) >= 10
      ? String(Math.round(val * 10) / 10)
      : String(Math.round(val * 100) / 100);
  }
  if (typeof val === 'boolean') return val ? 'On' : 'Off';
  if (typeof val === 'string') return val;
  return JSON.stringify(val);
}

function getNonStateScenes(doc: StudioDocument | null): PublishedSceneEntry[] {
  const raw = Array.isArray(doc?.published.scenes) ? (doc.published.scenes as PublishedSceneEntry[]) : [];
  return raw.filter((sc) => !String(sc?.id ?? '').startsWith('state-'));
}

export class RenderWasmSession {
  readonly mod: LoadedRenderModule;
  private studio: WasmRenderStudio | null;
  private holdLeaseId: string | null = null;
  private previewCandidateId: string | null = null;
  private sweepCounter = 1;
  private rollCounter = 1;
  private undoStack: SessionCheckpoint[] = [];
  private redoStack: SessionCheckpoint[] = [];
  private disposed = false;

  activeSceneIndex = 0;
  driverScroll = 0;
  activeSample = 'portrait';
  slotTexts: Record<string, string> = {};
  pinnedLayerStates: Record<string, string> = {};
  sourceEl: HTMLCanvasElement | HTMLImageElement | null = null;
  maskEl: HTMLCanvasElement | HTMLImageElement | null = null;
  sourceDataUrl: string | null = null;
  maskDataUrl: string | null = null;

  constructor(mod: LoadedRenderModule, initialPresetId?: string | null) {
    this.mod = mod;
    const rawPresets =
      mod.rawManifestJson.presets && typeof mod.rawManifestJson.presets === 'object'
        ? Object.keys(mod.rawManifestJson.presets as Record<string, unknown>)
        : [];
    const preferredPresetId = initialPresetId ?? rawPresets[0] ?? null;
    const renderDoc = buildDefaultRenderDocument(mod.manifest, preferredPresetId);
    const studioDoc: StudioDocument = {
      revision: 0,
      published: renderDoc,
      locked_params: [],
    };
    this.studio = new WasmRenderStudio(
      JSON.stringify(studioDoc),
      JSON.stringify([mod.manifest]),
    );
    if (mod.compiledShader) {
      this.studio.registerCompiledShaderJson(mod.manifest.id, JSON.stringify(mod.compiledShader));
    }

    // Seed default text slots (e.g. Riso Print `headline`)
    const rawInputs = Array.isArray(mod.rawManifestJson.inputs)
      ? (mod.rawManifestJson.inputs as Array<{ id?: string; type?: string; default?: unknown }>)
      : [];
    for (const inp of rawInputs) {
      if (inp?.id && (inp.type === 'text' || inp.id === 'headline') && typeof inp.default === 'string') {
        this.slotTexts[inp.id] = inp.default;
        this.execute({
          cmd: 'set_input',
          slot: inp.id,
          value: { kind: 'text', text: inp.default },
        });
      }
    }

    // Seed demo illustration canvas for image-filter modules when running in a browser DOM
    if (mod.spec.supportsCutout && typeof document !== 'undefined') {
      this.setDemoSample('portrait');
    }
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  getSceneIdAt(sceneIndex: number): string | null {
    const scenes = getNonStateScenes(this.getDocument());
    if (scenes.length === 0) return null;
    const idx = Math.max(0, Math.min(sceneIndex, scenes.length - 1));
    return scenes[idx]?.id ?? null;
  }

  getActiveVariantId(): string | null {
    const doc = this.getDocument();
    const scenes = getNonStateScenes(doc);
    const active = scenes[this.activeSceneIndex];
    if (active?.id.startsWith('take-')) return active.id;
    if (this.activeSceneIndex === 0) {
      const nodePreset = doc?.published.nodes[0]?.preset ?? null;
      if (nodePreset) return nodePreset;
    }
    return active?.id ?? null;
  }

  getPrimaryNodeId(): string {
    const doc = this.getDocument();
    return doc?.published.nodes[0]?.id ?? 'main';
  }

  captureLayerStates(plan: RenderPlan | null): Record<string, string> {
    const out: Record<string, string> = {};
    const firstPass = plan?.passes[0];
    for (const layer of this.mod.manifest.layers ?? []) {
      const val = this.pinnedLayerStates[layer.id] ?? firstPass?.layers?.[layer.id]?.state ?? null;
      if (val) out[layer.id] = val;
    }
    return out;
  }

  getPresetLabel(): string {
    const doc = this.getDocument();
    const scenes = getNonStateScenes(doc);
    const activeScene = scenes[this.activeSceneIndex];
    if (activeScene?.id.startsWith('take-')) {
      return activeScene.label || activeScene.id;
    }
    const pid = doc?.published.nodes[0]?.preset ?? null;
    if (!pid) return this.mod.spec.title;
    return this.mod.manifest.presets?.[pid]?.label ?? pid;
  }

  getDocument(): StudioDocument | null {
    if (!this.studio || this.disposed) return null;
    return JSON.parse(this.studio.getDocumentJson()) as StudioDocument;
  }

  execute(cmd: Record<string, unknown>): StudioCommandResult {
    if (!this.studio || this.disposed) {
      return { outcome: { outcome: 'rejected', message: 'Studio session disposed' }, facts: [] };
    }
    const raw = this.studio.executeJson('craig', JSON.stringify('human'), JSON.stringify(cmd));
    return JSON.parse(raw) as StudioCommandResult;
  }

  private captureCheckpoint(): SessionCheckpoint | null {
    if (!this.studio || this.disposed) return null;
    return {
      docJson: this.studio.getDocumentJson(),
      slotTexts: { ...this.slotTexts },
      pinnedLayerStates: { ...this.pinnedLayerStates },
      activeSceneIndex: this.activeSceneIndex,
    };
  }

  private pushUndoCheckpoint(snap: SessionCheckpoint | null) {
    if (!snap) return;
    this.undoStack.push(snap);
    if (this.undoStack.length > MAX_UNDO_CHECKPOINTS) {
      this.undoStack.shift();
    }
    this.redoStack = [];
  }

  private rehydrateStudioFromDoc(
    docOrJson: StudioDocument | string,
    opts?: {
      slotTexts?: Record<string, string>;
      pinnedLayerStates?: Record<string, string>;
      activeSceneIndex?: number;
    },
  ) {
    if (this.disposed) return;
    this.clearCandidateHold();
    const prev = this.studio;
    this.studio = null;
    prev?.free();

    const docJson = typeof docOrJson === 'string' ? docOrJson : JSON.stringify(docOrJson);
    const nextStudio = new WasmRenderStudio(docJson, JSON.stringify([this.mod.manifest]));
    if (this.mod.compiledShader) {
      nextStudio.registerCompiledShaderJson(
        this.mod.manifest.id,
        JSON.stringify(this.mod.compiledShader),
      );
    }
    this.studio = nextStudio;

    if (opts?.slotTexts) {
      this.slotTexts = { ...opts.slotTexts };
    }
    if (opts?.pinnedLayerStates) {
      this.pinnedLayerStates = { ...opts.pinnedLayerStates };
    }
    for (const [slot, text] of Object.entries(this.slotTexts)) {
      this.execute({ cmd: 'set_input', slot, value: { kind: 'text', text } });
    }

    const scenes = getNonStateScenes(this.getDocument());
    const targetIdx =
      opts?.activeSceneIndex !== undefined ? opts.activeSceneIndex : this.activeSceneIndex;
    this.activeSceneIndex =
      scenes.length > 0 ? Math.max(0, Math.min(targetIdx, scenes.length - 1)) : 0;

    if (this.activeSceneIndex > 0 && scenes[this.activeSceneIndex]) {
      this.execute({
        cmd: 'preview_scene',
        scene_id: scenes[this.activeSceneIndex].id,
        transition: { duration_secs: 0, curve: 'linear' },
        clock: {
          transition_secs: 0,
          cue_clock: { mode: 'paused', secs: 0 },
          ambient_secs: 0,
          since_last_input_secs: 0,
          calm: false,
        },
      });
    }
  }

  /** Capture all non-hidden editable param values so saved takes never freeze hidden state-machine uniforms. */
  captureEditableParams(plan: RenderPlan | null): Record<string, unknown> {
    const firstPass = plan?.passes[0];
    const liveValues = firstPass ? flatParamsFromPass(firstPass) : {};
    const sdoc = this.getDocument();
    const nodeParams = (sdoc?.published.nodes[0]?.params ?? {}) as Record<string, unknown>;
    const out: Record<string, unknown> = {};
    for (const spec of this.mod.manifest.params) {
      if (spec.hidden) continue;
      if (spec.id in liveValues && liveValues[spec.id] !== undefined) {
        out[spec.id] = liveValues[spec.id];
      } else if (spec.id in nodeParams && nodeParams[spec.id] !== undefined) {
        out[spec.id] = nodeParams[spec.id];
      } else {
        out[spec.id] = spec.default;
      }
    }
    return out;
  }

  /** Capture a candidate's param map by layering its patches over current editable params. */
  captureCandidateParams(candidateId: string, plan: RenderPlan | null): Record<string, unknown> | null {
    const sdoc = this.getDocument();
    const cand = sdoc?.candidates?.[candidateId];
    if (!cand) return null;
    const base = this.captureEditableParams(plan);
    const hiddenIds = new Set(this.mod.manifest.params.filter((p) => p.hidden).map((p) => p.id));
    for (const [refKey, val] of Object.entries(cand.patches ?? {})) {
      const paramId = refKey.includes('.') ? refKey.slice(refKey.indexOf('.') + 1) : refKey;
      if (paramId && !hiddenIds.has(paramId)) {
        base[paramId] = val;
      }
    }
    return base;
  }

  /**
   * Synchronize board-shared saved takes into this session's `published.scenes`
   * while preserving preset scenes first, custom `take-*` scenes second, and `state-*` scenes last.
   */
  syncCustomVariants(
    variants: SavedVariantSpec[],
    opts?: { activateVariantId?: string | null; recordUndo?: boolean },
  ) {
    const sdoc = this.getDocument();
    if (!sdoc) return;
    const before = opts?.recordUndo ? this.captureCheckpoint() : null;
    const prevActiveId = this.getActiveVariantId();
    const existingScenes = (sdoc.published.scenes ?? []) as PublishedSceneEntry[];
    const builtInScenes = existingScenes.filter(
      (sc) => !String(sc?.id ?? '').startsWith('take-') && !String(sc?.id ?? '').startsWith('state-'),
    );
    const stateScenes = existingScenes.filter((sc) => String(sc?.id ?? '').startsWith('state-'));
    const hiddenIds = new Set(this.mod.manifest.params.filter((p) => p.hidden).map((p) => p.id));

    const nodeId = this.getPrimaryNodeId();
    const customScenes: PublishedSceneEntry[] = variants.map((v) => {
      const filteredParams: Record<string, unknown> = {};
      for (const [k, val] of Object.entries(v.params ?? {})) {
        if (!hiddenIds.has(k)) filteredParams[k] = val;
      }
      const hasStates = v.layerStates && Object.keys(v.layerStates).length > 0;
      return {
        id: v.id,
        label: v.label,
        body: {
          kind: 'overrides',
          params: { [nodeId]: filteredParams },
          ...(hasStates ? { states: { [nodeId]: { ...v.layerStates } } } : {}),
        },
      };
    });

    const nextScenes = [...builtInScenes, ...customScenes, ...stateScenes];
    sdoc.published.scenes = nextScenes;

    const nonState = [...builtInScenes, ...customScenes];
    const desiredId = opts?.activateVariantId ?? prevActiveId;
    const nextIdx = desiredId ? nonState.findIndex((s) => s.id === desiredId) : this.activeSceneIndex;
    const resolvedIdx = nextIdx >= 0 ? nextIdx : 0;

    if (opts?.recordUndo) {
      this.pushUndoCheckpoint(before);
    }
    this.rehydrateStudioFromDoc(sdoc, { activeSceneIndex: resolvedIdx });
  }

  private nextSeedString(prefix: string): string {
    const seq = this.rollCounter++;
    const tag = hashAssetSnippet(`${this.mod.spec.moduleId}:${prefix}:${seq}`).slice(1, 7);
    return `${prefix}${seq}-${tag}`;
  }

  clearCandidateHold() {
    if (!this.holdLeaseId) return;
    const lease = this.holdLeaseId;
    this.holdLeaseId = null;
    this.previewCandidateId = null;
    this.execute({ cmd: 'end_hold', lease_id: lease, commit: 'discard' });
  }

  private ensureCandidateHold(candidateId: string): string {
    if (this.holdLeaseId) this.clearCandidateHold();
    const leaseId = `cand-${this.sweepCounter}-${this.rollCounter}`;
    this.execute({
      cmd: 'begin_hold',
      lease_id: leaseId,
      target: { target: 'candidate', candidate: candidateId },
      started_at_secs: 0,
    });
    this.holdLeaseId = leaseId;
    return leaseId;
  }

  evaluate(width: number, height: number, dpr: number, clock: EvalClockInput): RenderPlan | null {
    if (!this.studio || this.disposed) return null;
    const plan = JSON.parse(
      this.studio.evaluateLiveJson(
        JSON.stringify({
          width: Math.max(64, Math.round(width)),
          height: Math.max(64, Math.round(height)),
          backing_scale: dpr,
        }),
        JSON.stringify(clock),
      ),
    ) as RenderPlan;
    const pass = plan.passes[0];
    if (pass && Object.keys(this.pinnedLayerStates).length > 0 && this.mod.manifest.states?.length) {
      for (const [layerId, pinnedId] of Object.entries(this.pinnedLayerStates)) {
        const st = this.mod.manifest.states.find(
          (s) => s.id === pinnedId && (s.layer ?? 'default') === layerId,
        );
        if (st) {
          for (const [k, v] of Object.entries(st.values ?? {})) {
            if (typeof v === 'number') pass.values[k] = { kind: 'float', value: v };
            else if (typeof v === 'boolean') pass.values[k] = { kind: 'bool', value: v };
            else if (typeof v === 'string') pass.values[k] = { kind: 'choice', value: v };
          }
          pass.layers[layerId] = { state: pinnedId, progress: 1 };
        }
      }
    }
    return plan;
  }

  buildCanvasLayers(plan: RenderPlan | null): CanvasLayerItem[] {
    const sdoc = this.getDocument();
    if (!sdoc) return [];
    const firstPass = plan?.passes[0];
    const liveValues = firstPass ? flatParamsFromPass(firstPass) : {};
    const manifest = this.mod.manifest;

    const targetBadge = manifest.targets?.some(
      (t) => t.backend === 'plugin' && t.runtime === 'poster-canvas/v1',
    )
      ? '2D'
      : this.mod.compiledShader?.targets?.glsl_es300
        ? 'WGSL'
        : 'WebGL2';

    const items: CanvasLayerItem[] = [];
    const nodes = sdoc.published.nodes ?? [];
    const primaryPassId = nodes[0] ? `pass:${nodes[0].id}` : null;

    for (const node of nodes) {
      items.push({
        id: `pass:${node.id}`,
        parentId: null,
        name: this.mod.spec.title,
        kind: 'pass',
        badge: targetBadge,
      });
    }

    const rawInputs: Array<{
      id?: string;
      label?: string;
      port?: string;
      kind?: string;
      type?: string;
    }> = Array.isArray(this.mod.rawManifestJson.inputs)
      ? (this.mod.rawManifestJson.inputs as Array<{
          id?: string;
          label?: string;
          port?: string;
          kind?: string;
          type?: string;
        }>)
      : (manifest.inputs ?? []);
    const hasUseMask = manifest.params.some((p) => p.id === 'useMask' && p.type === 'bool');
    for (const inp of rawInputs) {
      if (!inp?.id) continue;
      const isSignal =
        inp.port === 'signal' ||
        inp.kind === 'trigger' ||
        inp.kind === 'scalar' ||
        inp.type === 'trigger' ||
        inp.type === 'scalar';
      if (isSignal) continue;
      const isMask = inp.id === 'mask' || inp.kind === 'mask' || inp.type === 'mask';
      const isText = inp.kind === 'text' || inp.type === 'text' || inp.id === 'headline';
      const maskVisible = hasUseMask ? Boolean(liveValues.useMask ?? true) : true;
      items.push({
        id: `input:${inp.id}`,
        parentId: primaryPassId,
        name: inp.label ?? inp.id,
        kind: isMask ? 'mask' : 'input',
        badge: isMask ? (this.maskEl ? 'Cutout' : 'Mask') : isText ? 'Text' : 'Image',
        toggleable: isMask && hasUseMask,
        hidden: isMask && hasUseMask ? !maskVisible : false,
      });
    }

    for (const layer of manifest.layers ?? []) {
      const liveState =
        this.pinnedLayerStates[layer.id] ??
        firstPass?.layers?.[layer.id]?.state ??
        layer.initial ??
        null;
      const prettyName = layer.id.charAt(0).toUpperCase() + layer.id.slice(1);
      items.push({
        id: `state:${layer.id}`,
        parentId: primaryPassId,
        name: prettyName,
        kind: 'state',
        badge: liveState,
      });
    }

    return items;
  }

  toggleLayerVisibility(layerId: string, plan: RenderPlan | null): boolean {
    if (layerId !== 'input:mask') return false;
    const hasUseMask = this.mod.manifest.params.some((p) => p.id === 'useMask' && p.type === 'bool');
    if (!hasUseMask) return false;
    const liveValues = plan?.passes[0] ? flatParamsFromPass(plan.passes[0]) : {};
    const cur = Boolean(liveValues.useMask ?? true);
    this.setParam('useMask', !cur);
    return true;
  }

  activateLayer(
    layerId: string,
    clock: EvalClockInput,
    plan: RenderPlan | null,
  ): { changed: boolean; resetClock: boolean } {
    if (!layerId.startsWith('state:')) return { changed: false, resetClock: false };
    const stateLayerId = layerId.slice('state:'.length);
    const states = (this.mod.manifest.states ?? []).filter(
      (s) => (s.layer ?? 'default') === stateLayerId,
    );
    if (states.length < 2) return { changed: false, resetClock: false };
    const cur =
      this.pinnedLayerStates[stateLayerId] ??
      plan?.passes[0]?.layers?.[stateLayerId]?.state ??
      states[0].id;
    const curIdx = states.findIndex((s) => s.id === cur);
    const next = states[(curIdx + 1) % states.length];
    const { resetClock } = this.setLayerState(stateLayerId, next.id, clock, cur);
    return { changed: true, resetClock };
  }

  buildSnapshots(
    plan: RenderPlan | null,
    calm: boolean,
    ctx: {
      surfaceId?: string;
      rollMode?: RollMode;
      transitionDurationSecs?: number;
      transitionCurve?: string;
      transitionScopeMode?: 'all' | 'state';
    } = {},
  ): {
    sections: InspectorSection[];
    playtest: PlaytestStateSnapshot;
    authoring: AuthoringSnapshot;
  } | null {
    const sdoc = this.getDocument();
    if (!sdoc) return null;
    const firstPass = plan?.passes[0];
    const liveValues = firstPass ? flatParamsFromPass(firstPass) : {};
    const activePreset = sdoc.published.nodes[0]?.preset ?? null;

    const lockedParams = new Set<string>();
    for (const ref of sdoc.locked_params ?? []) {
      if (ref && ref.node === 'main' && typeof ref.param === 'string') {
        lockedParams.add(ref.param);
      }
    }

    const layerStates: Record<string, string | null> = {};
    for (const [lid, lval] of Object.entries(firstPass?.layers ?? {})) {
      layerStates[lid] = lval?.state ?? null;
    }

    const nonStateScenes = getNonStateScenes(sdoc);
    const activeStateLabel = nonStateScenes[this.activeSceneIndex]?.label ?? this.getPresetLabel();

    const sections = buildRenderInspectorSections(this.mod.manifest, liveValues, activePreset, {
      lockedParams,
      layerStates,
      slotTexts: this.slotTexts,
      activeSample: this.activeSample,
      transitionDurationSecs: ctx.transitionDurationSecs ?? 0.55,
      transitionCurve: ctx.transitionCurve ?? 'spring(0)',
      transitionScopeMode: nonStateScenes.length > 1 ? ctx.transitionScopeMode : undefined,
      activeStateLabel,
    });

    const paramLabels = new Map<string, string>();
    for (const p of this.mod.manifest.params) {
      paramLabels.set(p.id, p.label ?? p.id);
    }

    const scenes = nonStateScenes.map((sc, idx) => ({
      id: sc.id ?? String(idx),
      label: sc.label ?? `Scene ${idx + 1}`,
      custom: String(sc.id ?? '').startsWith('take-'),
    }));

    const cues = (sdoc.published.interface?.cues ?? []).map((c) => ({
      id: c.id,
      label: c.label ?? c.id,
    }));

    const drivers = (sdoc.published.interface?.drivers ?? []).map((d) => ({
      id: d.id,
      label: d.label ?? d.id,
      value: d.id === 'scroll' ? this.driverScroll : 0,
    }));

    const candidates: PlaytestCandidateItem[] = Object.values(sdoc.candidates ?? {}).map((c) => {
      const patches: PlaytestCandidatePatchItem[] = Object.entries(c.patches ?? {}).map(
        ([refKey, val]) => {
          const paramId = refKey.includes('.') ? refKey.slice(refKey.indexOf('.') + 1) : refKey;
          return {
            paramId,
            label: paramLabels.get(paramId) ?? paramId,
            valueText: formatPatchValue(val),
          };
        },
      );
      return {
        id: c.id,
        label: c.explored_outside_sweet ? `${c.label} ✦` : c.label,
        active: this.previewCandidateId === c.id,
        exploredOutsideSweet: Boolean(c.explored_outside_sweet),
        patches,
      };
    });

    const activeNode = sdoc.published.nodes[0];
    const hasLiveOverrides = Boolean(
      activeNode?.params && Object.keys(activeNode.params).length > 0,
    );
    const activeBuiltInId =
      this.activeSceneIndex === 0 && activeNode?.preset
        ? activeNode.preset
        : nonStateScenes[this.activeSceneIndex]?.id ?? null;

    const variants: VariantItem[] = [
      ...scenes.map((sc, idx): VariantItem => {
        const isActive = !this.previewCandidateId && (
          sc.custom
            ? idx === this.activeSceneIndex
            : sc.id === activeBuiltInId && !(nonStateScenes[this.activeSceneIndex]?.id.startsWith('take-'))
        );
        return {
          id: sc.id,
          label: sc.label,
          lifecycle: sc.custom ? 'saved' : 'builtIn',
          active: isActive,
          modified: !sc.custom && isActive && this.activeSceneIndex === 0 && hasLiveOverrides,
        };
      }),
      ...candidates.map((cand): VariantItem => ({
        id: cand.id,
        label: cand.label,
        lifecycle: 'ephemeral',
        active: Boolean(cand.active),
        exploredOutsideSweet: cand.exploredOutsideSweet,
        patches: cand.patches,
      })),
    ];

    const rollMode: RollMode = ctx.rollMode ?? 'explore15';

    const playtest: PlaytestStateSnapshot = {
      scenes,
      activeSceneIndex: this.activeSceneIndex,
      cues,
      drivers,
      calm,
      supportsCutout: this.mod.spec.supportsCutout,
      supportsExportBundle: true,
      supportsRoll: true,
      supportsSweep: true,
      supportsSaveVariant: true,
      supportsMultiSurface: true,
      rollMode,
      variants,
      candidates,
      previewCandidateId: this.previewCandidateId,
    };

    const authoring: AuthoringSnapshot = {
      surfaceId: ctx.surfaceId ?? 'canvas-1',
      capabilities: {
        roll: true,
        sweep: true,
        cutout: this.mod.spec.supportsCutout,
        exportBundle: true,
        saveVariant: true,
        multiSurface: true,
      },
      rollMode,
      variants,
      previewVariantId: this.previewCandidateId,
      layers: this.buildCanvasLayers(plan),
      canUndo: this.canUndo,
      canRedo: this.canRedo,
    };

    return { sections, playtest, authoring };
  }

  /**
   * Ensure live editing targets scene 0 (`nodes[0].params`) cleanly:
   * - If active scene is a built-in preset, materialize that preset onto `nodes[0]`.
   * - If active scene is a custom `take-*`, materialize ALL of its `body.params.main` overrides onto `nodes[0]`
   *   so dragging any slider edits the custom take instead of snapping back to preset 0.
   */
  private ensureBaseSceneEditable() {
    if (this.activeSceneIndex === 0) return;
    const sdoc = this.getDocument();
    const scenes = getNonStateScenes(sdoc);
    const activeScene = scenes[this.activeSceneIndex];
    const activeSceneId = activeScene?.id ?? null;
    const baseSceneId = scenes[0]?.id ?? null;

    if (activeSceneId && activeSceneId in (this.mod.manifest.presets ?? {})) {
      this.execute({
        cmd: 'apply_mutations',
        mode: 'apply',
        mutations: [{ op: 'set_node_preset', node: 'main', preset: activeSceneId, clear_overrides: true }],
      });
    } else if (activeScene?.body?.params?.main) {
      const hiddenIds = new Set(this.mod.manifest.params.filter((p) => p.hidden).map((p) => p.id));
      const mutations = Object.entries(activeScene.body.params.main)
        .filter(([param]) => !hiddenIds.has(param))
        .map(([param, value]) => ({
          op: 'set_param',
          target: { node: 'main', param },
          value,
        }));
      if (mutations.length > 0) {
        this.execute({ cmd: 'apply_mutations', mode: 'apply', mutations });
      }
    }

    if (baseSceneId) {
      this.execute({
        cmd: 'preview_scene',
        scene_id: baseSceneId,
        transition: { duration_secs: 0, curve: 'linear' },
        clock: {
          transition_secs: 0,
          cue_clock: { mode: 'paused', secs: 0 },
          ambient_secs: 0,
          since_last_input_secs: 0,
          calm: false,
        },
      });
    }
    this.activeSceneIndex = 0;
  }

  setParam(paramId: string, value: unknown): StudioCommandResult {
    const before = this.captureCheckpoint();
    this.ensureBaseSceneEditable();
    const nextVal = value === '__reroll__' ? this.nextSeedString('d') : value;
    const res = this.execute({
      cmd: 'apply_mutations',
      mode: 'apply',
      mutations: [{ op: 'set_param', target: { node: 'main', param: paramId }, value: nextVal }],
    });
    if (res.outcome?.outcome === 'applied') this.pushUndoCheckpoint(before);
    return res;
  }

  /**
   * Apply a composed multi-variant parameter overlay atomically onto scene 0 without
   * polluting the user's undo history (used when toggling combinable variant checkboxes).
   */
  applyComposedParams(presetId: string | null, params: Record<string, unknown>): void {
    const sdoc = this.getDocument();
    const scenes = getNonStateScenes(sdoc);
    const baseSceneId = scenes[0]?.id ?? null;
    if (this.activeSceneIndex !== 0 && baseSceneId) {
      this.execute({
        cmd: 'preview_scene',
        scene_id: baseSceneId,
        transition: { duration_secs: 0, curve: 'linear' },
        clock: {
          transition_secs: 0,
          cue_clock: { mode: 'paused', secs: 0 },
          ambient_secs: 0,
          since_last_input_secs: 0,
          calm: false,
        },
      });
      this.activeSceneIndex = 0;
    }
    const targetPreset =
      presetId ??
      sdoc?.published.nodes[0]?.preset ??
      Object.keys(this.mod.manifest.presets ?? {})[0] ??
      null;
    const hiddenIds = new Set(this.mod.manifest.params.filter((p) => p.hidden).map((p) => p.id));
    const mutations: Array<Record<string, unknown>> = [];
    if (targetPreset) {
      mutations.push({
        op: 'set_node_preset',
        node: 'main',
        preset: targetPreset,
        clear_overrides: true,
      });
    }
    for (const [param, value] of Object.entries(params)) {
      if (hiddenIds.has(param)) continue;
      mutations.push({ op: 'set_param', target: { node: 'main', param }, value });
    }
    if (mutations.length > 0) {
      this.execute({ cmd: 'apply_mutations', mode: 'apply', mutations });
    }
  }

  applyPreset(presetId: string): StudioCommandResult {
    const before = this.captureCheckpoint();
    const sdoc = this.getDocument();
    const scenes = getNonStateScenes(sdoc);
    const baseSceneId = scenes[0]?.id ?? null;
    if (this.activeSceneIndex !== 0 && baseSceneId) {
      this.execute({
        cmd: 'preview_scene',
        scene_id: baseSceneId,
        transition: { duration_secs: 0, curve: 'linear' },
        clock: {
          transition_secs: 0,
          cue_clock: { mode: 'paused', secs: 0 },
          ambient_secs: 0,
          since_last_input_secs: 0,
          calm: false,
        },
      });
      this.activeSceneIndex = 0;
    }
    const res = this.execute({
      cmd: 'apply_mutations',
      mode: 'apply',
      mutations: [{ op: 'set_node_preset', node: 'main', preset: presetId, clear_overrides: true }],
    });
    if (res.outcome?.outcome === 'applied') this.pushUndoCheckpoint(before);
    return res;
  }

  rollParams(
    mode: RollMode = 'explore15',
    groupId?: string | null,
    plan?: RenderPlan | null,
  ): StudioCommandResult {
    const before = this.captureCheckpoint();
    this.clearCandidateHold();
    this.ensureBaseSceneEditable();

    if (groupId) {
      const snap = this.buildSnapshots(plan ?? null, false, { rollMode: mode });
      if (snap) {
        const sampled = exploreControls(snap.sections, new Set<string>(), {
          count: 1,
          mode,
          seed: this.nextSeedString('group'),
          groupId,
        })[0];
        if (sampled) {
          const mutations = Object.entries(sampled.values)
            .filter(([cid]) => cid.startsWith('render.param.'))
            .map(([cid, value]) => ({
              op: 'set_param',
              target: { node: 'main', param: cid.slice('render.param.'.length) },
              value,
            }));
          if (mutations.length > 0) {
            const res = this.execute({ cmd: 'apply_mutations', mode: 'apply', mutations });
            if (res.outcome?.outcome === 'applied') this.pushUndoCheckpoint(before);
            return res;
          }
        }
      }
    }

    const res = this.execute({
      cmd: 'roll',
      seed: this.nextSeedString('roll'),
      mode,
      policy: 'respect_locks',
    });
    if (res.outcome?.outcome === 'applied') this.pushUndoCheckpoint(before);
    return res;
  }

  toggleParamLock(paramId: string, locked: boolean): StudioCommandResult {
    const before = this.captureCheckpoint();
    const res = this.execute({
      cmd: 'apply_mutations',
      mode: 'apply',
      mutations: [
        { op: 'toggle_param_lock', target: { node: 'main', param: paramId }, locked: Boolean(locked) },
      ],
    });
    if (res.outcome?.outcome === 'applied') this.pushUndoCheckpoint(before);
    return res;
  }

  undo(): boolean {
    if (this.undoStack.length === 0) return false;
    this.clearCandidateHold();
    const current = this.captureCheckpoint();
    const prev = this.undoStack.pop()!;
    if (current) this.redoStack.push(current);
    this.rehydrateStudioFromDoc(prev.docJson, {
      slotTexts: prev.slotTexts,
      pinnedLayerStates: prev.pinnedLayerStates,
      activeSceneIndex: prev.activeSceneIndex,
    });
    return true;
  }

  redo(): boolean {
    if (this.redoStack.length === 0) return false;
    this.clearCandidateHold();
    const current = this.captureCheckpoint();
    const next = this.redoStack.pop()!;
    if (current) this.undoStack.push(current);
    this.rehydrateStudioFromDoc(next.docJson, {
      slotTexts: next.slotTexts,
      pinnedLayerStates: next.pinnedLayerStates,
      activeSceneIndex: next.activeSceneIndex,
    });
    return true;
  }

  goToScene(
    sceneIndex: number,
    durationSecs: number | undefined,
    clock: EvalClockInput,
    curve = 'spring(0)',
  ): string | null {
    const scenes = getNonStateScenes(this.getDocument());
    if (scenes.length === 0) return null;
    this.clearCandidateHold();
    const idx = Math.max(0, Math.min(sceneIndex, scenes.length - 1));
    const sceneId = scenes[idx]?.id ?? String(idx);
    this.activeSceneIndex = idx;
    this.execute({
      cmd: 'preview_scene',
      scene_id: sceneId,
      transition: { duration_secs: durationSecs ?? 0.55, curve },
      clock,
    });
    return sceneId;
  }

  goToVariant(
    variantId: string,
    durationSecs: number | undefined,
    clock: EvalClockInput,
    curve = 'spring(0)',
  ): string | null {
    const scenes = getNonStateScenes(this.getDocument());
    const idx = scenes.findIndex((s) => s.id === variantId);
    if (idx >= 0) {
      return this.goToScene(idx, durationSecs, clock, curve);
    }
    const sdoc = this.getDocument();
    if (sdoc?.candidates?.[variantId]) {
      this.previewCandidate(variantId);
      return variantId;
    }
    return null;
  }

  fireCue(cueId: string, clock: EvalClockInput): StudioCommandResult {
    this.pinnedLayerStates = {};
    return this.execute({ cmd: 'preview_cue', cue_id: cueId, clock });
  }

  setDriver(driver: string, value: number | boolean, clock: EvalClockInput): { crossed: boolean } {
    const prev = this.driverScroll;
    if (driver === 'scroll' && typeof value === 'number' && Number.isFinite(value)) {
      this.driverScroll = Math.max(0, Math.min(1, value));
    }
    const driverValue =
      typeof value === 'boolean'
        ? { kind: 'bool', value }
        : { kind: 'scalar', value: Number(value) || 0 };
    const res = this.execute({ cmd: 'preview_driver', driver, value: driverValue, clock });
    const crossed =
      (prev < 0.5 && this.driverScroll >= 0.5) ||
      (prev >= 0.5 && this.driverScroll < 0.5) ||
      res.facts.some((f) => String(f.fact ?? '').includes('cue'));
    return { crossed };
  }

  setLayerState(
    layerId: string,
    stateId: string,
    clock: EvalClockInput,
    curState: string | null,
  ): { resetClock: boolean } {
    const transitions = (this.mod.manifest.transitions ?? []).filter(
      (t) => !t.layer || t.layer === layerId,
    );
    const hasAutoLeave = transitions.some((t) => t.from === stateId && !t.when);
    const triggered = transitions.find(
      (t) => t.to === stateId && (!curState || t.from === curState) && Boolean(t.when),
    );
    const autoEnter = transitions.some((t) => t.to === stateId && !t.when);
    let resetClock = false;
    if (hasAutoLeave) {
      this.pinnedLayerStates[layerId] = stateId;
    } else {
      delete this.pinnedLayerStates[layerId];
      if (triggered?.when) {
        this.execute({ cmd: 'preview_cue', cue_id: triggered.when, clock });
      } else if (autoEnter) {
        this.execute({ cmd: 'reset_sim' });
        resetClock = true;
      } else {
        this.execute({
          cmd: 'preview_scene',
          scene_id: `state-${layerId}-${stateId}`,
          transition: { duration_secs: 0.45, curve: 'spring(0)' },
          clock,
        });
      }
    }
    return { resetClock };
  }

  setSlotText(slot: string, text: string): StudioCommandResult {
    this.slotTexts[slot] = text;
    return this.execute({ cmd: 'set_input', slot, value: { kind: 'text', text } });
  }

  setDemoSample(sampleId: string) {
    const sample = sampleId === 'arch' || sampleId === 'flower' ? sampleId : 'portrait';
    this.activeSample = sample;
    if (typeof document !== 'undefined') {
      this.sourceEl = createDemoSourceCanvas(720, 720, sample);
      this.sourceDataUrl = this.sourceEl.toDataURL('image/png');
    }
    this.maskEl = null;
    this.maskDataUrl = null;
  }

  setSlotImage(slot: string, img: HTMLImageElement, dataUrl: string) {
    if (slot === 'mask') {
      this.maskEl = img;
      this.maskDataUrl = dataUrl;
    } else {
      this.activeSample = 'custom';
      this.sourceEl = img;
      this.sourceDataUrl = dataUrl;
      this.maskEl = null;
      this.maskDataUrl = null;
    }
  }

  sweepCandidates(
    count = 4,
    explore = true,
    mode?: RollMode,
  ): StudioCommandResult {
    this.clearCandidateHold();
    const resolvedMode: RollMode = mode ?? (explore ? 'explore15' : 'sweet_only');
    return this.execute({
      cmd: 'generate_candidate_sweep',
      count,
      seed_prefix: `sweep-${this.sweepCounter++}`,
      mode: resolvedMode,
      policy: 'respect_locks',
    });
  }

  previewCandidate(candidateId: string | null) {
    if (!candidateId) {
      this.clearCandidateHold();
      return;
    }
    const lease = this.ensureCandidateHold(candidateId);
    this.previewCandidateId = candidateId;
    this.execute({
      cmd: 'preview_candidate',
      lease_id: lease,
      mode: { mode: 'single', id: candidateId },
    });
  }

  morphCandidates(fromId: string, toId: string, t: number) {
    const lease = this.holdLeaseId ?? this.ensureCandidateHold(fromId);
    this.previewCandidateId = toId;
    this.execute({
      cmd: 'preview_candidate',
      lease_id: lease,
      mode: { mode: 'morph', a: fromId, b: toId, t: Math.max(0, Math.min(1, t)) },
    });
  }

  applyCandidate(candidateId: string, subset?: string[]): StudioCommandResult {
    const before = this.captureCheckpoint();
    this.clearCandidateHold();
    this.ensureBaseSceneEditable();
    const targets =
      subset && subset.length > 0 ? subset.map((param) => ({ node: 'main', param })) : null;
    const res = this.execute({
      cmd: 'apply_mutations',
      mode: 'apply',
      mutations: [{ op: 'apply_candidate', candidate_id: candidateId, subset: targets }],
    });
    if (res.outcome?.outcome === 'applied') this.pushUndoCheckpoint(before);
    return res;
  }

  resetSim() {
    this.clearCandidateHold();
    this.pinnedLayerStates = {};
    this.driverScroll = 0;
    this.activeSceneIndex = 0;
    this.execute({ cmd: 'reset_sim' });
  }

  exportBundle(): BundleExportResult {
    if (!this.studio || this.disposed) {
      return { ok: false, message: 'Studio session is not ready.' };
    }
    return exportStudioBundle(this.studio, {
      sourceDataUrl: this.sourceDataUrl,
      maskDataUrl: this.maskDataUrl,
    });
  }

  toPersistedSlot(meta: {
    id: string;
    title: string;
    x: number;
    y: number;
    width: number;
    height: number;
  }): PersistedSurfaceSnapshot {
    const docJson = this.studio && !this.disposed ? this.studio.getDocumentJson() : '{}';
    const persistSource =
      this.activeSample === 'custom' &&
      this.sourceDataUrl &&
      this.sourceDataUrl.length <= MAX_PERSISTED_DATA_URL_CHARS
        ? this.sourceDataUrl
        : null;
    const persistMask =
      this.maskDataUrl && this.maskDataUrl.length <= MAX_PERSISTED_DATA_URL_CHARS
        ? this.maskDataUrl
        : null;
    return {
      id: meta.id,
      title: meta.title,
      x: Math.round(meta.x),
      y: Math.round(meta.y),
      width: Math.round(meta.width),
      height: Math.round(meta.height),
      studioDocJson: docJson,
      slotTexts: { ...this.slotTexts },
      pinnedLayerStates: { ...this.pinnedLayerStates },
      activeSample: this.activeSample,
      sourceDataUrl: persistSource,
      maskDataUrl: persistMask,
      activeSceneIndex: this.activeSceneIndex,
    };
  }

  hydrateFromPersistedSlot(snap: PersistedSurfaceSnapshot) {
    if (snap.studioDocJson && snap.studioDocJson.trim().startsWith('{')) {
      this.rehydrateStudioFromDoc(snap.studioDocJson, {
        slotTexts: snap.slotTexts ?? {},
        pinnedLayerStates: snap.pinnedLayerStates ?? {},
        activeSceneIndex: snap.activeSceneIndex ?? 0,
      });
    }
    if (snap.activeSample && snap.activeSample !== 'custom') {
      this.setDemoSample(snap.activeSample);
    } else {
      this.activeSample = snap.activeSample || 'portrait';
    }
    if (snap.sourceDataUrl) {
      this.sourceDataUrl = snap.sourceDataUrl;
    }
    if (snap.maskDataUrl) {
      this.maskDataUrl = snap.maskDataUrl;
    }
  }

  /**
   * Full-state session clone: preserves custom variants, locked_params, candidates,
   * slotTexts, pinnedLayerStates, and source/mask assets. Optionally switches the
   * clone to a specific built-in preset or saved variant ID.
   */
  clone(variantOrPresetId?: string | null): RenderWasmSession {
    const curDoc = this.getDocument();
    const next = new RenderWasmSession(this.mod, null);
    if (curDoc) {
      next.rehydrateStudioFromDoc(curDoc, {
        slotTexts: { ...this.slotTexts },
        pinnedLayerStates: { ...this.pinnedLayerStates },
        activeSceneIndex: this.activeSceneIndex,
      });
    }
    if (this.sourceEl && this.sourceDataUrl) {
      next.sourceEl = this.sourceEl;
      next.sourceDataUrl = this.sourceDataUrl;
      next.activeSample = this.activeSample;
    }
    if (this.maskEl && this.maskDataUrl) {
      next.maskEl = this.maskEl;
      next.maskDataUrl = this.maskDataUrl;
    }

    if (variantOrPresetId) {
      const scenes = getNonStateScenes(next.getDocument());
      const sceneIdx = scenes.findIndex((s) => s.id === variantOrPresetId);
      if (sceneIdx >= 0) {
        next.goToScene(sceneIdx, 0, {
          transition_secs: 0,
          cue_clock: { mode: 'paused', secs: 0 },
          ambient_secs: 0,
          since_last_input_secs: 0,
          calm: false,
        });
      } else if (variantOrPresetId in (this.mod.manifest.presets ?? {})) {
        next.applyPreset(variantOrPresetId);
      } else if (curDoc?.candidates?.[variantOrPresetId]) {
        next.applyCandidate(variantOrPresetId);
      }
    }
    next.undoStack = [];
    next.redoStack = [];
    return next;
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    if (this.holdLeaseId) {
      this.execute({ cmd: 'end_hold', lease_id: this.holdLeaseId, commit: 'discard' });
      this.holdLeaseId = null;
    }
    if (this.studio) {
      this.studio.free();
      this.studio = null;
    }
  }
}
