import assert from 'node:assert/strict';
import test from 'node:test';
import { toLiveHitTarget, type LiveDomHit } from '../src/domTarget.ts';
import {
  commitLiveDraftSave,
  discardLiveDraft,
  prepareLiveDraftSave,
  toggleCompareMode,
  type FetchLike,
} from '../src/draftActions.ts';

test('toLiveHitTarget preserves Paperclip provenance and engine sub-layer identity', () => {
  const hit: LiveDomHit = {
    element: {} as Element,
    rect: { x: 10, y: 20, width: 140, height: 40 },
    label: 'PrimaryButton',
    badge: 'button.pc · PrimaryButton',
    isPaperclip: true,
    pcId: 'button.pc#root',
    instId: 'page.pc#cta_1',
    layerId: 'stroke_sky',
    layerLabel: 'Sky Wash',
    engineKind: 'dotwork/brushwork',
    file: 'button.pc',
    nodeId: 'root',
    componentName: 'PrimaryButton',
    tagName: 'button',
    visibleInstances: 2,
    repoReuseCount: 3,
    breadcrumbs: [],
  };

  const target = toLiveHitTarget(hit);
  assert.equal(target.pcId, 'button.pc#root');
  assert.equal(target.instId, 'page.pc#cta_1');
  assert.equal(target.layerId, 'stroke_sky');
  assert.equal(target.layerLabel, 'Sky Wash');
  assert.equal(target.engineKind, 'dotwork/brushwork');
  assert.equal(target.fallback, undefined);
});

test('toLiveHitTarget populates fallback metadata when host DOM element has no pcId', () => {
  const hit: LiveDomHit = {
    element: {} as Element,
    rect: { x: 0, y: 0, width: 80, height: 32 },
    label: 'Submit',
    badge: 'src/Form.tsx:12 · button',
    isPaperclip: false,
    srcHint: 'src/Form.tsx:12',
    tagName: 'button',
    textPreview: 'Submit',
    visibleInstances: 1,
    repoReuseCount: 1,
    breadcrumbs: [],
  };

  const target = toLiveHitTarget(hit);
  assert.equal(target.pcId, undefined);
  assert.deepEqual(target.fallback, {
    label: 'Submit',
    src: 'src/Form.tsx:12',
    tagName: 'button',
    textPreview: 'Submit',
  });
});

test('discardLiveDraft fails closed on HTTP 502 instead of reporting fake revert success', async () => {
  const mockFetch: FetchLike = async () => ({
    ok: false,
    status: 502,
    async json() {
      return { error: 'Dotwork daemon unreachable' };
    },
  });
  const res = await discardLiveDraft(mockFetch, 's1', 'take/live-bar/default');
  assert.equal(res.ok, false);
  assert.match(res.error ?? '', /daemon unreachable/i);
});

test('toggleCompareMode fails closed on HTTP 502 or ok:false so UI rolls back compareMode', async () => {
  const mock502: FetchLike = async () => ({
    ok: false,
    status: 502,
    async json() {
      return { error: 'Proxy error' };
    },
  });
  const res = await toggleCompareMode(mock502, 'disk');
  assert.equal(res.ok, false);
  assert.match(res.error ?? '', /Proxy error/);
});

