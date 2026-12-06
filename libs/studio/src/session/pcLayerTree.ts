import type { LayerNode, VariantItem } from '@dotwork/stage-protocol';
import type { LeftEntityItem } from '@dotwork/ui';
import type { PcGraphInterface, PcLayerNode, PcLayerTree } from './types.ts';

export type AvailableComponentOption = {
  name: string;
  label: string;
  propCount: number;
  sourceId?: string;
  isPublic?: boolean;
};

export type FlattenPcTreeOptions = {
  entities: LeftEntityItem[];
  selectedEntityId: string | null;
  focusedEntityId: string | null;
  activeSceneIndex: number;
};

function findMatchingEntity(
  node: PcLayerNode,
  byId: Map<string, LeftEntityItem>,
  byNameLower: Map<string, LeftEntityItem>,
): LeftEntityItem | null {
  return (
    byId.get(node.virtId) ??
    byId.get(node.sourceId) ??
    byNameLower.get(node.label.toLowerCase()) ??
    null
  );
}

/**
 * Project a server-streamed `PcLayerTree` into a flat, indented `LayerNode[]` list for
 * `LeftEntitiesPanel`, overlaying live runtime entity color, visibility, selection, and
 * active-scene indicators onto the unified AST explorer.
 */
export function flattenPcLayerTree(
  tree: PcLayerTree,
  options: FlattenPcTreeOptions,
): LayerNode[] {
  const byId = new Map<string, LeftEntityItem>();
  const byNameLower = new Map<string, LeftEntityItem>();
  for (const ent of options.entities) {
    byId.set(ent.id, ent);
    byNameLower.set(ent.name.toLowerCase(), ent);
  }

  const out: LayerNode[] = [];

  const visit = (nodes: PcLayerNode[], indent: number, parentId: string | null) => {
    for (const node of nodes) {
      const children = node.children ?? [];
      const matched =
        node.kind === 'element' || node.kind === 'instance'
          ? findMatchingEntity(node, byId, byNameLower)
          : null;

      const isActiveScene =
        node.kind === 'scene' &&
        typeof node.sceneIndex === 'number' &&
        node.sceneIndex === options.activeSceneIndex;

      const isSelected = Boolean(
        (options.selectedEntityId &&
          (options.selectedEntityId === node.virtId ||
            options.selectedEntityId === node.sourceId ||
            (matched && options.selectedEntityId === matched.id))) ||
          matched?.selected,
      );

      const isFocused = Boolean(
        (options.focusedEntityId &&
          (options.focusedEntityId === node.virtId ||
            options.focusedEntityId === node.sourceId ||
            (matched && options.focusedEntityId === matched.id))) ||
          matched?.focused,
      );

      const id = matched ? matched.id : node.virtId;

      out.push({
        id,
        virtId: node.virtId,
        sourceId: node.sourceId,
        parentId,
        name: node.label,
        kind: node.kind,
        tagType: node.tagType ?? null,
        badge: isActiveScene
          ? 'Active'
          : node.kind === 'insert' && children.length === 0
            ? 'Empty'
            : null,
        sceneIndex: node.sceneIndex ?? null,
        componentRef: node.componentRef ?? null,
        componentSourceId: node.componentSourceId ?? null,
        instanceId: node.instanceId ?? null,
        slotName: node.slotName ?? null,
        inComponent: Boolean(node.inComponent),
        hasScript: Boolean(node.hasScript),
        isPublic: Boolean(node.isPublic),
        color: matched?.color ?? null,
        indent,
        hasChildren: children.length > 0,
        hidden: matched?.hidden ?? false,
        selected: isSelected,
        focused: isFocused,
        toggleable: Boolean(matched),
        focusable: Boolean(matched),
        deletable: node.kind !== 'insert',
      });

      if (children.length > 0) {
        visit(children, indent + 1, id);
      }
    }
  };

  visit(tree.nodes, 0, null);
  return out;
}

