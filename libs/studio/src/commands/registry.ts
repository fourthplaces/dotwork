// Portable, context-aware Command & Keymap Registry for Dotwork Studio.
// Single source of truth shared by:
// - In-canvas browser keyboard events (keydown / keyup / blur, including hold-to-isolate keys)
// - Native host OS menus (e.g. Tauri macOS File / Edit / View menus calling `execute(commandId)`)
// - Keyboard Shortcuts cheatsheet & future Command Palette UI
// - Extensible host / plugin commands via `registry.register(...)`

import type { DotworkState } from '../app/state.ts';
import type { StudioRuntime } from '../studio/studioRuntime.ts';
import {
  formatShortcutLabelCore,
  transitionKeymapCore,
  type CoreCommandBindingDescriptor,
  type CoreCommandEnv,
  type CoreKeyEventInput,
} from '../app/designerCore.ts';
import { filterDoodleStrokesForDoc } from '../session/types.ts';

export type CommandCategory =
  | 'View'
  | 'Edit'
  | 'Selection & Layers'
  | 'Panels & Tools'
  | 'Playback';

export type CommandWhen =
  | 'global'
  | 'workspace'
  | 'canvas'
  | 'selection.entity'
  | 'panel.chat'
  | 'panel.design';

export type StudioCommandContext = {
  state: DotworkState;
  studio: StudioRuntime;
  handleHistoryEscape?: () => boolean;
  createComponentFromSelection?: () => boolean | void;
  centerSelectedInCanvas?: () => boolean | void;
  deleteSelectedPcNode?: () => boolean | void;
  duplicateSelectedPcNode?: () => boolean | void;
  startCompareBefore?: () => boolean | void;
  endCompareBefore?: () => void;
  toggleCodeExport?: () => boolean | void;
  toggleVariationsGallery?: () => boolean | void;
  /** True when any modal overlay (Variations Gallery, Code & Export Drawer) is open above canvas. */
  isModalOverlayOpen?: () => boolean;
};

export type StudioCommandDescriptor = {
  id: string;
  label: string;
  category: CommandCategory;
  /** Portable binding string: e.g. 'Mod+=', 'Mod+Shift+Z', 'I', 'Shift+H', 'Space', 'Mod+/' */
  shortcut: string;
  aliases?: string[];
  when: CommandWhen;
  /** Human-readable context note shown in the cheatsheet (e.g. 'Layer selected'). */
  whenLabel?: string;
  /** Spring-loaded hold command: runs on keydown and calls `release` on keyup / window blur. */
  hold?: boolean;
};

export type StudioCommand = StudioCommandDescriptor & {
  run: (ctx: StudioCommandContext) => boolean | void;
  release?: (ctx: StudioCommandContext) => void;
};

export type CommandListEntry = StudioCommandDescriptor & {
  activeInContext: boolean;
  displayShortcut: string;
};

export interface CommandRegistry {
  register(command: StudioCommand): () => void;
  unregister(id: string): void;
  get(id: string): StudioCommand | undefined;
  list(state?: DotworkState, isMac?: boolean): CommandListEntry[];
  /** Cached zero-WASM command binding descriptors for hot-path keyboard matching. */
  listCoreDescriptors?(): readonly CoreCommandBindingDescriptor[];
  execute(id: string, ctx: StudioCommandContext): boolean;
  matchKeyEvent(
    e: KeyboardEvent,
    state: DotworkState,
    isTyping: boolean,
  ): StudioCommand | null;
}

