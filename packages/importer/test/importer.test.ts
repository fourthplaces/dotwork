import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createCanvas } from '@napi-rs/canvas';
import { linesFrom, mendTitle, traceSketch } from '../src/index.ts';

const rows = (texts: string[], gap = 20) => texts.map((text, i) => ({ y: 800 - i * gap, h: 12, text }));

test('prose is rejoined across rows and split into sentences', () => {
  const lines = linesFrom(rows(['Who Goes There?', 'We have painted in Floating Leaf. Some people call this place the', 'river or the sea. I like to call this place Floating Leaf.']));
  assert.deepEqual(lines, ['Who Goes There?', 'We have painted in Floating Leaf.', 'Some people call this place the river or the sea.', 'I like to call this place Floating Leaf.']);
});

test('verse keeps the author\'s line breaks', () => {
  const lines = linesFrom(rows(['Welcome', 'Something in you knows', 'Beyond who you think you are', 'A deeper truth inside']));
  assert.deepEqual(lines, ['Welcome', 'Something in you knows', 'Beyond who you think you are', 'A deeper truth inside']);
});

test('a heading that lost joined letters is mended from the document\'s own words', () => {
  assert.equal(mendTitle('Source Of Su ering', 'The root of suffering is resistance.'), 'Source Of Suffering');
  assert.equal(mendTitle('No Self', 'Nothing here to mend.'), 'No Self');
});

test('a sketch is traced into layers: colour, filled areas and lines', async () => {
  const c = createCanvas(300, 300), g = c.getContext('2d');
  g.fillStyle = '#fff'; g.fillRect(0, 0, 300, 300);
  g.strokeStyle = '#f2d21b'; g.lineWidth = 26; g.beginPath(); g.arc(150, 150, 110, 0, Math.PI * 2); g.stroke();     // a yellow ring
  g.fillStyle = '#000'; g.beginPath(); g.arc(150, 150, 40, 0, Math.PI * 2); g.fill();                                // a filled disc
  g.strokeStyle = '#000'; g.lineWidth = 2; g.beginPath(); g.moveTo(20, 20); g.lineTo(280, 30); g.stroke();           // a thin line
  const scene = await traceSketch(new Uint8Array(c.toBuffer('image/png')));
  assert.deepEqual(scene.layers.map((l) => l.kind).sort(), ['fill', 'lines', 'wash']);
  for (const layer of scene.layers) {
    assert.ok(layer.points.length > 100, layer.id + ' has points');
    assert.ok(layer.points.every((v) => v >= -1.01 && v <= 1.01), layer.id + ' fits inside the picture');
  }
  assert.equal(scene.layers.find((l) => l.kind === 'wash')!.color, 'spectrum');
});
