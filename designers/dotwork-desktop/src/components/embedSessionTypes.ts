import type { RenderEnginePlugin } from '@dotwork/stage-protocol';
import type { StudioSessionSnapshot } from '@dotwork/studio';

export interface EmbedSessionListItem {
  id: string;
  sessionId?: string;
  title?: string;
  engine?: string | null;
  sourcePath?: string | null;
}

export interface EmbedResolvedSession {
  sessionId: string;
  endpoint: string;
  snapshot: StudioSessionSnapshot;
  sourcePath: string;
  customPlugins: RenderEnginePlugin[];
}
