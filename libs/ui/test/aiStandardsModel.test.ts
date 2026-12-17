import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  AI_STANDARD_ROWS,
  DEFAULT_AI_STANDARDS,
  cycleReadabilityPolicy,
  filterStandardRows,
  formatReadabilityLabel,
  formatStandardsToml,
} from '../src/views/modals/aiStandardsModel.ts';
import {
  apcaContrastLc,
  buildAaCurvePath,
  hsvaToRgba,
  snapHsvaValueToContrast,
  wcagContrastRatio,
} from '../src/primitives/ColorMath.ts';

describe('aiStandardsModel', () => {
  it('cycles readability policies cleanly and formats display labels', () => {
    assert.equal(formatReadabilityLabel('off'), 'Off');
    assert.equal(formatReadabilityLabel('wcag-aa'), 'AA');
    assert.equal(formatReadabilityLabel('wcag-aa+apca'), 'AA+');
    assert.equal(formatReadabilityLabel('apca'), 'APCA');
    assert.equal(formatReadabilityLabel('wcag-aaa'), 'AAA');

    assert.equal(cycleReadabilityPolicy('off'), 'wcag-aa');
    assert.equal(cycleReadabilityPolicy('wcag-aa'), 'wcag-aa+apca');
    assert.equal(cycleReadabilityPolicy('wcag-aa+apca'), 'wcag-aaa');
    assert.equal(cycleReadabilityPolicy('wcag-aaa'), 'off');
  });

  it('serializes AI Standards knobs into canonical [paperclip.lint] TOML', () => {
    const defaultToml = formatStandardsToml(DEFAULT_AI_STANDARDS);
    assert.ok(defaultToml.includes('[paperclip.lint]'));
    assert.ok(defaultToml.includes('preset = "recommended"'));
    assert.ok(defaultToml.includes('contrast_policy = "wcag-aa+apca"'));
    assert.ok(defaultToml.includes('"taste-no-emoji-icons" = "warn"'));
    assert.ok(!defaultToml.includes('require_logical_properties'));

    const customToml = formatStandardsToml({
      posture: 'strict',
      readability: 'wcag-aaa',
      mediaScrims: false,
      focusErgonomics: false,
      opticalCraft: true,
      tokensAndRestraint: false,
      rtlAndStress: true,
    });
    assert.ok(customToml.includes('preset = "strict"'));
    assert.ok(customToml.includes('contrast_policy = "wcag-aaa"'));
    assert.ok(customToml.includes('require_logical_properties = true'));
    assert.ok(customToml.includes('"a11y-rendered-contrast" = "off"'));
    assert.ok(customToml.includes('"html-focus-visible" = "off"'));
    assert.ok(customToml.includes('"html-icon-button-label" = "off"'));
    assert.ok(customToml.includes('"optical-concentric-radius" = "warn"'));
    assert.ok(customToml.includes('"no-magic-color" = "off"'));
  });

  it('filters standard rows iOS-style on specific terms while keeping broad triggers open', () => {
    const broad = filterStandardRows(AI_STANDARD_ROWS, 'a11y');
    assert.equal(broad.isFiltered, false);
    assert.equal(broad.rows.length, AI_STANDARD_ROWS.length);

    const specific = filterStandardRows(AI_STANDARD_ROWS, 'a11y scrim');
    assert.equal(specific.isFiltered, true);
    assert.deepEqual(
      specific.rows.map((r) => r.key),
      ['mediaScrims'],
    );

    const unmatched = filterStandardRows(AI_STANDARD_ROWS, 'zzzzunknown');
    assert.equal(unmatched.isFiltered, false);
    assert.equal(unmatched.rows.length, AI_STANDARD_ROWS.length);
  });
});

describe('ColorMath readability helpers', () => {
  const darkBg = { r: 21, g: 25, b: 32, a: 1 };
  const lightBg = { r: 248, g: 250, b: 252, a: 1 };
  const white = { r: 255, g: 255, b: 255, a: 1 };
  const black = { r: 0, g: 0, b: 0, a: 1 };

  it('computes accurate WCAG contrast ratios and APCA signed Lc polarity', () => {
    assert.ok(Math.abs(wcagContrastRatio(white, black) - 21) < 0.05);
    assert.ok(Math.abs(wcagContrastRatio(darkBg, darkBg) - 1) < 0.01);

    // Dark text on light background -> positive Lc; light text on dark background -> negative Lc
    assert.ok(apcaContrastLc(black, lightBg) > 95);
    assert.ok(apcaContrastLc(white, darkBg) < -95);
  });

  it('generates a valid SVG iso-contrast curve and snaps low-contrast colors onto AA+', () => {
    const path = buildAaCurvePath(210, darkBg, 4.5);
    assert.ok(path.startsWith('M '));
    assert.ok(path.includes(' L '));

    const lowContrastHsv = { h: 210, s: 0.4, v: 0.25, a: 1 };
    assert.ok(wcagContrastRatio(hsvaToRgba(lowContrastHsv), darkBg) < 4.5);

    const snappedV = snapHsvaValueToContrast(lowContrastHsv, darkBg, 4.6);
    assert.ok(snappedV > lowContrastHsv.v);
    assert.ok(wcagContrastRatio(hsvaToRgba({ ...lowContrastHsv, v: snappedV }), darkBg) >= 4.6);
  });
});