export function isWhenContextActive(
  when: CommandWhen,
  state: DotworkState,
  extraModalOpen = false,
): boolean {
  const inWorkspace = state.workspace.screen === 'workspace';
  const inPreview = state.workspace.previewMode;
  switch (when) {
    case 'global':
      return true;
    case 'workspace':
      return inWorkspace;
    case 'canvas':
      return (
        inWorkspace &&
        !inPreview &&
        !extraModalOpen &&
        !state.modals.doodle &&
        !state.modals.newProject &&
        !state.modals.quickFind &&
        !state.modals.shortcuts
      );
    case 'selection.entity':
      return (
        inWorkspace &&
        !inPreview &&
        !extraModalOpen &&
        Boolean(state.selection.entityId) &&
        !state.modals.doodle &&
        !state.modals.newProject &&
        !state.modals.quickFind &&
        !state.modals.shortcuts
      );
    case 'panel.chat':
      return inWorkspace && !inPreview && state.workspace.rightPanelOpen && state.workspace.rightPanelTab === 'chat';
    case 'panel.design':
      return inWorkspace && !inPreview && state.workspace.rightPanelOpen && state.workspace.rightPanelTab === 'design';
  }
}

export function formatShortcutLabel(shortcut: string, isMac = true, hold = false): string {
  return formatShortcutLabelCore(shortcut, isMac, hold);
}

function listPreviewSceneIndices(state: DotworkState): number[] {
  const pcNodes = state.session.pcTree?.nodes;
  if (pcNodes && pcNodes.length > 0) {
    const out: number[] = [];
    const walk = (nodes: typeof pcNodes) => {
      for (const n of nodes) {
        if (typeof n.sceneIndex === 'number' && !out.includes(n.sceneIndex)) {
          out.push(n.sceneIndex);
        }
        if (n.children?.length) walk(n.children);
      }
    };
    walk(pcNodes);
    if (out.length > 0) return out;
  }
  const variants = (state.stage.playtest?.variants ?? []).filter(
    (v) =>
      v.lifecycle !== 'ephemeral' &&
      v.kind !== 'flag' &&
      !v.group &&
      v.lifecycle !== 'saved',
  );
  return variants.map((_v, idx) => idx);
}

function buildCommandEnv(state: DotworkState, extraModalOpen = false): CoreCommandEnv {
  return {
    inWorkspace: state.workspace.screen === 'workspace',
    inPreview: Boolean(state.workspace.previewMode),
    modalDoodle: Boolean(state.modals.doodle),
    modalNewProject: Boolean(
      extraModalOpen || state.modals.newProject || state.modals.quickFind || state.modals.shortcuts,
    ),
    hasSelectedEntity: Boolean(state.selection.entityId),
    rightPanelOpen: Boolean(state.workspace.rightPanelOpen),
    rightPanelTab: state.workspace.rightPanelTab,
  };
}

function toCoreKeyEvent(e: KeyboardEvent, isTyping: boolean): CoreKeyEventInput {
  return {
    key: e.key ?? '',
    code: e.code ?? '',
    metaKey: Boolean(e.metaKey),
    ctrlKey: Boolean(e.ctrlKey),
    altKey: Boolean(e.altKey),
    shiftKey: Boolean(e.shiftKey),
    repeat: Boolean(e.repeat),
    isTyping,
  };
}

function toCoreDescriptors(commands: Iterable<StudioCommand>): CoreCommandBindingDescriptor[] {
  const out: CoreCommandBindingDescriptor[] = [];
  for (const cmd of commands) {
    out.push({
      id: cmd.id,
      shortcut: cmd.shortcut,
      aliases: cmd.aliases ?? [],
      when: cmd.when,
      hold: Boolean(cmd.hold),
    });
  }
  return out;
}

