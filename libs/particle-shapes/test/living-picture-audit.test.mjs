// The first-render audit (examples/living-painting/audit-picture-book.mjs) on painted-by-hand samples.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { auditPicture } from '../examples/living-painting/audit-picture-book.mjs';

// colourAt takes 960 x 720 page px
function picture(colourAt) {
  const rgb = new Uint8Array(480 * 360 * 3);
  for (let y = 0, o = 0; y < 360; y++)
    for (let x = 0; x < 480; x++, o += 3) rgb.set(colourAt(x * 2, y * 2), o);
  return rgb;
}
const SKY = [90, 140, 210], WHITE = [240, 240, 240], GREEN = [70, 140, 50], SEA = [30, 110, 170], SAND = [180, 150, 90];
const rule = (report, name) => report.checks.find(c => c.rule === name);
const passes = (report, ...names) => {
  for (const name of names) assert.equal(rule(report, name)?.pass, true, `${name}: ${JSON.stringify(rule(report, name))}`);
};
const box = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];

test('a plain scene passes the basics and is flagged as untested for meaning', () => {
  const r = auditPicture(picture((x, y) => (y < 360 ? SKY : GREEN)), { title: 'Plain', kind: 'grass', line: 0.5 });
  assert.equal(r.title, 'Plain');
  assert.ok(r.marks > 1000);
  passes(r, 'finite', 'paint', 'stableKeys');
  assert.equal(r.checks.length, 3);
  assert.ok(r.review.some(s => s.startsWith('no semantic guide')));
  assert.ok(r.review.includes('no named actor masks'));
});

test('anchors hold still; an empty anchor fails occupancy', () => {
  const rgb = picture((x, y) => (y < 360 ? SKY : GREEN)), base = { kind: 'grass', line: 0.5 };
  passes(auditPicture(rgb, { ...base, anchors: [box(100, 400, 300, 600)] }), 'anchorOccupancy', 'anchorDrift');
  const r = auditPicture(rgb, { ...base, anchors: [box(2000, 2000, 2100, 2100)] });
  assert.equal(rule(r, 'anchorOccupancy').pass, false);
});

test('lake water stays in its outline and moves; depth planes are seen', () => {
  const r = auditPicture(picture((x, y) => (y < 360 ? SAND : SEA)), {
    kind: 'stars', line: 0.5, lake: box(-10, 356, 970, 730),
    planes: [{ name: 'far', z: 0.4 }, { name: 'near', z: 0.1, ridge: [[0, 160], [320, 160]] }],
  });
  passes(r, 'lakeContained', 'lakeMoves', 'depth');
});

const DISC = { center: [499, 310], tilt: -0.52, squash: 0.48, spin: -0.067, outer: 590 };
const spiral = disc => auditPicture(picture((x, y) => (y < 360 ? SKY : SAND)), { kind: 'spiral', line: 0.5, disc });

test('a spiral turns the way its spin says, in both halves; a frozen one fails', () => {
  for (const spin of [-0.067, 0.067]) passes(spiral({ ...DISC, spin }), 'finite', 'stableKeys', 'discTurn');
  assert.equal(rule(spiral({ ...DISC, spin: 0 }), 'discTurn').pass, false);
});

test('a disc with no centre is flagged for review, not measured', () => {
  const { center, ...auto } = DISC, r = spiral(auto);
  assert.equal(rule(r, 'discTurn'), undefined);
  assert.ok(r.review.some(s => s.startsWith('disc has no center')));
});

test('a cloud bank travels its own way', () => {
  const rgb = picture((x, y) => (y >= 450 ? GREEN : ((x - 400) / 180) ** 2 + ((y - 180) / 80) ** 2 < 1 ? WHITE : SKY));
  const r = auditPicture(rgb, {
    kind: 'clouds', line: 0.625,
    clouds: { ridge: [[0, 150], [320, 150]], speed: 8, blue: [SKY, SKY, SKY] },
  });
  passes(r, 'finite', 'stableKeys', 'cloudTravel');
});

