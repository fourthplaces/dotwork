// Canonical platform-agnostic Spatial Attention types (mirrored 1:1 with Rust `channel.rs`
// and future Swift `Codable` clients — zero browser-only assumptions).

import type { Box } from '@dotwork/stage-protocol';

export type TargetRef =
  | {
      kind: 'node';
      file?: string | null;
      id: string;
      instance?: number | null;
    }
  | {
      kind: 'region';
      file?: string | null;
      /** `[x, y]` pinpoint or `[x, y, width, height]` box. */
      rect: number[];
      /** `'norm'` (0..1 stage space, default) or `'world'` (canvas px). */
      space?: 'norm' | 'world' | null;
    }
  | {
      kind: 'layer';
      file?: string | null;
      id: string;
    }
  | {
      kind: 'control';
      id: string;
      file?: string | null;
      nodeId?: string | null;
    }
  | {
      kind: 'file';
      file: string;
    };

export type PreviewFrame = {
  scene?: string | null;
  variant?: string | null;
  cue?: string | null;
  t?: number | null;
};

export type AttentionStop = {
  target: TargetRef;
  caption?: string | null;
  preview?: PreviewFrame | null;
  select?: boolean | null;
};

export type PointerIntent = 'ambient' | 'show';

export type PresencePointer = {
  id: string;
  stops: AttentionStop[];
  intent: PointerIntent;
  targetPrincipalId?: string | null;
  targetSessionId?: string | null;
  atMs: number;
  expiresAtMs: number;
};

export type FollowModeState =
  | { kind: 'off' }
  | {
      kind: 'auto';
      paused: boolean;
      activePeerId: string | null;
      speakerLockedUntilMs: number;
    }
  | {
      kind: 'peer';
      peerId: string;
      paused: boolean;
    };

export type ActiveBeaconState = {
  id: string;
  authorId: string;
  authorName: string;
  authorColor: string;
  stop: AttentionStop;
  /** Multi-stop tour state (if stops.length > 1). */
  stops: AttentionStop[];
  stopIndex: number;
  /** Cmd-Tab / `scenePhase` rule (`E10`): stays `'armed_unseen'` while window is blurred/hidden. */
  visibilityPhase: 'armed_unseen' | 'visible';
  seenAtMs: number | null;
  ttlMs: number;
  /** Resolved stage geometry (if canvas target). */
  box: Box | null;
  point: [number, number] | null;
  document: string | null;
  label: string;
  hiddenGhost: boolean;
  instanceIndex: number;
  instanceCount: number;
};

export type OffscreenNudge = {
  id: string;
  peerId: string;
  authorName: string;
  authorColor: string;
  stop: AttentionStop;
  stops: AttentionStop[];
  reason: 'auto_follow_off' | 'user_busy' | 'cross_file';
  createdAtMs: number;
};

export type ViewRestoreSnapshot = {
  id: string;
  label: string;
  activePcPath: string | null;
  transform: { x: number; y: number; z: number };
  selectedEntityId: string | null;
  leftPanelOpen: boolean;
  rightPanelOpen: boolean;
  rightPanelTab: 'design' | 'properties' | 'chat';
  previewPlayback?: {
    playing: boolean;
    sceneIndex: number;
    timeSeconds?: number | null;
    docVariants?: string[];
    activeCueId?: string | null;
  } | null;
};

export interface SurfaceAttentionHostCallbacks {
  onWindowSeen: () => void;
  onPointerDown: () => void;
  onPointerUp: () => void;
  onWheel: () => void;
  onUrlNavigation: (url: string) => boolean;
  onHashChange: (rawHash: string) => void;
  onTabHandoffHash: (rawHash: string) => void;
  onBackShortcut: () => boolean;
  onTourStepShortcut: (delta: -1 | 1) => boolean;
}

export interface SurfaceAttentionAdapter {
  prefersReducedMotion(): boolean;
  isWindowVisibleAndFocused(): boolean;
  isTextInputFocused(): boolean;
  pulseControlRow(candidateIds: readonly string[], accentColor: string): void;
  pulseLayerRow(layerId: string, accentColor: string): void;
  animateTransform(
    from: { x: number; y: number; z: number },
    to: { x: number; y: number; z: number },
    durationMs: number,
    onFrame: (transform: { x: number; y: number; z: number }) => void,
  ): () => void;
  mount(callbacks: SurfaceAttentionHostCallbacks): () => void;
}
