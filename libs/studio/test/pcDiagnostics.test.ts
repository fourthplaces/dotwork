import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { InspectorSection, PcDiagnosticItem } from '@dotwork/stage-protocol';
import {
  attachDiagnosticsToSections,
  collectInspectorDiagnostics,
  matchStyleDiagnostic,
} from '../src/session/pcDiagnostics.ts';

describe('pcDiagnostics inline inspector matching', () => {
  it('matches diagnostics by kebab/camelCase property name or token value', () => {
    const nodeDiags: PcDiagnosticItem[] = [
      {
        severity: 'error',
        file: 'card.pc',
        line: 12,
        col: 9,
        code: 'pc.unknown_token',
        message: 'Unknown token `theme.inkDim` in `backgroundColor`.',
        hint: 'Did you mean `theme.muted`?',
      },
      {
        severity: 'warning',
        file: 'card.pc',
        line: 14,
        col: 7,
        code: 'pc.hardcoded_token',
        message: 'Hardcoded value `#818cf8` matches token `theme.accent`.',
        hint: 'Use `theme.accent` instead.',
      },
    ];

    const bgDiag = matchStyleDiagnostic('background-color', 'var(theme.inkDim)', nodeDiags);
    assert.equal(bgDiag?.severity, 'error');
    assert.equal(bgDiag?.code, 'pc.unknown_token');

    const colorDiag = matchStyleDiagnostic('color', '#818cf8', nodeDiags);
    assert.equal(colorDiag?.severity, 'warning');
    assert.equal(colorDiag?.code, 'pc.hardcoded_token');

    assert.equal(matchStyleDiagnostic('padding', '8px', nodeDiags), null);
  });

  it('attaches node-scoped diagnostics directly onto matching InspectorSection controls', () => {
    const sections: InspectorSection[] = [
      {
        id: 'fill',
        title: 'Fill',
        scope: 'entity',
        replacesRawStyles: true,
        controls: [
          {
            kind: 'color',
            id: 'pc.html.background-color',
            label: 'Background',
            value: 'var(theme.inkDim)',
          },
          {
            kind: 'number',
            id: 'pc.html.opacity',
            label: 'Opacity',
            value: 1,
          },
        ],
      },
    ];

    const nodeDiags: PcDiagnosticItem[] = [
      {
        severity: 'error',
        file: 'card.pc',
        line: 12,
        col: 9,
        code: 'pc.unknown_token',
        message: 'Unknown token `theme.inkDim`.',
        hint: 'Use `theme.muted`.',
      },
    ];

    const annotated = attachDiagnosticsToSections(sections, nodeDiags);
    assert.equal(annotated[0]!.controls[0]!.diagnostic?.severity, 'error');
    assert.equal(annotated[0]!.controls[0]!.diagnostic?.hint, 'Use `theme.muted`.');
    assert.equal(annotated[0]!.controls[1]!.diagnostic, undefined);

    // Must NOT false-positive on short numeric values ("16") or generic CSS units ("px")
    const noisyDiag: PcDiagnosticItem[] = [
      {
        severity: 'warning',
        file: 'card.pc',
        line: 16,
        col: 1,
        code: 'pc.lint.hardcoded_token',
        message: 'Value 16px on line 16 matches token `theme.spaceMd`.',
      },
    ];
    assert.equal(matchStyleDiagnostic('font-size', '16', noisyDiag), null);
    assert.equal(matchStyleDiagnostic('gap', 'px', noisyDiag), null);

    // Dotted token leaves like `theme.color` or `theme.gap` must NOT false-positive on `color`/`gap`
    // property keys when the diagnostic is about `background` using `theme.color`!
    const leafDiag: PcDiagnosticItem[] = [
      {
        severity: 'error',
        file: 'card.pc',
        line: 18,
        col: 5,
        code: 'pc.unknown_token',
        message: 'Unknown token `theme.color` in `background`.',
      },
    ];
    assert.equal(matchStyleDiagnostic('color', '#ffffff', leafDiag), null);
    assert.equal(matchStyleDiagnostic('background', 'var(theme.color)', leafDiag)?.severity, 'error');
  });

  it('prioritizes selected-node errors, then active-file issues, then cross-file errors with rawFile preserved', () => {
    const nodeDiags: PcDiagnosticItem[] = [
      {
        severity: 'error',
        file: 'pc/page.pc',
        line: 20,
        col: 5,
        code: 'pc.unknown_token',
        message: 'Unknown token `theme.bad`.',
      },
    ];
    const workspaceDiags: PcDiagnosticItem[] = [
      ...nodeDiags,
      {
        severity: 'warning',
        file: 'pc/page.pc',
        line: 8,
        col: 3,
        code: 'pc.unused_import',
        message: 'Unused import `extra`.',
      },
      {
        severity: 'error',
        file: 'pc/widgets/page.pc',
        line: 4,
        col: 1,
        code: 'pc.unknown_component',
        message: 'Unknown component `Missing`.',
      },
      {
        severity: 'warning',
        file: 'pc/other.pc',
        line: 9,
        col: 1,
        code: 'pc.unused_token',
        message: 'Unused private token `foo`.',
      },
    ];

    const collected = collectInspectorDiagnostics(workspaceDiags, 'pc/page.pc', nodeDiags);
    assert.deepEqual(
      collected.map((d) => `${d.file}|${d.rawFile}|${d.code}|${d.isNodeScoped}`),
      [
        'page.pc|pc/page.pc|pc.unknown_token|true',
        'page.pc|pc/page.pc|pc.unused_import|false',
        'widgets/page.pc|pc/widgets/page.pc|pc.unknown_component|false',
      ],
    );
  });
});