test('a gull has both parts, and its wing works against its body', () => {
  const rgb = picture((x, y) => (y < 360 ? [225, 225, 220] : GREEN));
  const gull = {
    shoulder: [620, 265], elbow: [586, 184], wrist: [545, 120], tip: [359, 18],
    wing: [[354, 14], [555, 78], [639, 132], [697, 231], [576, 280], [516, 177], [408, 80]],
    body: [[449, 305], [573, 282], [750, 208], [849, 266], [754, 278], [632, 340], [475, 348]],
  };
  const r = auditPicture(rgb, { kind: 'gull', line: 0.5, gull });
  passes(r, 'gullPresence', 'gullArticulates');
  assert.ok(!r.review.some(s => s.startsWith('no semantic guide')));
  const lost = auditPicture(rgb, { kind: 'gull', line: 0.5, gull: { ...gull, wing: box(2000, 2000, 2100, 2100) } });
  assert.equal(rule(lost, 'gullPresence').pass, false);
});

test('a mantle holds at the pin and stirs at the hem', () => {
  const mantle = {
    pin: [156, 431], hem: [[7, 500], [54, 559], [96, 566]], chimney: [851, 330],
    cloak: [[5, 495], [106, 439], [155, 420], [183, 443], [164, 441], [132, 533], [87, 576], [51, 562], [16, 522]],
    figure: [[99, 391], [135, 347], [188, 357], [185, 405], [157, 421], [115, 418]],
    smoke: [[840, 329], [821, 263], [871, 225], [905, 216], [863, 328]],
  };
  const r = auditPicture(picture((x, y) => (y < 360 ? SKY : GREEN)), { kind: 'grass', line: 0.5, mantle });
  passes(r, 'mantlePresence', 'mantleHemMoves', 'mantlePinHolds');
});

test('a pond has its leaf and changing water', () => {
  const rgb = picture(() => SEA), pond = { center: [473, 379], leaf: box(300, 300, 650, 460) };
  passes(auditPicture(rgb, { kind: 'leaf', line: 0.1, pond }), 'pondLeaf', 'pondWaterChanges');
  const bare = auditPicture(rgb, { kind: 'leaf', line: 0.1, pond: { center: [473, 379] } });
  assert.equal(rule(bare, 'pondLeaf').pass, false);
});

test('rainbow droplets change pigment; an arc over nothing is flagged', () => {
  const rgb = picture((x, y) => (y < 360 ? SKY : GREEN)), ridge = [[0, 360], [960, 360]];
  const rainbow = { arc: [[110, 340], [300, 160], [500, 90], [700, 160], [900, 340]], ridge, width: 105 };
  passes(auditPicture(rgb, { kind: 'grass', line: 0.5, rainbow }), 'rainbowPigment');
  const away = { arc: [[2000, 100], [2200, 100]], ridge };
  const r = auditPicture(rgb, { kind: 'grass', line: 0.5, rainbow: away });
  assert.ok(r.review.includes('rainbow: no pigmented droplets'));
});

test('a guided breaker moves its water and crest, holding its rocks; a powerless one fails', () => {
  const rgb = picture((x, y) => (y < 330 ? SKY : SEA));
  const surf = {
    water: box(0, 330, 960, 720), rocks: [box(100, 550, 220, 650)],
    crest: [[0, 250], [960, 250]], toe: [[0, 430], [960, 430]], period: 8.8, power: 1,
  };
  const r = auditPicture(rgb, { kind: 'sea', line: 0.46, surf });
  passes(r, 'finite', 'stableKeys', 'surfWaterMoves', 'surfRocksHold', 'surfCrestBreaks');
  assert.ok(!r.review.includes('no named actor masks'));
  assert.ok(!r.review.some(s => s.startsWith('no semantic guide') || s.startsWith('water found by colour')));
  const still = auditPicture(rgb, { kind: 'sea', line: 0.46, surf: { ...surf, power: 0 } });
  assert.equal(rule(still, 'surfWaterMoves').pass, false);
  assert.equal(rule(still, 'surfCrestBreaks').pass, false);
  passes(still, 'surfRocksHold');
});

test('a guided river runs downstream', () => {
  const banks = [[360, 400, 560], [720, 220, 740]];
  const rgb = picture((x, y) => (y < 360 ? SKY : Math.abs(x - 480) < 80 + (y - 360) / 2 ? SEA : GREEN));
  passes(auditPicture(rgb, { kind: 'river', line: 0.5, banks }), 'riverGuide', 'riverDownstream');
});
