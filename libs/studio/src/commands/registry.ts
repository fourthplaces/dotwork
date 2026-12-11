// Portable, context-aware Command & Keymap Registry for Dotwork Studio.
// Single source of truth shared by:
// - In-canvas browser keyboard events (keydown / keyup / blur, including hold-to-isolate keys)
// - Native host OS menus (e.g. Tauri macOS File / Edit / View menus calling `execute(commandId)`)
// - Keyboard Shortcuts cheatsheet & future Command Palette UI
// - Extensible host / plugin commands via `registry.register(...)`

import type { DotworkState } from '../app/state.ts';
import type { DotworkEvent } from '../app/events.ts';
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
  dispatch: (event: DotworkEvent) => void;
  toggleShortcuts?: () => void;
  createComponentFromSelection?: () => boolean | void;
  focusFilesSearch?: () => void;
  focusDirectPrompt?: () => void;
  centerSelectedInCanvas?: () => boolean | void;
  deleteSelectedPcNode?: () => boolean | void;
  duplicateSelectedPcNode?: () => boolean | void;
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
  execute(id: string, ctx: StudioCommandContext): boolean;
  matchKeyEvent(
    e: KeyboardEvent,
    state: DotworkState,
    isTyping: boolean,
  ): StudioCommand | null;
}

export function isWhenContextActive(when: CommandWhen, state: DotworkState): boolean {
  const inWorkspace = state.workspace.screen === 'workspace';
  const inPreview = state.workspace.previewMode;
  switch (when) {
    case 'global':
      return true;
    case 'workspace':
      return inWorkspace;
    case 'canvas':
      return inWorkspace && !inPreview && !state.modals.doodle && !state.modals.newProject;
    case 'selection.entity':
      return (
        inWorkspace &&
        !inPreview &&
        Boolean(state.selection.entityId) &&
        !state.modals.doodle &&
        !state.modals.newProject
      );
    case 'panel.chat':
      return inWorkspace && !inPreview && state.workspace.rightPanelOpen && state.workspace.rightPanelTab === 'chat';
    case 'panel.design':
      return inWorkspace && !inPreview && state.workspace.rightPanelOpen && state.workspace.rightPanelTab === 'design';
  }
}

type ParsedBinding = {
  mod: boolean;
  shift: boolean;
  alt: boolean;
  key: string;
};

function parseBinding(spec: string): ParsedBinding {
  const tokens = spec.split('+').filter((t, idx, arr) => {
    // Handle trailing '+' key such as 'Mod++' or '+'
    if (t === '' && idx === arr.length - 1) return false;
    return true;
  });
  let mod = false;
  let shift = false;
  let alt = false;
  let key = '';
  if (spec.endsWith('++') || spec === '+') {
    key = '+';
    for (const part of spec.slice(0, -1).split('+')) {
      const p = part.trim().toLowerCase();
      if (p === 'mod' || p === 'cmd' || p === 'meta' || p === 'ctrl') mod = true;
      else if (p === 'shift') shift = true;
      else if (p === 'alt' || p === 'option') alt = true;
    }
    return { mod, shift, alt, key };
  }
  for (let i = 0; i < tokens.length; i++) {
    const raw = tokens[i].trim();
    const lower = raw.toLowerCase();
    if (i < tokens.length - 1) {
      if (lower === 'mod' || lower === 'cmd' || lower === 'meta' || lower === 'ctrl') {
        mod = true;
        continue;
      }
      if (lower === 'shift') {
        shift = true;
        continue;
      }
      if (lower === 'alt' || lower === 'option') {
        alt = true;
        continue;
      }
    }
    key = lower;
  }
  return { mod, shift, alt, key };
}

function normalizeEventKey(e: KeyboardEvent): string {
  const k = e.key;
  if (k === ' ') return 'space';
  if (k === 'Equal' || e.code === 'Equal') return e.shiftKey ? '+' : '=';
  if (e.code === 'Minus') return '-';
  if (e.code === 'Digit0') return '0';
  if (e.code === 'Slash') return e.shiftKey ? '?' : '/';
  if (e.code === 'BracketLeft') return '[';
  if (e.code === 'BracketRight') return ']';
  if (e.code === 'Backslash') return '\\';
  if (e.code.startsWith('Key') && e.code.length === 4) {
    return e.code.slice(3).toLowerCase();
  }
  return k.toLowerCase();
}

function bindingMatchesEvent(binding: ParsedBinding, e: KeyboardEvent): boolean {
  const mod = e.metaKey || e.ctrlKey;
  if (binding.mod !== mod) return false;
  if (binding.alt !== e.altKey) return false;

  const evKey = normalizeEventKey(e);
  // Punctuation shortcuts like '?' or '+' inherently require Shift on US keyboards
  const implicitShift = binding.key === '?' || binding.key === '+';
  if (!implicitShift && binding.shift !== e.shiftKey) return false;
  if (implicitShift && binding.shift && !e.shiftKey) return false;

  return evKey === binding.key || e.key.toLowerCase() === binding.key;
}

