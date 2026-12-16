import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  createStudioCommandRegistry,
  formatShortcutLabel,
  isWhenContextActive,
} from '../src/commands/registry.ts';
import { initialState } from '../src/app/state.ts';
import { createStudioRuntime, type StudioRuntime } from '../src/studio/studioRuntime.ts';

function fakeKeyEvent(init: {
  key: string;
  code?: string;
  metaKey?: boolean;
  ctrlKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
}): KeyboardEvent {
  return {
    key: init.key,
    code: init.code ?? '',
    metaKey: Boolean(init.metaKey),
    ctrlKey: Boolean(init.ctrlKey),
    shiftKey: Boolean(init.shiftKey),
    altKey: Boolean(init.altKey),
  } as unknown as KeyboardEvent;
}

describe('Studio CommandRegistry & Context-Aware Keymap', () => {
  it('activates selection.entity shortcuts only when a layer is selected', () => {
    const reg = createStudioCommandRegistry();
    const baseWorkspace = {
      ...initialState,
      workspace: { ...initialState.workspace, screen: 'workspace' as const },
    };
    const withSelection = {
      ...baseWorkspace,
      selection: { ...baseWorkspace.selection, entityId: 'clouds' },
    };

    assert.equal(isWhenContextActive('selection.entity', baseWorkspace), false);
    assert.equal(isWhenContextActive('selection.entity', withSelection), true);

    // Pressing 'I' with no selection does NOT trigger isolate
    const noHit = reg.matchKeyEvent(fakeKeyEvent({ key: 'i', code: 'KeyI' }), baseWorkspace, false);
    assert.equal(noHit, null);

    // Pressing 'I' with a layer selected matches spring-loaded Hold I isolate command
    const hit = reg.matchKeyEvent(fakeKeyEvent({ key: 'i', code: 'KeyI' }), withSelection, false);
    assert.ok(hit);
    assert.equal(hit.id, 'layer.isolate');
    assert.equal(hit.hold, true);

    const studio = createStudioRuntime({ autoStartHostEffects: false });
    studio.actions.selectEntity('clouds');
    const calls: string[] = [];
    const instrumentedStudio: StudioRuntime = {
      ...studio,
      contexts: {
        ...studio.contexts,
        selection: {
          ...studio.contexts.selection,
          in: {
            ...studio.contexts.selection.in,
            entityIsolateStarted: () => {
              calls.push('entityIsolateStarted');
              studio.contexts.selection.in.entityIsolateStarted();
            },
            entityIsolateEnded: () => {
              calls.push('entityIsolateEnded');
              studio.contexts.selection.in.entityIsolateEnded();
            },
          },
        },
      },
    };
    hit.run({ state: withSelection, studio: instrumentedStudio });
    assert.equal(studio.getState().selection.focusedEntityId, 'clouds');
    hit.release?.({ state: withSelection, studio: instrumentedStudio });
    assert.equal(studio.getState().selection.focusedEntityId, null);
    assert.deepEqual(calls, ['entityIsolateStarted', 'entityIsolateEnded']);
    studio.dispose();
  });

  it('routes zoom, panel, and undo commands cleanly and respects typing inputs', () => {
    const reg = createStudioCommandRegistry();
    const ws = {
      ...initialState,
      workspace: { ...initialState.workspace, screen: 'workspace' as const },
    };

    const zoomIn = reg.matchKeyEvent(fakeKeyEvent({ key: '=', code: 'Equal', metaKey: true }), ws, false);
    assert.equal(zoomIn?.id, 'view.zoom_in');

    // macOS Shift+Cmd+= (`Cmd++`) and bare `=` / `+` must also zoom in cleanly
    assert.equal(
      reg.matchKeyEvent(fakeKeyEvent({ key: '+', code: 'Equal', metaKey: true, shiftKey: true }), ws, false)?.id,
      'view.zoom_in',
    );
    assert.equal(
      reg.matchKeyEvent(fakeKeyEvent({ key: '=', code: 'Equal' }), ws, false)?.id,
      'view.zoom_in',
    );
    assert.equal(
      reg.matchKeyEvent(fakeKeyEvent({ key: '+', code: 'Equal', shiftKey: true }), ws, false)?.id,
      'view.zoom_in',
    );

    const zoomOut = reg.matchKeyEvent(fakeKeyEvent({ key: '-', code: 'Minus', metaKey: true }), ws, false);
    assert.equal(zoomOut?.id, 'view.zoom_out');

    const zoomReset = reg.matchKeyEvent(fakeKeyEvent({ key: '0', code: 'Digit0', metaKey: true }), ws, false);
    assert.equal(zoomReset?.id, 'view.zoom_reset');

    // While typing in an input, plain letter keys & Mod+Z must NOT be stolen from text editing
    assert.equal(reg.matchKeyEvent(fakeKeyEvent({ key: 'c', code: 'KeyC' }), ws, true), null);
    assert.equal(reg.matchKeyEvent(fakeKeyEvent({ key: 'z', code: 'KeyZ', metaKey: true }), ws, true), null);
    // While typing, Mod+= (Zoom In) and Escape still work cleanly
    assert.equal(reg.matchKeyEvent(fakeKeyEvent({ key: '=', code: 'Equal', metaKey: true }), ws, true)?.id, 'view.zoom_in');
    assert.equal(reg.matchKeyEvent(fakeKeyEvent({ key: 'Escape', code: 'Escape' }), ws, true)?.id, 'layer.deselect');
  });

  it('formats platform shortcut labels cleanly including Hold prefix', () => {
    assert.equal(formatShortcutLabel('Mod+=', true, false), '⌘+');
    assert.equal(formatShortcutLabel('Mod+Shift+Z', true, false), '⌘⇧Z');
    assert.equal(formatShortcutLabel('I', true, true), 'Hold I');
    assert.equal(formatShortcutLabel('Mod+-', false, false), 'Ctrl+−');
  });

  it('triggers edit.duplicate_selected on Mod+D only when a layer is selected', () => {
    const reg = createStudioCommandRegistry();
    const ws = {
      ...initialState,
      workspace: { ...initialState.workspace, screen: 'workspace' as const },
    };
    const selected = { ...ws, selection: { ...ws.selection, entityId: 'cta-0' } };

    assert.equal(reg.matchKeyEvent(fakeKeyEvent({ key: 'd', code: 'KeyD', metaKey: true }), ws, false), null);
    const hit = reg.matchKeyEvent(fakeKeyEvent({ key: 'd', code: 'KeyD', metaKey: true }), selected, false);
    assert.equal(hit?.id, 'edit.duplicate_selected');
    const studio = createStudioRuntime({ autoStartHostEffects: false });
    let duplicated = false;
    hit?.run({
      state: selected,
      studio,
      duplicateSelectedPcNode: () => {
        duplicated = true;
        return true;
      },
    });
    assert.equal(duplicated, true);
    studio.dispose();
  });
});