/**
 * For non-`.pc` engines (or offline mode) exposing multiple scenes, project each scene directly
 * as a top-level `scene` layer inside the unified Layers tree — never as a separate Scenes box
 * or inside the right Style panel.
 */
export function buildFallbackSceneLayers(
  entities: LeftEntityItem[],
  scenes: VariantItem[],
  activeSceneIndex: number,
): LayerNode[] | null {
  if (scenes.length <= 1) return null;
  const out: LayerNode[] = [];
  scenes.forEach((scene, index) => {
    const isActive = Boolean(scene.active) || index === activeSceneIndex;
    const sceneLayerId = `scene:${scene.id}`;
    out.push({
      id: sceneLayerId,
      parentId: null,
      name: scene.label,
      kind: 'scene',
      tagType: 'Scene',
      badge: isActive ? 'Active' : null,
      sceneIndex: index,
      indent: 0,
      hasChildren: isActive && entities.length > 0,
      hidden: false,
      selected: false,
      focused: false,
      toggleable: false,
      focusable: false,
      deletable: false,
    });
    if (isActive) {
      for (const e of entities) {
        out.push({
          id: e.id,
          parentId: e.parentId ?? sceneLayerId,
          name: e.name,
          kind: e.kind ?? (e.renderMode === 'plane' ? 'plane' : 'entity'),
          badge: e.badge ?? (e.renderMode === 'plane' ? 'Plane' : null),
          color: e.color,
          indent: (e.indent ?? 0) + 1,
          hasChildren: e.hasChildren,
          hidden: e.hidden,
          selected: e.selected,
          focused: e.focused,
          toggleable: true,
          focusable: true,
          deletable: true,
        });
      }
    }
  });
  return out;
}

/** Returns true if `candidateDescendantId` equals `ancestorId` or has `ancestorId` in its parent chain. */
export function isDescendantLayer(
  layers: ReadonlyArray<Pick<LayerNode, 'id' | 'parentId'>>,
  candidateDescendantId: string,
  ancestorId: string,
): boolean {
  if (candidateDescendantId === ancestorId) return true;
  const byId = new Map<string, string | null>();
  for (const l of layers) {
    byId.set(l.id, l.parentId ?? null);
  }
  let cur: string | null = byId.get(candidateDescendantId) ?? null;
  const seen = new Set<string>();
  while (cur && !seen.has(cur)) {
    if (cur === ancestorId) return true;
    seen.add(cur);
    cur = byId.get(cur) ?? null;
  }
  return false;
}

/** Collect reusable Paperclip components from the live AST tree and inferred interface. */
export function listAvailableComponents(
  tree: PcLayerTree | null,
  pcInterface: PcGraphInterface | null,
): AvailableComponentOption[] {
  const byName = new Map<string, AvailableComponentOption>();

  for (const comp of pcInterface?.components ?? []) {
    if (comp.rootTag === 'Book' || comp.rootTag === 'Skin') continue;
    byName.set(comp.name, {
      name: comp.name,
      label: comp.label ?? comp.name,
      propCount: comp.props?.length ?? 0,
      sourceId: comp.rootSourceId ?? undefined,
      isPublic: comp.isPublic,
    });
  }

  for (const node of tree?.nodes ?? []) {
    if (node.kind !== 'component') continue;
    if (node.tagType === 'Book' || node.tagType === 'Skin') continue;
    const existing = byName.get(node.label);
    if (existing) {
      existing.sourceId = existing.sourceId ?? node.sourceId;
      existing.isPublic = existing.isPublic ?? node.isPublic;
    } else {
      byName.set(node.label, {
        name: node.label,
        label: node.label,
        propCount: 0,
        sourceId: node.sourceId,
        isPublic: node.isPublic,
      });
    }
  }

  return [...byName.values()].sort((a, b) => {
    if (Boolean(a.isPublic) !== Boolean(b.isPublic)) return a.isPublic ? -1 : 1;
    return a.label.localeCompare(b.label);
  });
}
