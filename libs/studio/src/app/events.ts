// Single union of all past-tense fact events across Dotwork domains.

import type { WorkspaceEvent } from '../domains/workspace/events.ts';
import type { CatalogEvent } from '../domains/catalog/events.ts';
import type { StageEvent } from '../domains/stage/events.ts';
import type { CanvasEvent } from '../domains/canvas/events.ts';
import type { SelectionEvent } from '../domains/selection/events.ts';
import type { NotesEvent } from '../domains/notes/events.ts';
import type { SourcesEvent } from '../domains/sources/events.ts';
import type { DesignerEvent } from '../domains/designer/events.ts';
import type { StoreEvent } from '../domains/store/events.ts';
import type { ModalsEvent } from '../domains/modals/events.ts';
import type { WindowEvent } from '../domains/window/events.ts';
import type { PipelineEvent } from '../domains/pipeline/events.ts';
import type { BoardEvent } from '../domains/board/events.ts';
import type { ArtworkEvent } from '../domains/artwork/events.ts';
import type { SessionDomainEvent } from '../domains/session/events.ts';

export type DotworkEvent =
  | WorkspaceEvent
  | CatalogEvent
  | StageEvent
  | CanvasEvent
  | SelectionEvent
  | NotesEvent
  | SourcesEvent
  | DesignerEvent
  | StoreEvent
  | ModalsEvent
  | WindowEvent
  | PipelineEvent
  | BoardEvent
  | ArtworkEvent
  | SessionDomainEvent;
