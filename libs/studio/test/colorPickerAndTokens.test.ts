import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  buildSaveColorTokenPlan,
  computeRelativePcImportPath,
  resolveCanonicalColorTokenTarget,
  sanitizeColorTokenName,
} from '../src/session/pcColorTokens.ts';
import {
  formatColorForDisplay,
  hsvaToRgba,
  isCssGradient,
  oklchToRgba,
  parseCssColor,
  parseCssGradient,
  rgbaToHsla,
  rgbaToHsva,
  rgbaToOklch,
  sampleGradientColor,
  serializeCssGradient,
} from '../../ui/src/primitives/ColorMath.ts';
import type { PcGraphInterface } from '../src/session/types.ts';
import type { PcPageLike } from '../src/session/pcColorTokens.ts';

describe('ColorMath conversions & CSS gradient roundtrip', () => {
  it('parses and formats HEX, RGB, HSL, and OKLCH losslessly within sRGB rounding', () => {
    const c = parseCssColor('#38bdf8');
    assert.ok(c);
    assert.equal(c.r, 56);
    assert.equal(c.g, 189);
    assert.equal(c.b, 248);
    assert.equal(c.a, 1);

    const hsv = rgbaToHsva(c);
    const backFromHsv = hsvaToRgba(hsv);
    assert.deepEqual(backFromHsv, c);

    const hsl = rgbaToHsla(c);
    const backFromHsl = parseCssColor(`hsl(${hsl.h}, ${hsl.s}%, ${hsl.l}%)`);
    assert.ok(backFromHsl);
    assert.ok(Math.abs(backFromHsl.r - c.r) <= 3);
    assert.ok(Math.abs(backFromHsl.g - c.g) <= 3);
    assert.ok(Math.abs(backFromHsl.b - c.b) <= 3);

    const ok = rgbaToOklch(c);
    const backFromOk = oklchToRgba(ok);
    assert.ok(Math.abs(backFromOk.r - c.r) <= 2);
    assert.ok(Math.abs(backFromOk.g - c.g) <= 2);
    assert.ok(Math.abs(backFromOk.b - c.b) <= 2);

    const okStr = formatColorForDisplay(c, 'oklch');
    assert.match(okStr, /^oklch\(/);
    const parsedOk = parseCssColor(okStr);
    assert.ok(parsedOk);
    assert.ok(Math.abs(parsedOk.r - c.r) <= 3);
  });

  it('parses translucent rgba() and #RRGGBBAA colors', () => {
    const c1 = parseCssColor('rgba(96, 149, 255, 0.5)');
    assert.deepEqual(c1, { r: 96, g: 149, b: 255, a: 0.5 });

    const c2 = parseCssColor('#6095ff80');
    assert.ok(c2);
    assert.equal(c2.r, 96);
    assert.ok(Math.abs(c2.a - 128 / 255) < 0.005);
  });

  it('parses, interpolates, and serializes linear, radial, and conic CSS gradients', () => {
    const lin = 'linear-gradient(135deg, #2b2f5c 0%, rgba(96, 149, 255, 0.8) 100%)';
    assert.equal(isCssGradient(lin), true);
    const parsed = parseCssGradient(lin);
    assert.ok(parsed);
    assert.equal(parsed.kind, 'linear');
    assert.equal(parsed.angle, 135);
    assert.equal(parsed.stops.length, 2);

    const mid = sampleGradientColor(parsed.stops, 50);
    assert.ok(mid.r > 43 && mid.r < 96);
    assert.ok(mid.a > 0.85 && mid.a < 0.95);

    const serialized = serializeCssGradient(parsed);
    assert.equal(serialized, 'linear-gradient(135deg, #2b2f5c 0%, rgba(96, 149, 255, 0.8) 100%)');

    const rad = parseCssGradient('radial-gradient(circle, #ffffff 0%, #000000 100%)');
    assert.ok(rad);
    assert.equal(rad.kind, 'radial');
    assert.equal(serializeCssGradient(rad), 'radial-gradient(circle, #ffffff 0%, #000000 100%)');

    const conic = parseCssGradient('conic-gradient(from 90deg, #ff0000 0%, #0000ff 100%)');
    assert.ok(conic);
    assert.equal(conic.kind, 'conic');
    assert.equal(conic.angle, 90);
    assert.equal(serializeCssGradient(conic), 'conic-gradient(from 90deg, #ff0000 0%, #0000ff 100%)');
  });
});

describe('pcColorTokens canonical token destination & mutation planning', () => {
  it('sanitizes designer labels into clean Paperclip camelCase identifiers', () => {
    assert.equal(sanitizeColorTokenName('Sky Glow'), 'skyGlow');
    assert.equal(sanitizeColorTokenName('brand-500'), 'brand500');
    assert.equal(sanitizeColorTokenName('900 dark'), 'c900Dark');
  });

  it('computes clean relative POSIX imports across nested folders', () => {
    assert.equal(computeRelativePcImportPath('views/Card.pc', 'tokens.pc'), '../tokens.pc');
    assert.equal(computeRelativePcImportPath('Card.pc', 'tokens.pc'), './tokens.pc');
  });

  it('prefers an already-imported color token file and preserves its namespace', () => {
    const iface: PcGraphInterface = {
      entry: 'app.pc',
      target: 'html',
      tokens: [
        {
          name: 'theme-body',
          refPath: 'theme.body',
          file: 'groove-theme.pc',
          category: 'color',
          inferredType: { kind: 'color' },
          value: '#f4a261',
        },
      ],
      components: [],
    };
    const target = resolveCanonicalColorTokenTarget(iface, [], 'app.pc');
    assert.ok(target);
    assert.equal(target.filePath, 'groove-theme.pc');
    assert.equal(target.namespace, 'theme');
    assert.equal(target.needsImport, false);

    const plan = buildSaveColorTokenPlan({
      rawName: 'Sky Glow',
      colorValue: '#38BDF8',
      target,
      iface,
    });
    assert.ok(plan);
    assert.equal(plan.refPath, 'theme.skyGlow');
    assert.equal(plan.varRef, 'var(theme.skyGlow)');
    assert.deepEqual(plan.tokenOp, {
      op: 'addToken',
      name: 'skyGlow',
      isPublic: true,
      value: { kind: 'hexColor', value: '#38bdf8' },
    });
    assert.equal(plan.ensureImportOp, null);
  });

  it('discovers workspace tokens.pc and emits ensureImport when not yet imported', () => {
    const pages: PcPageLike[] = [
      { path: 'views/Home.pc', target: 'html' },
      { path: 'tokens.pc', target: 'any' },
    ];
    const target = resolveCanonicalColorTokenTarget(
      { entry: 'views/Home.pc', target: 'html', tokens: [], components: [] },
      pages,
      'views/Home.pc',
    );
    assert.ok(target);
    assert.equal(target.filePath, 'tokens.pc');
    assert.equal(target.namespace, 'theme');
    assert.equal(target.needsImport, true);
    assert.equal(target.relativeImportPath, '../tokens.pc');

    const plan = buildSaveColorTokenPlan({
      rawName: 'heroGrad',
      colorValue: 'linear-gradient(135deg, #2b2f5c 0%, #14172a 100%)',
      target,
      iface: null,
    });
    assert.ok(plan);
    assert.deepEqual(plan.ensureImportOp, {
      op: 'ensureImport',
      path: '../tokens.pc',
      namespace: 'theme',
    });
    assert.equal(plan.tokenOp.op, 'addToken');
  });
});
