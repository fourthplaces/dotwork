import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  createPcStyleEditCoordinator,
  createServerInvalidationFence,
  flattenEvaluatedStyles,
  pcStyleEditCoordinatorFor,
  stylePropertyForControl,
  type InspectedStyleSnapshot,
} from '../src/app/designerWorkspace.ts';

const PATH = 'ui/home.pc';
const node = (styles: Record<string, string> = { color: 'red' }, extra: Partial<InspectedStyleSnapshot> = {}): InspectedStyleSnapshot => ({
  virtId: 'v1',
  sourceId: 'src-1',
  sourceFile: PATH,
  name: 'Title',
  styles,
  ...extra,
});

function connected() {
  const c = createPcStyleEditCoordinator();
  c.noteSession('sess-A');
  return c;
}

describe('Inspector style-edit orchestration via transitionWorkspaceCore', () => {
  it('declines without a genuine session id, for read-only nodes, and for unchanged values', () => {
    const offline = createPcStyleEditCoordinator();
    assert.equal(offline.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' }), null);

    const c = connected();
    assert.equal(
      c.begin({ pcPath: PATH, node: node({}, { isReadOnly: true }), property: 'color', value: 'blue' }),
      null,
      'read-only nodes never mutate',
    );
    const c2 = connected();
    assert.equal(c2.begin({ pcPath: PATH, node: node(), property: 'color', value: 'red' }), null);
    assert.equal(c2.peek().sessionId, 'sess-A', 'real session id, never a placeholder');
  });

  it('applies optimistically and rolls back to the pre-edit value on failure', () => {
    const c = connected();
    const id = c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' });
    assert.ok(id !== null);
    assert.equal(c.peek().inspectedNode?.activeStyles.color, 'blue');
    assert.equal(c.peek().pendingStyleEdits.length, 1);

    assert.equal(c.fail(id!, 'boom'), true);
    assert.equal(c.peek().inspectedNode?.activeStyles.color, 'red');
    assert.equal(c.peek().pendingStyleEdits.length, 0);
    assert.equal(c.fail(id!, 'again'), false, 'unknown/settled request never re-reverts');
  });

  it('hands the rollback snapshot to a later pending edit of the same property', () => {
    const c = connected();
    const a = c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' })!;
    const b = c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'green' })!;
    assert.equal(c.fail(a), true);
    assert.equal(c.peek().inspectedNode?.activeStyles.color, 'green', 'later edit keeps the value');
    assert.equal(c.fail(b), true);
    assert.equal(c.peek().inspectedNode?.activeStyles.color, 'red', 'last confirmed value restored');
  });

  it('fences stale commits and stale inspector refreshes', () => {
    const c = connected();
    const a = c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' })!;
    const b = c.begin({ pcPath: PATH, node: node(), property: 'padding', value: '4px' })!;

    const fenceB = c.commit(b, 7);
    assert.ok(fenceB !== null, 'fresh revision issues an inspect fence');
    assert.equal(c.commit(a, 6), null, 'older revision is stale: no refresh is applied');

    assert.equal(c.acceptInspected(fenceB! + 100, 'v1', node()), false, 'unknown request id');
    assert.equal(c.acceptInspected(fenceB!, 'v1', node({ color: 'blue', padding: '4px' })), true);
    assert.equal(c.acceptInspected(fenceB!, 'v1', node()), false, 'duplicate response is stale');
  });

  it('drops a refresh when the user selected another node while it was in flight', () => {
    const c = connected();
    const id = c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' })!;
    const fence = c.commit(id, 3)!;
    assert.equal(c.acceptInspected(fence, 'v2', node()), false);
    assert.equal(c.peek().inspectTarget, 'v2');
  });

  it('resets edit tracking when the genuine server session changes', () => {
    const c = connected();
    c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' });
    c.noteSession('sess-B');
    const id = c.begin({ pcPath: PATH, node: node(), property: 'color', value: 'blue' });
    assert.ok(id !== null);
    assert.equal(c.peek().sessionId, 'sess-B');
    assert.equal(c.peek().pendingStyleEdits.length, 1, 'previous session edits were dropped');
  });

  it('scopes one coordinator per session client', () => {
    const owner = {};
    assert.equal(pcStyleEditCoordinatorFor(owner), pcStyleEditCoordinatorFor(owner));
    assert.notEqual(pcStyleEditCoordinatorFor(owner), pcStyleEditCoordinatorFor({}));
  });

  it('flattens evaluated styles and derives CSS property keys', () => {
    assert.deepEqual(
      flattenEvaluatedStyles({ color: { value: 'red' }, opacity: { value: 0.5 }, gap: null, x: { value: { a: 1 } } }),
      { color: 'red', opacity: '0.5', x: '{"a":1}' },
    );
    assert.equal(stylePropertyForControl('pc.style:background-color'), 'background-color');
    assert.equal(stylePropertyForControl('color'), 'color');
  });
});

describe('Server invalidation fence (genuine session id + channel rev)', () => {
  it('fences stale revisions per session and resets on a new session', () => {
    const f = createServerInvalidationFence();
    assert.equal(f.accept('s1', 'pc_updated', 4), true);
    assert.equal(f.accept('s1', 'pc_updated', 3), false, 'out-of-order revision');
    assert.equal(f.accept('s1', 'pc_updated', 4), false, 'duplicate revision');
    assert.equal(f.accept('s1', 'reconcile_committed', 5), true);
    assert.equal(f.accept('s2', 'pc_updated', 1), true, 'new session resets the fence');
    assert.equal(f.accept('s2', 'presence_updated', 9), false, 'non-document events never invalidate');
    assert.equal(f.accept(undefined, 'pc_updated', 1), true, 'no session id: legacy unfenced bump');
  });
});