test('prepareLiveDraftSave routes to /draft/prepare and distinguishes clean auto-pass vs requireReview', async () => {
  const seenRequests: Array<{ url: string; body?: string }> = [];
  const cleanFetch: FetchLike = async (url, init) => {
    seenRequests.push({ url, body: init?.body });
    return {
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-10',
          draftTreeSha256: 'sha256_clean_b10',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          changedPaths: ['pc/button.pc'],
          affectedComponentCount: 1,
          gateVerdict: { status: 'autoPass' },
          impactGallery: [],
        };
      },
    };
  };
  const clean = await prepareLiveDraftSave(cleanFetch, 's1', 'take/live-bar/default', {
    file: 'button.pc',
    nodeId: 'root',
    componentName: 'HeroButton',
  });
  assert.equal(clean.ok, true);
  assert.equal(clean.needsReview, false);
  assert.equal(seenRequests[0].url, '/__dotwork/api/sessions/s1/draft/prepare');
  assert.deepEqual(JSON.parse(seenRequests[0].body ?? '{}').requestedScope, {
    kind: 'instanceOnly',
    file: 'button.pc',
    componentName: 'HeroButton',
  });

  const reviewFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      return {
        refName: 'take/live-bar/default',
        beatId: 'b-11',
        draftTreeSha256: 'sha256_review_b11',
        mainTreeSha256: 'sha256_main_1',
        compatibility: 'clean',
        changedPaths: ['pc/tokens.pc'],
        affectedComponentCount: 4,
        gateVerdict: {
          status: 'requireReview',
          surpriseReason: 'Touches shared accent token used by 4 components.',
          touchedSharedTokens: ['accent'],
        },
        impactGallery: [
          {
            componentName: 'HeroButton',
            file: 'pc/button.pc',
            reasons: ['Uses token accent'],
          },
        ],
      };
    },
  });
  const review = await prepareLiveDraftSave(reviewFetch, 's1', 'take/live-bar/default', {
    file: 'button.pc',
    nodeId: 'root',
  });
  assert.equal(review.ok, true);
  assert.equal(review.needsReview, true);
  assert.equal(review.payload?.gateVerdict?.status, 'requireReview');

  // Empty gallery + requireReview MUST STILL require review (never auto-approve!)
  const emptyGalleryReview = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-12',
          draftTreeSha256: 'sha256_empty_b12',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          changedPaths: ['pc/tokens.pc'],
          gateVerdict: { status: 'requireReview', surpriseReason: 'Shared token modified.' },
          impactGallery: [],
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(emptyGalleryReview.ok, true);
  assert.equal(emptyGalleryReview.needsReview, true);

  // Missing/malformed gateVerdict OR missing beatId MUST fail closed instead of auto-approving!
  const malformed = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return { beatId: 'b-13', compatibility: 'clean', changedPaths: ['pc/button.pc'] };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(malformed.ok, false);
  assert.equal(malformed.needsReview, false);

  const missingBeat = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          draftTreeSha256: 'sha256_no_beat',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(missingBeat.ok, false);
  assert.match(missingBeat.error ?? '', /beatId/i);

  // Missing `draftTreeSha256` or `mainTreeSha256` MUST fail closed independently!
  const missingTreeSha = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-14',
          mainTreeSha256: 'sha256_main_1',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(missingTreeSha.ok, false);
  assert.match(missingTreeSha.error ?? '', /draftTreeSha256/i);

  const missingMainTreeSha = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-14',
          draftTreeSha256: 'sha256_draft_1',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(missingMainTreeSha.ok, false);
  assert.match(missingMainTreeSha.error ?? '', /mainTreeSha256/i);

  // `prepareLiveDraftSave` forwards explicit strategy (detach/fork/upstream) for re-prepare!
  let capturedPrepareBody: Record<string, unknown> = {};
  const stratPrep = await prepareLiveDraftSave(
    async (_url, init) => {
      capturedPrepareBody = JSON.parse(init?.body ?? '{}') as Record<string, unknown>;
      return {
        ok: true,
        status: 200,
        async json() {
          return {
            refName: 'take/live-bar/default',
            beatId: 'b-15',
            draftTreeSha256: 'sha256_d15',
            mainTreeSha256: 'sha256_m15',
            compatibility: 'clean',
            gateVerdict: { status: 'autoPass' },
          };
        },
      };
    },
    's1',
    'take/live-bar/default',
    { file: 'button.pc', nodeId: 'root', componentName: 'HeroButton' },
    { kind: 'detach', preserveHeadProps: true },
    'button.pc',
    'root',
  );
  assert.equal(stratPrep.ok, true);
  assert.deepEqual(capturedPrepareBody.strategy, {
    kind: 'detach',
    file: 'button.pc',
    elementId: 'root',
    preserveHeadProps: true,
  });

  // HTTP 200 with malformed JSON MUST fail closed for compare, discard, AND commitSave!
  const badJsonFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      throw new SyntaxError('Unexpected token <');
    },
  });
  assert.equal((await toggleCompareMode(badJsonFetch, 'disk')).ok, false);
  assert.equal((await discardLiveDraft(badJsonFetch, 's1', 'take/live-bar/default')).ok, false);
  assert.equal(
    (
      await commitLiveDraftSave(badJsonFetch, {
        sessionId: 's1',
        refName: 'take/live-bar/default',
        expectedBeatId: 'b-1',
        expectedTreeSha256: 'sha256_b1',
        expectedMainTreeSha256: 'sha256_main_1',
      })
    ).ok,
    false,
  );

  // HTTP 200 `{}` (missing ok:true / diskWrittenPaths) MUST fail closed instead of inventing 1 file!
  const emptyObjFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      return {};
    },
  });
  assert.equal(
    (
      await commitLiveDraftSave(emptyObjFetch, {
        sessionId: 's1',
        refName: 'take/live-bar/default',
        expectedBeatId: 'b-1',
        expectedTreeSha256: 'sha256_b1',
        expectedMainTreeSha256: 'sha256_main_1',
      })
    ).ok,
    false,
  );

  // Incomplete `detach` strategy OR missing review identity MUST fail closed BEFORE calling fetch!
  let fetchCalled = false;
  const neverCalledFetch: FetchLike = async () => {
    fetchCalled = true;
    return { ok: true, status: 200, async json() { return { ok: true, diskWrittenPaths: [] }; } };
  };
  const missingReviewIdentity = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
  });
  assert.equal(missingReviewIdentity.ok, false);
  assert.equal(fetchCalled, false);
  const missingMainIdentity = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
    expectedBeatId: 'b-1',
    expectedTreeSha256: 'sha256_b1',
  });
  assert.equal(missingMainIdentity.ok, false);
  assert.equal(fetchCalled, false);
  const incompleteDetach = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
    expectedBeatId: 'b-1',
    expectedTreeSha256: 'sha256_b1',
    expectedMainTreeSha256: 'sha256_main_1',
    strategy: { kind: 'detach', preserveHeadProps: true },
    scopeFile: 'button.pc',
  });
  assert.equal(incompleteDetach.ok, false);
  assert.equal(fetchCalled, false);

  const incompleteScopedUpstream = await commitLiveDraftSave(neverCalledFetch, {
    sessionId: 's1',
    refName: 'take/live-bar/default',
    expectedBeatId: 'b-1',
    expectedTreeSha256: 'sha256_b1',
    expectedMainTreeSha256: 'sha256_main_1',
    strategy: { kind: 'upstream', includeSharedTokens: false },
    scopeFile: 'button.pc',
  });
  assert.equal(incompleteScopedUpstream.ok, false);
  assert.equal(fetchCalled, false);

  // Non-string entries in `diskWrittenPaths` MUST fail closed!
  const nonStringPathsFetch: FetchLike = async () => ({
    ok: true,
    status: 200,
    async json() {
      return { ok: true, diskWrittenPaths: [null, 42] };
    },
  });
  assert.equal(
    (
      await commitLiveDraftSave(nonStringPathsFetch, {
        sessionId: 's1',
        refName: 'take/live-bar/default',
        expectedBeatId: 'b-1',
        expectedTreeSha256: 'sha256_b1',
        expectedMainTreeSha256: 'sha256_main_1',
      })
    ).ok,
    false,
  );

  // `compatibility !== 'clean'` MUST force `needsReview: true` even if `gateVerdict.status === 'autoPass'`!
  const conflictAutoPass = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/live-bar/default',
          beatId: 'b-2',
          draftTreeSha256: 'abc123def456',
          mainTreeSha256: 'sha256_main_2',
          compatibility: 'hasConflicts',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(conflictAutoPass.ok, true);
  assert.equal(conflictAutoPass.needsReview, true);

  // `commitLiveDraftSave` forwards `expectedTreeSha256` & `expectedMainTreeSha256` alongside `expectedBeatId`!
  let capturedBody: Record<string, unknown> = {};
  const okCommit = await commitLiveDraftSave(
    async (_url, init) => {
      capturedBody = JSON.parse(init?.body ?? '{}') as Record<string, unknown>;
      return {
        ok: true,
        status: 200,
        async json() {
          return { ok: true, diskWrittenPaths: ['pc/button.pc'] };
        },
      };
    },
    {
      sessionId: 's1',
      refName: 'take/live-bar/default',
      expectedBeatId: 'b-2',
      expectedTreeSha256: 'abc123def456',
      expectedMainTreeSha256: 'sha256_main_2',
    },
  );
  assert.equal(okCommit.ok, true);
  assert.equal(capturedBody.expectedBeatId, 'b-2');
  assert.equal(capturedBody.expectedTreeSha256, 'abc123def456');
  assert.equal(capturedBody.expectedMainTreeSha256, 'sha256_main_2');

  // M19 (P2-5): Wrong refName, missing refName, and malformed `ok: "false"` MUST fail closed!
  const wrongRefPrep = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          refName: 'take/other-take',
          beatId: 'b-20',
          draftTreeSha256: 'sha_d20',
          mainTreeSha256: 'sha_m20',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(wrongRefPrep.ok, false);

  const malformedOkPrep = await prepareLiveDraftSave(
    async () => ({
      ok: true,
      status: 200,
      async json() {
        return {
          ok: 'false',
          refName: 'take/live-bar/default',
          beatId: 'b-21',
          draftTreeSha256: 'sha_d21',
          mainTreeSha256: 'sha_m21',
          compatibility: 'clean',
          gateVerdict: { status: 'autoPass' },
        };
      },
    }),
    's1',
    'take/live-bar/default',
  );
  assert.equal(malformedOkPrep.ok, false);

  // M21 (P1-9): `discardLiveDraft` forwards `expectedBeatId` & `expectedTreeSha256` guards and
  // fails closed when the server rejects a stale discard!
  let discardBody: Record<string, unknown> = {};
  const guardedDiscard = await discardLiveDraft(
    async (_url, init) => {
      discardBody = JSON.parse(init?.body ?? '{}') as Record<string, unknown>;
      return {
        ok: true,
        status: 200,
        async json() {
          return { ok: true };
        },
      };
    },
    's1',
    'take/live-bar/default',
    { expectedBeatId: 'b-42', expectedTreeSha256: 'sha_draft_42' },
  );
  assert.equal(guardedDiscard.ok, true);
  assert.equal(discardBody.expectedBeatId, 'b-42');
  assert.equal(discardBody.expectedTreeSha256, 'sha_draft_42');

  const staleDiscard = await discardLiveDraft(
    async () => ({
      ok: false,
      status: 400,
      async json() {
        return { error: 'Stale discard rejected: draft moved.' };
      },
    }),
    's1',
    'take/live-bar/default',
    { expectedBeatId: 'b-old', expectedTreeSha256: 'sha_old' },
  );
  assert.equal(staleDiscard.ok, false);
  assert.match(staleDiscard.error ?? '', /Stale discard rejected/);
});