export function createBuiltInStudioCommands(): StudioCommand[] {
  return [
    // View & Zoom
    {
      id: 'view.zoom_in',
      label: 'Zoom In',
      category: 'View',
      shortcut: 'Mod+=',
      aliases: ['Mod++', '+', '='],
      when: 'canvas',
      run: ({ studio }) => {
        studio.actions.stepZoom('in');
        return true;
      },
    },
    {
      id: 'view.zoom_out',
      label: 'Zoom Out',
      category: 'View',
      shortcut: 'Mod+-',
      aliases: ['-'],
      when: 'canvas',
      run: ({ studio }) => {
        studio.actions.stepZoom('out');
        return true;
      },
    },
    {
      id: 'view.zoom_reset',
      label: 'Reset Zoom (100%)',
      category: 'View',
      shortcut: 'Mod+0',
      aliases: ['Shift+0'],
      when: 'canvas',
      run: ({ studio }) => {
        studio.actions.resetZoom();
        return true;
      },
    },
    {
      id: 'view.toggle_left_panel',
      label: 'Toggle Layers Sidebar',
      category: 'View',
      shortcut: 'Mod+[',
      when: 'workspace',
      run: ({ state, studio }) => {
        if (state.workspace.previewMode) return false;
        studio.contexts.studioShell.in.panelToggled({ side: 'left' });
        return true;
      },
    },
    {
      id: 'view.toggle_right_panel',
      label: 'Toggle Design / Chat Sidebar',
      category: 'View',
      shortcut: 'Mod+]',
      when: 'workspace',
      run: ({ state, studio }) => {
        if (state.workspace.previewMode) return false;
        studio.contexts.studioShell.in.panelToggled({ side: 'right' });
        return true;
      },
    },
    {
      id: 'view.toggle_all_panels',
      label: 'Toggle All Panels (Zen View)',
      category: 'View',
      shortcut: 'Mod+\\',
      when: 'workspace',
      run: ({ state, studio }) => {
        if (state.workspace.previewMode) return false;
        studio.contexts.studioShell.in.panelsAllToggled();
        return true;
      },
    },
    {
      id: 'view.compare_before',
      label: 'Hold to Compare Before / After',
      category: 'View',
      shortcut: '\\',
      when: 'canvas',
      whenLabel: 'After an edit',
      hold: true,
      run: ({ startCompareBefore }) => startCompareBefore?.() === true,
      release: ({ endCompareBefore }) => {
        endCompareBefore?.();
      },
    },
    {
      id: 'view.code_export',
      label: 'Code & Export',
      category: 'View',
      shortcut: 'Mod+Shift+E',
      when: 'workspace',
      run: ({ toggleCodeExport }) => toggleCodeExport?.() === true,
    },
    {
      id: 'view.try_variations',
      label: 'Try 3 Directions (Variations)',
      category: 'View',
      shortcut: 'Mod+Shift+V',
      when: 'workspace',
      run: ({ toggleVariationsGallery }) => toggleVariationsGallery?.() === true,
    },
    {
      id: 'view.toggle_preview',
      label: 'Interactive Preview Mode',
      category: 'View',
      shortcut: 'Mod+P',
      when: 'workspace',
      run: ({ studio }) => {
        studio.actions.togglePreview();
        return true;
      },
    },
    {
      id: 'view.shortcuts',
      label: 'Keyboard Shortcuts',
      category: 'View',
      shortcut: '?',
      aliases: ['Shift+?'],
      when: 'workspace',
      run: ({ state, studio }) => {
        if (state.workspace.previewMode) return false;
        studio.contexts.studioShell.in.shortcutsToggled();
        return true;
      },
    },
    {
      id: 'preview.prev_canvas',
      label: 'Previous Preview Canvas',
      category: 'Playback',
      shortcut: 'Mod+ArrowLeft',
      when: 'workspace',
      whenLabel: 'Preview mode',
      run: ({ state, studio }) => {
        if (!state.workspace.previewMode) return false;
        const scenes = listPreviewSceneIndices(state);
        if (scenes.length <= 1) return false;
        const idx = Math.max(0, scenes.indexOf(state.stage.sceneIndex));
        const prev = (idx - 1 + scenes.length) % scenes.length;
        studio.actions.tapScene(scenes[prev]!);
        return true;
      },
    },
    {
      id: 'preview.next_canvas',
      label: 'Next Preview Canvas',
      category: 'Playback',
      shortcut: 'Mod+ArrowRight',
      when: 'workspace',
      whenLabel: 'Preview mode',
      run: ({ state, studio }) => {
        if (!state.workspace.previewMode) return false;
        const scenes = listPreviewSceneIndices(state);
        if (scenes.length <= 1) return false;
        const idx = Math.max(0, scenes.indexOf(state.stage.sceneIndex));
        const next = (idx + 1) % scenes.length;
        studio.actions.tapScene(scenes[next]!);
        return true;
      },
    },
    {
      id: 'view.settings',
      label: 'AI Standards & Settings',
      category: 'View',
      shortcut: 'Mod+,',
      when: 'workspace',
      run: ({ state, studio }) => {
        if (state.workspace.previewMode) return false;
        studio.contexts.studioShell.in.quickFindToggled({ initialQuery: 'AI Standards' });
        return true;
      },
    },

    // Edit & History
    {
      id: 'edit.undo',
      label: 'Undo',
      category: 'Edit',
      shortcut: 'Mod+Z',
      when: 'workspace',
      run: ({ state, studio }) => {
        const docStrokes = filterDoodleStrokesForDoc(
          state.session.doodleStrokes,
          state.session.activePcPath,
        );
        if (state.session.doodleMode !== 'off' && docStrokes.length > 0) {
          studio.actions.undoDoodle();
          return true;
        }
        studio.actions.undo();
        return true;
      },
    },
    {
      id: 'edit.redo',
      label: 'Redo',
      category: 'Edit',
      shortcut: 'Mod+Shift+Z',
      aliases: ['Mod+Y'],
      when: 'workspace',
      run: ({ studio }) => {
        studio.actions.redo();
        return true;
      },
    },
    {
      id: 'edit.delete_selected',
      label: 'Delete Selected Layer',
      category: 'Edit',
      shortcut: 'Backspace',
      aliases: ['Delete'],
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      run: ({ state, studio, deleteSelectedPcNode }) => {
        const ids =
          state.selection.entityIds.length > 0
            ? state.selection.entityIds
            : state.selection.entityId
              ? [state.selection.entityId]
              : [];
        if (ids.length === 0) return false;
        if (deleteSelectedPcNode?.() === true) return true;
        for (const id of ids) {
          studio.actions.deleteEntity(id);
        }
        return true;
      },
    },
    {
      id: 'edit.duplicate_selected',
      label: 'Duplicate Selected Layer',
      category: 'Edit',
      shortcut: 'Mod+D',
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      run: ({ state, duplicateSelectedPcNode }) => {
        if (!state.selection.entityId) return false;
        return duplicateSelectedPcNode?.() === true;
      },
    },

    // Selection & Layers
    {
      id: 'selection.select_all',
      label: 'Select All',
      category: 'Selection & Layers',
      shortcut: 'Mod+A',
      when: 'canvas',
      run: ({ studio }) => {
        studio.actions.selectAll();
        return true;
      },
    },
    {
      id: 'layer.isolate',
      label: 'Isolate Selected Layer',
      category: 'Selection & Layers',
      shortcut: 'I',
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      hold: true,
      run: ({ state, studio }) => {
        if (!state.selection.entityId) return false;
        studio.contexts.selection.in.entityIsolateStarted();
        return true;
      },
      release: ({ studio }) => {
        studio.contexts.selection.in.entityIsolateEnded();
      },
    },
    {
      id: 'layer.toggle_visibility',
      label: 'Show / Hide Selected Layer',
      category: 'Selection & Layers',
      shortcut: 'Shift+H',
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      run: ({ state, studio }) => {
        if (!state.selection.entityId) return false;
        studio.actions.toggleEntityVisibility(state.selection.entityId);
        return true;
      },
    },
    {
      id: 'layer.create_component',
      label: 'Create Component from Selection',
      category: 'Selection & Layers',
      shortcut: 'Mod+Alt+K',
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      run: ({ state, createComponentFromSelection }) => {
        if (!state.selection.entityId || !createComponentFromSelection) return false;
        return createComponentFromSelection() !== false;
      },
    },
    {
      id: 'layer.deselect',
      label: 'Deselect / Exit Mode',
      category: 'Selection & Layers',
      shortcut: 'Escape',
      when: 'workspace',
      run: ({ studio, handleHistoryEscape }) => {
        if (handleHistoryEscape?.()) return true;
        studio.actions.escapePressed();
        return true;
      },
    },

    // Panels & Tools
    {
      id: 'tool.comment',
      label: 'Pin Comment on Canvas',
      category: 'Panels & Tools',
      shortcut: 'C',
      when: 'canvas',
      run: ({ studio }) => {
        studio.actions.toggleCommentMode();
        return true;
      },
    },
    {
      id: 'view.center_selection',
      label: 'Center Selected in Canvas',
      category: 'View',
      shortcut: 'Mod+2',
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      run: ({ centerSelectedInCanvas }) => centerSelectedInCanvas?.() !== false,
    },
    {
      id: 'panel.search_pages',
      label: 'Quick Find (Components, Files, Tokens & AI)',
      category: 'Panels & Tools',
      shortcut: 'Mod+K',
      aliases: ['Mod+/'],
      when: 'workspace',
      run: ({ studio }) => {
        studio.contexts.studioShell.in.quickFindToggled({ initialQuery: null });
        return true;
      },
    },
    {
      id: 'ai.direct_selection',
      label: 'Direct Selection with AI',
      category: 'Panels & Tools',
      shortcut: 'Mod+J',
      when: 'canvas',
      run: ({ studio }) => {
        studio.contexts.studioShell.in.focusDirectPromptRequested();
        return true;
      },
    },
    {
      id: 'panel.design',
      label: 'Focus Design Tab',
      category: 'Panels & Tools',
      shortcut: 'Alt+1',
      aliases: ['D'],
      when: 'canvas',
      run: ({ state, studio }) => {
        studio.group.batch(() => {
          if (!state.workspace.rightPanelOpen) {
            studio.contexts.studioShell.in.panelToggled({ side: 'right' });
          }
          studio.contexts.studioShell.in.rightTabSelected({ tab: 'design' });
        });
        return true;
      },
    },
    {
      id: 'panel.properties',
      label: 'Focus Properties Tab',
      category: 'Panels & Tools',
      shortcut: 'Alt+2',
      aliases: ['P'],
      when: 'canvas',
      run: ({ state, studio }) => {
        studio.group.batch(() => {
          if (!state.workspace.rightPanelOpen) {
            studio.contexts.studioShell.in.panelToggled({ side: 'right' });
          }
          studio.contexts.studioShell.in.rightTabSelected({ tab: 'properties' });
        });
        return true;
      },
    },
    {
      id: 'panel.chat',
      label: 'Focus Chat Tab',
      category: 'Panels & Tools',
      shortcut: 'Alt+3',
      aliases: ['T'],
      when: 'canvas',
      run: ({ state, studio }) => {
        studio.group.batch(() => {
          if (!state.workspace.rightPanelOpen) {
            studio.contexts.studioShell.in.panelToggled({ side: 'right' });
          }
          studio.contexts.studioShell.in.rightTabSelected({ tab: 'chat' });
        });
        return true;
      },
    },

    // Playback
    {
      id: 'playback.toggle',
      label: 'Play / Pause Motion',
      category: 'Playback',
      shortcut: 'Space',
      when: 'canvas',
      run: ({ studio }) => {
        studio.contexts.stage.in.playToggled();
        return true;
      },
    },
  ];
}