export function formatShortcutLabel(shortcut: string, isMac = true, hold = false): string {
  const parsed = parseBinding(shortcut);
  const parts: string[] = [];
  if (parsed.mod) parts.push(isMac ? '⌘' : 'Ctrl');
  if (parsed.alt) parts.push(isMac ? '⌥' : 'Alt');
  if (parsed.shift) parts.push(isMac ? '⇧' : 'Shift');
  const keyMap: Record<string, string> = {
    '=': '+',
    '+': '+',
    '-': '−',
    space: 'Space',
    backspace: isMac ? '⌫' : 'Bksp',
    delete: 'Del',
    escape: 'Esc',
    '\\': '\\',
    '[': '[',
    ']': ']',
    '/': '/',
    '?': '?',
  };
  const label = keyMap[parsed.key] ?? parsed.key.toUpperCase();
  parts.push(label);
  const joined = isMac ? parts.join('') : parts.join('+');
  return hold ? `Hold ${joined}` : joined;
}

function whenSpecificity(when: CommandWhen): number {
  switch (when) {
    case 'selection.entity':
      return 4;
    case 'panel.chat':
    case 'panel.design':
      return 3;
    case 'canvas':
      return 2;
    case 'workspace':
      return 1;
    case 'global':
      return 0;
  }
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/canvasZoomStepped', direction: 'in' });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/canvasZoomStepped', direction: 'out' });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/canvasZoomReset' });
        return true;
      },
    },
    {
      id: 'view.toggle_left_panel',
      label: 'Toggle Layers Sidebar',
      category: 'View',
      shortcut: 'Mod+[',
      when: 'workspace',
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/panelToggled', side: 'left' });
        return true;
      },
    },
    {
      id: 'view.toggle_right_panel',
      label: 'Toggle Design / Chat Sidebar',
      category: 'View',
      shortcut: 'Mod+]',
      when: 'workspace',
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/panelToggled', side: 'right' });
        return true;
      },
    },
    {
      id: 'view.toggle_all_panels',
      label: 'Toggle All Panels (Zen View)',
      category: 'View',
      shortcut: 'Mod+\\',
      when: 'workspace',
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/panelsAllToggled' });
        return true;
      },
    },
    {
      id: 'view.toggle_preview',
      label: 'Interactive Preview Mode',
      category: 'View',
      shortcut: 'Mod+P',
      when: 'workspace',
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/previewToggled' });
        return true;
      },
    },
    {
      id: 'view.shortcuts',
      label: 'Keyboard Shortcuts',
      category: 'View',
      shortcut: 'Mod+/',
      aliases: ['?'],
      when: 'workspace',
      run: ({ toggleShortcuts }) => {
        toggleShortcuts?.();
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
      run: ({ state, dispatch }) => {
        const docStrokes = filterDoodleStrokesForDoc(
          state.session.doodleStrokes,
          state.session.activePcPath,
        );
        if (state.session.doodleMode !== 'off' && docStrokes.length > 0) {
          dispatch({ type: 'ui/doodleUndoRequested' });
          return true;
        }
        dispatch({ type: 'ui/historyUndone' });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/historyRedone' });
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
      run: ({ state, dispatch, deleteSelectedPcNode }) => {
        const ids =
          state.selection.entityIds.length > 0
            ? state.selection.entityIds
            : state.selection.entityId
              ? [state.selection.entityId]
              : [];
        if (ids.length === 0) return false;
        if (deleteSelectedPcNode?.() === true) return true;
        for (const id of ids) {
          dispatch({ type: 'ui/entityDeleted', entityId: id });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/selectAllRequested' });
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
      run: ({ state, dispatch }) => {
        if (!state.selection.entityId) return false;
        dispatch({ type: 'ui/entityIsolateStarted' });
        return true;
      },
      release: ({ dispatch }) => {
        dispatch({ type: 'ui/entityIsolateEnded' });
      },
    },
    {
      id: 'layer.toggle_visibility',
      label: 'Show / Hide Selected Layer',
      category: 'Selection & Layers',
      shortcut: 'Shift+H',
      when: 'selection.entity',
      whenLabel: 'Layer selected',
      run: ({ state, dispatch }) => {
        if (!state.selection.entityId) return false;
        dispatch({ type: 'ui/entityVisibilityToggled', entityId: state.selection.entityId });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/escapePressed' });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/commentModeToggled' });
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
      label: 'Search Pages, Components & Tokens',
      category: 'Panels & Tools',
      shortcut: 'Mod+K',
      when: 'workspace',
      run: ({ state, dispatch, focusFilesSearch }) => {
        if (!state.workspace.leftPanelOpen) {
          dispatch({ type: 'ui/panelToggled', side: 'left' });
        }
        focusFilesSearch?.();
        return true;
      },
    },
    {
      id: 'ai.direct_selection',
      label: 'Direct Selection with AI',
      category: 'Panels & Tools',
      shortcut: 'Mod+J',
      when: 'canvas',
      run: ({ focusDirectPrompt }) => {
        focusDirectPrompt?.();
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
      run: ({ state, dispatch }) => {
        if (!state.workspace.rightPanelOpen) {
          dispatch({ type: 'ui/panelToggled', side: 'right' });
        }
        dispatch({ type: 'ui/rightTabSelected', tab: 'design' });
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
      run: ({ state, dispatch }) => {
        if (!state.workspace.rightPanelOpen) {
          dispatch({ type: 'ui/panelToggled', side: 'right' });
        }
        dispatch({ type: 'ui/rightTabSelected', tab: 'properties' });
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
      run: ({ state, dispatch }) => {
        if (!state.workspace.rightPanelOpen) {
          dispatch({ type: 'ui/panelToggled', side: 'right' });
        }
        dispatch({ type: 'ui/rightTabSelected', tab: 'chat' });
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
      run: ({ dispatch }) => {
        dispatch({ type: 'ui/playToggled' });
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

  return {
    register(command) {
      byId.set(command.id, command);
      return () => {
        if (byId.get(command.id) === command) {
          byId.delete(command.id);
        }
      };
    },
    unregister(id) {
      byId.delete(id);
    },
    get(id) {
      return byId.get(id);
    },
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
        displayShortcut: formatShortcutLabel(cmd.shortcut, isMac, cmd.hold),
      }));
    },
    execute(id, ctx) {
      const cmd = byId.get(id);
      if (!cmd) return false;
      if (!isWhenContextActive(cmd.when, ctx.state)) return false;
      return cmd.run(ctx) !== false;
    },
    matchKeyEvent(e, state, isTyping) {
      const candidates: StudioCommand[] = [];
      for (const cmd of byId.values()) {
        if (!isWhenContextActive(cmd.when, state)) continue;
        const bindings = [cmd.shortcut, ...(cmd.aliases ?? [])].map(parseBinding);
        for (const b of bindings) {
          // While typing in an input/textarea, allow Escape and explicit Mod-chord view/shortcuts keys
          // (leaving Mod+Z/C/V/X/A to native text editing!)
          if (isTyping) {
            const allowWhileTyping =
              b.key === 'escape' ||
              (b.mod && (b.key === '=' || b.key === '+' || b.key === '-' || b.key === '0' || b.key === '2' || b.key === 'k' || b.key === '[' || b.key === ']' || b.key === '\\' || b.key === '/'));
            if (!allowWhileTyping) continue;
          }
          if (bindingMatchesEvent(b, e)) {
            candidates.push(cmd);
            break;
          }
        }
      }
      if (candidates.length === 0) return null;
      candidates.sort((a, b) => whenSpecificity(b.when) - whenSpecificity(a.when));
      return candidates[0];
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
  const activeHolds = new Map<string, StudioCommand>();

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

  const onKeyDown = (ev: Event) => {
    const e = ev as KeyboardEvent;
    const typing = isTypingTarget(e.target);
    const ctx = getContext();
    const cmd = registry.matchKeyEvent(e, ctx.state, typing);
    if (!cmd) return;

    if (cmd.hold) {
      if (e.repeat || activeHolds.has(cmd.id)) {
        e.preventDefault();
        return;
      }
      if (cmd.run(ctx) !== false) {
        e.preventDefault();
        activeHolds.set(cmd.id, cmd);
      }
      return;
    }

    if (cmd.run(ctx) !== false) {
      e.preventDefault();
    }
  };

  const onKeyUp = (ev: Event) => {
    if (activeHolds.size === 0) return;
    const e = ev as KeyboardEvent;
    const evKey = normalizeEventKey(e);
    const ctx = getContext();
    for (const [id, cmd] of Array.from(activeHolds.entries())) {
      const bindings = [cmd.shortcut, ...(cmd.aliases ?? [])].map(parseBinding);
      if (bindings.some((b) => b.key === evKey || b.key === e.key.toLowerCase())) {
        activeHolds.delete(id);
        cmd.release?.(ctx);
      }
    }
  };

  const releaseAllHolds = () => {
    if (activeHolds.size === 0) return;
    const ctx = getContext();
    for (const [id, cmd] of Array.from(activeHolds.entries())) {
      activeHolds.delete(id);
      cmd.release?.(ctx);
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