test('M23 (P1.7 + P1.8 + P2.3 + P2.5): mounted LiveDesignBarApp fences overlapping source-maps, HMR settlements, and stale Save/Revert', async () => {
  // Minimal zero-dependency DOM shim so we mount and exercise the REAL `mountLiveDesignBarApp`!
  class MiniNode {
    nodeType = 1;
    parentNode: MiniNode | null = null;
    childNodes: MiniNode[] = [];
    textContent = '';
    get firstChild() {
      return this.childNodes[0] ?? null;
    }
    get lastChild() {
      return this.childNodes[this.childNodes.length - 1] ?? null;
    }
    get nextSibling(): MiniNode | null {
      if (!this.parentNode) return null;
      const idx = this.parentNode.childNodes.indexOf(this);
      return idx >= 0 ? (this.parentNode.childNodes[idx + 1] ?? null) : null;
    }
    get previousSibling(): MiniNode | null {
      if (!this.parentNode) return null;
      const idx = this.parentNode.childNodes.indexOf(this);
      return idx > 0 ? (this.parentNode.childNodes[idx - 1] ?? null) : null;
    }
    get children(): MiniElement[] {
      return this.childNodes.filter((c): c is MiniElement => c instanceof MiniElement);
    }
    get firstElementChild(): MiniElement | null {
      return this.children[0] ?? null;
    }
    get data() {
      return this.textContent;
    }
    set data(v: string) {
      this.textContent = String(v ?? '');
    }
    appendChild<T extends MiniNode>(child: T): T {
      if (child.nodeType === 11) {
        const kids = [...child.childNodes];
        for (const k of kids) this.appendChild(k);
        return child;
      }
      if (child.parentNode) child.parentNode.removeChild(child);
      child.parentNode = this;
      this.childNodes.push(child);
      return child;
    }
    insertBefore<T extends MiniNode>(child: T, ref: MiniNode | null): T {
      if (!ref) return this.appendChild(child);
      if (child.nodeType === 11) {
        const kids = [...child.childNodes];
        for (const k of kids) this.insertBefore(k, ref);
        return child;
      }
      if (child.parentNode) child.parentNode.removeChild(child);
      const idx = this.childNodes.indexOf(ref);
      child.parentNode = this;
      if (idx < 0) this.childNodes.push(child);
      else this.childNodes.splice(idx, 0, child);
      return child;
    }
    removeChild<T extends MiniNode>(child: T): T {
      const idx = this.childNodes.indexOf(child);
      if (idx >= 0) this.childNodes.splice(idx, 1);
      child.parentNode = null;
      return child;
    }
    remove() {
      this.parentNode?.removeChild(this);
    }
    replaceChildren(...nodes: MiniNode[]) {
      for (const c of this.childNodes) c.parentNode = null;
      this.childNodes = [];
      for (const n of nodes) this.appendChild(n);
    }
    cloneNode(deep = false): MiniNode {
      const copy = new MiniNode();
      copy.nodeType = this.nodeType;
      copy.textContent = this.textContent;
      if (deep) {
        for (const c of this.childNodes) copy.appendChild(c.cloneNode(true));
      }
      return copy;
    }
    contains(other: MiniNode | null): boolean {
      let cur = other;
      while (cur) {
        if (cur === this) return true;
        cur = cur.parentNode;
      }
      return false;
    }
  }

  function parseHtmlInto(parent: MiniNode, html: string) {
    parent.replaceChildren();
    const stack: MiniNode[] = [parent];
    const voidTags = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);
    const re = /<!--([\s\S]*?)-->|<(\/)?([a-zA-Z0-9:-]+)([^>]*?)(\/)?>|([^<]+)/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(html)) !== null) {
      const cur = stack[stack.length - 1];
      if (m[1] !== undefined) {
        const c = new MiniNode();
        c.nodeType = 8;
        c.textContent = m[1];
        cur.appendChild(c);
      } else if (m[3] !== undefined) {
        const isClose = Boolean(m[2]);
        const tag = m[3];
        const attrsRaw = m[4] ?? '';
        const selfClose = Boolean(m[5]) || voidTags.has(tag.toLowerCase());
        if (isClose) {
          if (stack.length > 1) stack.pop();
        } else {
          const el = new MiniElement(tag);
          const attrRe = /([a-zA-Z0-9_:-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?/g;
          let am: RegExpExecArray | null;
          while ((am = attrRe.exec(attrsRaw)) !== null) {
            el.setAttribute(am[1], am[2] ?? am[3] ?? am[4] ?? '');
          }
          cur.appendChild(el);
          if (!selfClose) stack.push(el);
        }
      } else if (m[6] !== undefined) {
        const t = new MiniNode();
        t.nodeType = 3;
        t.textContent = m[6];
        cur.appendChild(t);
      }
    }
  }

  class MiniElement extends MiniNode {
    tagName: string;
    attrs = new Map<string, string>();
    listeners = new Map<string, Set<(e: unknown) => void>>();
    content: MiniNode;
    style: Record<string, string> = new Proxy(
      { cssText: '', setProperty() {}, removeProperty() {} } as Record<string, unknown>,
      {
        set(target, prop, val) {
          target[prop as string] = val;
          return true;
        },
      },
    ) as Record<string, string>;
    dataset: Record<string, string> = {};
    disabled = false;
    value = '';
    isConnected = true;
    classList = {
      add() {},
      remove() {},
      toggle() {},
      contains() {
        return false;
      },
    };
    constructor(tag: string) {
      super();
      this.tagName = tag.toUpperCase();
      this.content = new MiniNode();
      this.content.nodeType = 11;
    }
    set innerHTML(html: string) {
      if (this.tagName === 'TEMPLATE') {
        parseHtmlInto(this.content, html);
      } else {
        parseHtmlInto(this, html);
      }
    }
    get innerHTML() {
      return '';
    }
    override cloneNode(deep = false): MiniElement {
      const copy = new MiniElement(this.tagName);
      for (const [k, v] of this.attrs) copy.attrs.set(k, v);
      copy.textContent = this.textContent;
      if (deep) {
        for (const c of this.childNodes) copy.appendChild(c.cloneNode(true));
      }
      return copy;
    }
    get id() {
      return this.attrs.get('id') ?? '';
    }
    set id(v: string) {
      this.attrs.set('id', v);
    }
    get className() {
      return this.attrs.get('class') ?? '';
    }
    set className(v: string) {
      this.attrs.set('class', v);
    }
    setAttribute(k: string, v: string) {
      this.attrs.set(k, String(v));
    }
    getAttribute(k: string) {
      return this.attrs.get(k) ?? null;
    }
    removeAttribute(k: string) {
      this.attrs.delete(k);
    }
    hasAttribute(k: string) {
      return this.attrs.has(k);
    }
    addEventListener(type: string, fn: (e: unknown) => void) {
      let set = this.listeners.get(type);
      if (!set) {
        set = new Set();
        this.listeners.set(type, set);
      }
      set.add(fn);
    }
    removeEventListener(type: string, fn: (e: unknown) => void) {
      this.listeners.get(type)?.delete(fn);
    }
    dispatchEvent(ev: { type: string; detail?: unknown }) {
      for (const fn of this.listeners.get(ev.type) ?? []) fn(ev);
      return true;
    }
    click() {
      this.dispatchEvent({ type: 'click' });
    }
    focus() {}
    getBoundingClientRect() {
      return { x: 0, y: 0, width: 100, height: 32, top: 0, left: 0, right: 100, bottom: 32 };
    }
    querySelector(sel: string): MiniElement | null {
      return this.querySelectorAll(sel)[0] ?? null;
    }
    querySelectorAll(sel: string): MiniElement[] {
      const out: MiniElement[] = [];
      const walk = (n: MiniNode) => {
        if (n instanceof MiniElement && n !== this) {
          const matchId = sel.startsWith('#') && n.id === sel.slice(1);
          const matchAttr =
            sel.startsWith('[') &&
            sel.endsWith(']') &&
            (() => {
              const inner = sel.slice(1, -1);
              const eq = inner.indexOf('=');
              if (eq < 0) return n.hasAttribute(inner);
              const k = inner.slice(0, eq);
              const v = inner.slice(eq + 1).replace(/^["']|["']$/g, '');
              return n.getAttribute(k) === v;
            })();
          const tagAttrMatch = /^([a-zA-Z0-9-]+)\[([^\]]+)\]$/.exec(sel);
          const matchTagAttr = tagAttrMatch
            ? n.tagName.toLowerCase() === tagAttrMatch[1].toLowerCase() &&
              n.hasAttribute(tagAttrMatch[2].split('=')[0])
            : false;
          const matchTag = n.tagName.toLowerCase() === sel.toLowerCase();
          if (matchId || matchAttr || matchTagAttr || matchTag) out.push(n);
        }
        for (const c of n.childNodes) walk(c);
      };
      walk(this);
      return out;
    }
  }

  const winListeners = new Map<string, Set<(e: unknown) => void>>();
  const headEl = new MiniElement('head');
  const bodyEl = new MiniElement('body');
  const rootEl = new MiniElement('div');
  const hostEl = new MiniElement('div');
  bodyEl.appendChild(hostEl);
  hostEl.appendChild(rootEl);

  const origWindow = (globalThis as Record<string, unknown>).window;
  const origDocument = (globalThis as Record<string, unknown>).document;
  const origFetch = globalThis.fetch;
  const origRaf = globalThis.requestAnimationFrame;
  const origCancelRaf = globalThis.cancelAnimationFrame;
  const origEventSource = (globalThis as Record<string, unknown>).EventSource;
  const origCustomEvent = (globalThis as Record<string, unknown>).CustomEvent;
  const origNode = (globalThis as Record<string, unknown>).Node;
  const origElement = (globalThis as Record<string, unknown>).Element;

  let lastSse: { emitMessage(data: string): void; close(): void } | null = null;
  class MockEventSource {
    onmessage?: (ev: { data: string }) => void;
    onerror?: () => void;
    listeners = new Map<string, Set<(ev: { data: string }) => void>>();
    constructor() {
      lastSse = this;
    }
    addEventListener(type: string, fn: (ev: { data: string }) => void) {
      let set = this.listeners.get(type);
      if (!set) {
        set = new Set();
        this.listeners.set(type, set);
      }
      set.add(fn);
    }
    removeEventListener(type: string, fn: (ev: { data: string }) => void) {
      this.listeners.get(type)?.delete(fn);
    }
    emitMessage(data: string) {
      const ev = { data };
      this.onmessage?.(ev);
      for (const fn of this.listeners.get('message') ?? []) fn(ev);
    }
    close() {}
  }

  const fakeDoc = {
    head: headEl,
    body: bodyEl,
    activeElement: null,
    createElement: (tag: string) => new MiniElement(tag),
    createElementNS: (_ns: string, tag: string) => new MiniElement(tag),
    createTextNode: (t: string) => {
      const n = new MiniNode();
      n.nodeType = 3;
      n.textContent = t;
      return n;
    },
    createComment: (t: string) => {
      const n = new MiniNode();
      n.nodeType = 8;
      n.textContent = t;
      return n;
    },
    createDocumentFragment: () => {
      const n = new MiniNode();
      n.nodeType = 11;
      return n;
    },
    getElementById: (id: string) =>
      headEl.querySelector(`#${id}`) ?? bodyEl.querySelector(`#${id}`),
    querySelectorAll: () => [],
    addEventListener: () => {},
    removeEventListener: () => {},
  };
  const fakeWin = {
    innerWidth: 1280,
    innerHeight: 800,
    addEventListener(type: string, fn: (e: unknown) => void) {
      let set = winListeners.get(type);
      if (!set) {
        set = new Set();
        winListeners.set(type, set);
      }
      set.add(fn);
    },
    removeEventListener(type: string, fn: (e: unknown) => void) {
      winListeners.get(type)?.delete(fn);
    },
    dispatchEvent(ev: { type: string; detail?: unknown }) {
      for (const fn of winListeners.get(ev.type) ?? []) fn(ev);
      return true;
    },
    open() {},
    location: { assign() {} },
  };

  (globalThis as Record<string, unknown>).window = fakeWin;
  (globalThis as Record<string, unknown>).document = fakeDoc;
  (globalThis as Record<string, unknown>).Node = MiniNode;
  (globalThis as Record<string, unknown>).Element = MiniElement;
  (globalThis as Record<string, unknown>).EventSource = MockEventSource;
  (globalThis as Record<string, unknown>).CustomEvent = class {
    type: string;
    detail: unknown;
    constructor(type: string, init?: { detail?: unknown }) {
      this.type = type;
      this.detail = init?.detail;
    }
  };
  globalThis.requestAnimationFrame = ((cb: FrameRequestCallback) => {
    cb(0);
    return 1;
  }) as typeof requestAnimationFrame;
  globalThis.cancelAnimationFrame = () => {};

  const fetchedSourceMapUrls: string[] = [];
  let currentCfg = {
    sessionId: 'sess-1',
    refName: 'take/empty',
    mode: 'draft' as 'draft' | 'disk',
    manifest: {
      sessionId: 'sess-1',
      refName: 'take/empty',
      hasDraft: false,
      unsavedBeats: 0,
      mainBeatId: 'b-main-1',
      mainTreeSha256: 'tree-main-1',
      draftBeatId: null as string | null,
      draftTreeSha256: null as string | null,
      changedPaths: [] as Array<{ path: string; changeKind: string; sha256: string }>,
      designerReady: true,
      designerProvider: 'mock',
      designerModel: 'mock',
    },
  };
  let releaseDelayedDiscard!: () => void;
  const delayedDiscardGate = new Promise<void>((r) => {
    releaseDelayedDiscard = r;
  });

  globalThis.fetch = (async (input: string | URL) => {
    const url = String(input);
    if (url === '/__dotwork/config') {
      return new Response(JSON.stringify(currentCfg), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    if (url.includes('/draft/source-map')) {
      fetchedSourceMapUrls.push(url);
      return new Response(
        JSON.stringify({
          refName: 'main',
          treeSha256: currentCfg.manifest.mainTreeSha256,
          sourceMap: { byPcId: {} },
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }
    if (url.includes('/draft/discard')) {
      await delayedDiscardGate;
      return new Response(JSON.stringify({ ok: false, error: 'Stale session discard error' }), {
        status: 400,
        headers: { 'content-type': 'application/json' },
      });
    }
    return new Response(JSON.stringify({ ok: true }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }) as typeof fetch;

  try {
    const nodeMod = await import('node:module');
    if (typeof nodeMod.registerHooks === 'function') {
      nodeMod.registerHooks({
        load(url, context, nextLoad) {
          if (url.endsWith('.css')) {
            return { format: 'module', shortCircuit: true, source: 'export default "";' };
          }
          return nextLoad(url, context);
        },
      });
    }
    const { mountLiveDesignBarApp } = await import('../src/LiveDesignBarApp.ts');
    const mounted = mountLiveDesignBarApp(rootEl as unknown as HTMLElement, hostEl as unknown as HTMLElement);
    await new Promise((r) => setTimeout(r, 20));

    // 1. P1.7: When `hasDraft === false` in draft mode, the mounted bar MUST fetch `ref=main`
    //    (matching `smEffectiveRef`) instead of the empty `take/empty` ref!
    assert.ok(
      fetchedSourceMapUrls.some((u) => u.includes('ref=main')),
      `P1.7: empty draft must request ref=main source-map, got: ${JSON.stringify(fetchedSourceMapUrls)}`,
    );

    // 2. P1.8: Apply active flight CSS for `tree-B` via SSE, then dispatch a delayed
    //    `dotwork:hmr-settled` for `tree-A` (`generation: 1`) -> `tree-B`'s flight CSS MUST remain!
    assert.ok(lastSse, 'SSE listener must be attached');
    lastSse.emitMessage(
      JSON.stringify({
        eventType: 'live_draft_updated',
        payload: {
          refName: 'take/empty',
          treeSha256: 'tree-B',
          liveCssPatch: { 'button.pc': '.btn { color: blue; }' },
        },
      }),
    );
    const styleNodeBefore = headEl.querySelector('style');
    assert.ok(styleNodeBefore, 'flight CSS style node must be installed for tree-B');
    fakeWin.dispatchEvent(
      new CustomEvent('dotwork:hmr-settled', {
        detail: { kind: 'draft_updated', treeSha256: 'tree-A', generation: 1 },
      }),
    );
    assert.ok(
      headEl.querySelector('style'),
      'P1.8: delayed HMR settlement for tree-A must NOT clear active flight CSS for tree-B!',
    );
    // Settling matching `tree-B` (`generation: 2`) clears flight CSS cleanly!
    fakeWin.dispatchEvent(
      new CustomEvent('dotwork:hmr-settled', {
        detail: { kind: 'draft_updated', treeSha256: 'tree-B', generation: 2 },
      }),
    );
    assert.equal(
      headEl.querySelector('style'),
      null,
      'P1.8: matching tree-B settlement clears flight CSS',
    );

    // 3. P2.3: Arm the bar, click Revert while a draft is active, switch sessions mid-flight,
    //    then resolve the stale Revert failure -> MUST NOT show a stale error toast on the new session!
    const openBtn = rootEl.querySelector('[aria-label="Open Dotwork Live Design"]');
    assert.ok(openBtn, 'Open button must exist');
    openBtn.click();
    currentCfg = {
      ...currentCfg,
      manifest: {
        ...currentCfg.manifest,
        hasDraft: true,
        unsavedBeats: 1,
        draftBeatId: 'b-draft-1',
        draftTreeSha256: 'tree-draft-1',
      },
    };
    fakeWin.dispatchEvent(new CustomEvent('dotwork:hmr-settled', { detail: { kind: 'draft_updated' } }));
    await new Promise((r) => setTimeout(r, 20));
    const revertBtn = rootEl.querySelector('[aria-label="Revert changes"]');
    assert.ok(revertBtn, 'Revert button must exist on mounted armed bar');
    revertBtn.click();
    // Switch to session `sess-2` BEFORE the stale Revert resolves!
    currentCfg = {
      ...currentCfg,
      sessionId: 'sess-2',
      manifest: { ...currentCfg.manifest, sessionId: 'sess-2' },
    };
    fakeWin.dispatchEvent(new CustomEvent('dotwork:hmr-settled', { detail: { kind: 'draft_updated' } }));
    await new Promise((r) => setTimeout(r, 20));
    releaseDelayedDiscard();
    await new Promise((r) => setTimeout(r, 20));

    const dumpText = (n: MiniNode): string =>
      (n.nodeType === 3 ? n.textContent : '') + n.childNodes.map(dumpText).join('');
    assert.equal(
      dumpText(rootEl).includes('Stale session discard error'),
      false,
      'P2.3: stale Revert failure after session switch must NOT render error toast on new session!',
    );

    mounted.destroy();
  } finally {
    (globalThis as Record<string, unknown>).window = origWindow;
    (globalThis as Record<string, unknown>).document = origDocument;
    globalThis.fetch = origFetch;
    globalThis.requestAnimationFrame = origRaf;
    globalThis.cancelAnimationFrame = origCancelRaf;
    (globalThis as Record<string, unknown>).EventSource = origEventSource;
    (globalThis as Record<string, unknown>).CustomEvent = origCustomEvent;
    (globalThis as Record<string, unknown>).Node = origNode;
    (globalThis as Record<string, unknown>).Element = origElement;
  }
});