export function createStudioCommandRegistry(
  initialCommands: StudioCommand[] = createBuiltInStudioCommands(),
): CommandRegistry {
  const byId = new Map<string, StudioCommand>();
  for (const cmd of initialCommands) {
    byId.set(cmd.id, cmd);
  }

  let cachedDescriptors: CoreCommandBindingDescriptor[] | null = null;
  const shortcutLabelCache = new Map<string, string>();
  const getCachedShortcutLabel = (shortcut: string, isMac: boolean, hold: boolean): string => {
    const key = `${isMac ? '1' : '0'}:${hold ? '1' : '0'}:${shortcut}`;
    let cached = shortcutLabelCache.get(key);
    if (cached === undefined) {
      cached = formatShortcutLabel(shortcut, isMac, hold);
      shortcutLabelCache.set(key, cached);
    }
    return cached;
  };
  const getCoreDescriptors = (): readonly CoreCommandBindingDescriptor[] => {
    if (!cachedDescriptors) {
      cachedDescriptors = toCoreDescriptors(byId.values());
    }
    return cachedDescriptors;
  };

  return {
    register(command) {
      byId.set(command.id, command);
      cachedDescriptors = null;
      return () => {
        if (byId.get(command.id) === command) {
          byId.delete(command.id);
          cachedDescriptors = null;
        }
      };
    },
    unregister(id) {
      if (byId.delete(id)) {
        cachedDescriptors = null;
      }
    },
    get(id) {
      return byId.get(id);
    },
    listCoreDescriptors: getCoreDescriptors,
    list(state, isMac = true) {
      return [...byId.values()].map((cmd) => ({
        id: cmd.id,
        label: cmd.label,
        category: cmd.category,
        shortcut: cmd.shortcut,
        aliases: cmd.aliases,
        when: cmd.when,
        whenLabel: cmd.whenLabel,
        hold: cmd.hold,
        activeInContext: state ? isWhenContextActive(cmd.when, state) : true,
        displayShortcut: getCachedShortcutLabel(cmd.shortcut, isMac, Boolean(cmd.hold)),
      }));
    },
    execute(id, ctx) {
      const cmd = byId.get(id);
      if (!cmd) return false;
      if (!isWhenContextActive(cmd.when, ctx.state, Boolean(ctx.isModalOverlayOpen?.()))) {
        return false;
      }
      return cmd.run(ctx) !== false;
    },
    matchKeyEvent(e, state, isTyping) {
      if (isTyping && !e.metaKey && !e.ctrlKey && e.key !== 'Escape') {
        return null;
      }
      const res = transitionKeymapCore(
        [],
        getCoreDescriptors(),
        buildCommandEnv(state),
        { type: 'keyDown', event: toCoreKeyEvent(e, isTyping) },
      );
      if (
        res.decision.kind === 'execute' ||
        res.decision.kind === 'holdBegin' ||
        res.decision.kind === 'holdRepeatConsumed'
      ) {
        return byId.get(res.decision.commandId) ?? null;
      }
      return null;
    },
  };
}

