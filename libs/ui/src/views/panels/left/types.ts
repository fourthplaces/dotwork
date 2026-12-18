import type {
  BoardCanvasItem,
  ComponentPreviewProvider,
  DropSource,
  LayerNode,
} from '@dotwork/stage-protocol';
import type {
  LeftFileDeletePolicy,
  LeftFileRefactorPreview,
  LeftPcPageEntry,
  LeftPcSearchSymbol,
} from '../LeftFilesNavigator.tsx';

export type LeftEngineOption = {
  id: string;
  label: string;
};

export type LeftSidebarSectionItem = {
  id: string;
  label: string;
  index?: number;
  active: boolean;
  modified?: boolean;
};

export type LeftSidebarSection = {
  id: string;
  title: string;
  items: LeftSidebarSectionItem[];
  onSelect: (item: LeftSidebarSectionItem) => void;
  onSpawnAsCanvas?: (item: LeftSidebarSectionItem) => void;
};

export type LeftEntityItem = {
  id: string;
  name: string;
  color: string;
  dots?: number;
  indent: number;
  parentId?: string | null;
  hasChildren?: boolean;
  kind?: LayerNode['kind'];
  badge?: string | null;
  bodyShape?: string | null;
  renderMode?: string;
  hidden: boolean;
  selected: boolean;
  focused: boolean;
};

export type LeftAvailableComponent = {
  name: string;
  label: string;
  propCount: number;
  slotCount?: number;
  sourceId?: string;
  file?: string;
  target?: string;
};

export type LeftComponentUsage = {
  file: string;
  inComponent?: string | null;
  line: number;
};

export type LeftComponentDefinition = {
  id: string;
  name: string;
  tagType?: string | null;
  propCount: number;
  slotNames: string[];
  usageCount: number;
  hasScript?: boolean;
  isPublic?: boolean;
  scope?: 'local' | 'global';
  targetId?: string;
  docText?: string;
  file?: string;
  /** Owning Paperclip package name (e.g. `"@mothership/kit"`), omitted for project-local files. */
  packageName?: string;
  /** True when the owning package is read-only (`node_modules`). */
  readOnly?: boolean;
  usedIn?: LeftComponentUsage[];
  layers: LayerNode[];
};

export type LeftLayerTreeActions = {
  availableComponents?: LeftAvailableComponent[];
  activeSceneIndex?: number;
  onCreateComponent?: (name: string, rootTag?: string) => void;
  onConvertToComponent?: (nodeId: string, name: string) => void;
  onDetachInstance?: (instanceId: string) => void;
  onConvertToSlot?: (nodeId: string, name: string) => void;
  onUnwrapSlot?: (slotId: string) => void;
  onAddSlot?: (parentId: string, name: string) => void;
  onInsertIntoSlot?: (
    instanceId: string,
    slotName: string,
    componentName: string,
    componentFile?: string,
  ) => void;
  onInsertComponent?: (
    componentName: string,
    targetParentId?: string,
    componentFile?: string,
  ) => void;
  onInsertElement?: (tag: string, targetParentId?: string) => void;
  onMoveLayerNode?: (
    nodeId: string,
    targetId: string,
    position: 'before' | 'inside' | 'after',
  ) => void;
  onRenameLayerNode?: (nodeId: string, name: string) => void;
  onDuplicateLayerNode?: (nodeId: string) => void;
  onDeleteLayerNode?: (nodeId: string) => void;
  onGoToMainComponent?: (
    componentSourceId: string,
    componentName: string,
    componentFile?: string,
  ) => void;
  onCenterInCanvas?: (nodeId: string) => void;
  onSelectSceneIndex?: (sceneIndex: number) => void;
  onPreviewCanvas?: (sceneIndex: number) => void;
};

export type LeftEntitiesPanelProps = {
  open: boolean;
  width?: number;
  onResize?: (width: number) => void;
  projectTitle: string;
  focusedEntityName: string | null;
  entities: LeftEntityItem[];
  /** Unified AST layers tree (Canvases, Instances, Slots, Inserts, Elements, Text). */
  astLayers?: LayerNode[] | null;
  /** Reusable Component definitions for the Framer-style Components tab & drill-in view. */
  componentDefinitions?: LeftComponentDefinition[];
  /** Controlled active Component Workshop id (driven from Studio's `selection.scopeStack`). */
  activeComponentId?: string | null;
  /** Invoked when exiting Component Workshop isolation from the left sidebar breadcrumb. */
  onExitComponentIsolation?: () => void;
  /** Bounded lease-based live component thumbnail renderer. */
  previewProvider?: ComponentPreviewProvider | null;
  /** Compiled document revision key for invalidating cached component previews. */
  previewRevision?: number;
  /** Active theme/variant environment key (e.g. `light compact`) for reactive previews. */
  previewEnvironmentKey?: string;
  /** Invoked when dragging a component preview card begins/ends (coordinates with canvas drop zones). */
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
  /** Layer IDs collapsed initially (e.g. inactive Canvases, empty-slot Instances). */
  defaultCollapsedIds?: string[];
  /** Optional layer ID targeted by spatial pointing (`session_point` `layer`) so collapsed ancestors auto-expand. */
  revealedLayerId?: string | null;
  /** Optional Figma/Framer/Paperclip AST authoring callbacks. */
  layerActions?: LeftLayerTreeActions;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  onSelectEngine?: (engineId: string) => void;
  /** Engine-exposed navigable sections rendered agnostically above Layers. */
  sections?: LeftSidebarSection[];
  /** Multi-file Paperclip Pages / Files drawer entries & symbols. */
  pcPages?: LeftPcPageEntry[];
  /** Optional compiled Paperclip Metal Files Navigator slot (zero-React `.pc` + `.machine` + `.rail`). */
  filesNavigatorSlot?: unknown;
  activePcPagePath?: string | null;
  pcSearchSymbols?: LeftPcSearchSymbol[];
  focusFilesSearchNonce?: number;
  onSelectPcPage?: (path: string, focusComponent?: string) => void;
  onSelectStyleMixin?: (mixin: { file: string; name: string }) => void;
  onCreatePcPage?: (relPath: string) => void;
  onPreviewRenamePcPage?: (fromFile: string, toFile: string) => Promise<LeftFileRefactorPreview | null>;
  onRenamePcPage?: (fromFile: string, toFile: string) => void | Promise<void>;
  onPreviewDeletePcPage?: (file: string) => Promise<LeftFileRefactorPreview | null>;
  onDeletePcPage?: (file: string, policy: LeftFileDeletePolicy) => void | Promise<void>;
  canvases?: BoardCanvasItem[];
  activeCanvasId?: string | null;
  onAddCanvas?: () => void;
  onDuplicateCanvas?: (id: string) => void;
  onSelectCanvas?: (id: string) => void;
  onRemoveCanvas?: (id: string) => void;
  onToggleCanvasLayer?: (canvasId: string, layerId: string) => void;
  onActivateCanvasLayer?: (canvasId: string, layerId: string) => void;
  onToggleOpen: () => void;
  onOpenQuickFind?: () => void;
  onBackHome?: () => void;
  onExitFocus: () => void;
  onSelectEntity: (id: string, opts?: { additive?: boolean }) => void;
  onDeselectEntity?: () => void;
  onHoverEntity: (id: string | null) => void;
  onToggleFocus: (id: string) => void;
  onToggleVisibility: (id: string) => void;
  onDeleteEntity: (id: string) => void;
};

