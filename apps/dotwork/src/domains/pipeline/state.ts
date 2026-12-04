// Pipeline domain state: Doodle -> Study -> Layers -> Canvas stage navigation,
// active layer provider status, per-layer Plane/Particles overrides, and Studio Playbook entries.

export type PipelineStage = 'doodle' | 'study' | 'layers' | 'canvas';

export type LayerProviderStatus = {
  activeProvider: string;
  hasFal: boolean;
  hasReplicate: boolean;
  hasCoreML: boolean;
  coremlDepthModel: string | null;
  pipelineVersion: string;
};

export type PlaybookEntry = {
  id: string;
  createdAt?: string;
  projectTitle?: string;
  layerId?: string;
  layerLabel: string;
  role: string;
  renderMode: 'plane' | 'particles' | 'primitive';
  depth: number;
  zRelief?: number;
  stroke?: number;
  brush?: number;
  drift?: [number, number] | null;
  flows?: Array<Record<string, unknown>>;
  swing?: Record<string, unknown> | null;
  body?: Record<string, unknown> | null;
  hasAccents?: boolean;
  note?: string;
};

export type LayeredManifestLayer = {
  id: string;
  label: string;
  role: string;
  renderMode?: 'plane' | 'particles' | 'primitive';
  url: string;
  bbox?: [number, number, number, number];
  depth: number;
  zRelief?: number;
  dots?: number;
  brush?: number;
  stroke?: number;
  drift?: [number, number] | null;
  swing?: Record<string, unknown> | null;
  body?: Record<string, unknown> | null;
  flows?: Array<Record<string, unknown>>;
  accents?: Array<Record<string, unknown>>;
  notes?: string;
};

export type LayeredManifest = {
  ok?: boolean;
  version?: string;
  cacheKey?: string;
  provider?: string;
  sourceUrl?: string;
  depthUrl?: string | null;
  previewUrl?: string | null;
  parallax?: number;
  layers?: LayeredManifestLayer[];
};

export type PipelineState = {
  activeStage: PipelineStage;
  providerStatus: LayerProviderStatus | null;
  playbookEntries: PlaybookEntry[];
  /** Per-project/branch overrides mapping layerId -> 'plane' | 'particles'. */
  layerModesByKey: Record<string, Record<string, 'plane' | 'particles'>>;
  /** Incrementing nonce to force reload after rechoreograph. */
  reloadNonce: number;
  savingLayerId: string | null;
  rechoreographing: boolean;
};

export const initialPipelineState: PipelineState = {
  activeStage: 'canvas',
  providerStatus: null,
  playbookEntries: [],
  layerModesByKey: {},
  reloadNonce: 0,
  savingLayerId: null,
  rechoreographing: false,
};