/**
 * Bind a `CommandRegistry` to browser `keydown` / `keyup` / `blur` events with full support
 * for context-aware routing and spring-loaded hold commands (like Hold `I` to isolate).
 */
export function bindStudioKeymap(
  registry: CommandRegistry,
  getContext: () => StudioCommandContext,
  target: Window | Document = typeof window !== 'undefined' ? window : (globalThis as unknown as Window),
): () => void {
  let activeHoldIds: string[] = [];

  const NON_TEXT_INPUT_TYPES = new Set([
    'range',
    'checkbox',
    'radio',
    'color',
    'button',
    'submit',
    'reset',
    'file',
    'image',
    'hidden',
  ]);

  const isTypingTarget = (el: EventTarget | null): boolean => {
    const node = el as HTMLElement | null;
    if (!node) return false;
    const tag = node.tagName ?? '';
    if (tag === 'INPUT') {
      const inputType = ((node as HTMLInputElement).type || 'text').toLowerCase();
      return !NON_TEXT_INPUT_TYPES.has(inputType);
    }
    return tag === 'TEXTAREA' || tag === 'SELECT' || Boolean(node.isContentEditable);
  };

  const currentDescriptors = (): readonly CoreCommandBindingDescriptor[] =>
    registry.listCoreDescriptors
      ? registry.listCoreDescriptors()
      : registry.list().map((c) => ({
          id: c.id,
          shortcut: c.shortcut,
          aliases: c.aliases ?? [],
          when: c.when,
          hold: Boolean(c.hold),
        }));

  const onKeyDown = (ev: Event) => {
    const e = ev as KeyboardEvent;
    const typing = isTypingTarget(e.target);
    // Rust keymap core only allows Escape and Mod+<key> while typing in text inputs;
    // skip JSON serialization + WASM roundtrip on ordinary typing keystrokes.
    if (typing && !e.metaKey && !e.ctrlKey && e.key !== 'Escape' && activeHoldIds.length === 0) {
      return;
    }
    const ctx = getContext();
    const res = transitionKeymapCore(
      activeHoldIds,
      currentDescriptors(),
      buildCommandEnv(ctx.state, Boolean(ctx.isModalOverlayOpen?.())),
      { type: 'keyDown', event: toCoreKeyEvent(e, typing) },
    );
    switch (res.decision.kind) {
      case 'holdRepeatConsumed':
        e.preventDefault();
        return;
      case 'holdBegin': {
        const cmd = registry.get(res.decision.commandId);
        if (cmd && cmd.run(ctx) !== false) {
          e.preventDefault();
          activeHoldIds = res.activeHolds;
        }
        return;
      }
      case 'execute': {
        const cmd = registry.get(res.decision.commandId);
        if (cmd && cmd.run(ctx) !== false) {
          e.preventDefault();
        }
        return;
      }
      default:
        // Never allow Cmd/Ctrl + =/+/-/0 to trigger browser-level page zoom inside Studio
        // (even in Preview Mode or when a modal is open, which corrupts DPR and HUD scale).
        if (
          !typing &&
          (e.metaKey || e.ctrlKey) &&
          !e.altKey &&
          (e.key === '=' || e.key === '+' || e.key === '-' || e.key === '_' || e.key === '0')
        ) {
          e.preventDefault();
        }
        return;
    }
  };

  const onKeyUp = (ev: Event) => {
    if (activeHoldIds.length === 0) return;
    const e = ev as KeyboardEvent;
    const ctx = getContext();
    const res = transitionKeymapCore(
      activeHoldIds,
      currentDescriptors(),
      buildCommandEnv(ctx.state),
      { type: 'keyUp', event: toCoreKeyEvent(e, false) },
    );
    activeHoldIds = res.activeHolds;
    if (res.decision.kind === 'holdRelease') {
      for (const id of res.decision.commandIds) {
        registry.get(id)?.release?.(ctx);
      }
    }
  };

  const releaseAllHolds = () => {
    if (activeHoldIds.length === 0) return;
    const ctx = getContext();
    const res = transitionKeymapCore(
      activeHoldIds,
      currentDescriptors(),
      buildCommandEnv(ctx.state),
      { type: 'windowBlur' },
    );
    activeHoldIds = res.activeHolds;
    if (res.decision.kind === 'holdRelease') {
      for (const id of res.decision.commandIds) {
        registry.get(id)?.release?.(ctx);
      }
    }
  };

  target.addEventListener('keydown', onKeyDown);
  target.addEventListener('keyup', onKeyUp);
  if (typeof window !== 'undefined') {
    window.addEventListener('blur', releaseAllHolds);
  }
  return () => {
    releaseAllHolds();
    target.removeEventListener('keydown', onKeyDown);
    target.removeEventListener('keyup', onKeyUp);
    if (typeof window !== 'undefined') {
      window.removeEventListener('blur', releaseAllHolds);
    }
  };
}
