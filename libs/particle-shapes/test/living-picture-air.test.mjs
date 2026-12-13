import test from "node:test";
import assert from "node:assert/strict";
import { pictureField } from "../examples/living-painting/picture-field.js";
import { layeredPicture } from "../examples/living-painting/picture-depth.js";
import { CLOUD, SKYBED } from "../examples/living-painting/picture-clouds.js";

/** blue sky with two white cloud banks, over green land */
function picture() {
  const rgb = new Uint8Array(480 * 360 * 3);
  for (let y = 0, o = 0; y < 360; y++)
    for (let x = 0; x < 480; x++, o += 3) {
      const cloud = ((x - 130) / 80) ** 2 + ((y - 80) / 40) ** 2 < 1 || ((x - 350) / 70) ** 2 + ((y - 110) / 35) ** 2 < 1;
      rgb.set(y >= 225 ? [80, 130, 60] : cloud ? [238, 236, 232] : [90, 150, 220], o);
    }
  return rgb;
}
const spec = {
  kind: "clouds",
  line: 0.625,
  clouds: {
    ridge: [[0, 150], [320, 150]],
    blue: [[70, 130, 210], [100, 160, 225], [150, 195, 235]],
    speed: 8,
    physics: {},
  },
};

/** a copy of everything the frame says of each mark */
function snapshot(frame) {
  const marks = [];
  for (let i = 0; i < frame.n; i++) {
    const { now } = frame;
    marks.push({
      path: Array.from(frame.path.subarray(i * 6, i * 6 + 6)),
      key: frame.keys[i],
      long: frame.long[i],
      look: [now.r[i], now.g[i], now.b[i], now.size[i], now.z[i]],
      seen: now.seen[i],
    });
  }
  return marks;
}

test("Air, Drift and Solo change only how the cloud layer shows", () => {
  const rgb = picture(), field = pictureField(rgb, spec), control = pictureField(rgb, spec), { roles } = field;
  const clouds = [], others = [];
  roles.forEach((role, i) => (role === CLOUD ? clouds : others).push(i));
  assert.ok(clouds.length > 0 && roles.includes(SKYBED));

  field.frame(0);
  control.frame(0);
  const air = snapshot(field.frame(8));
  assert.equal(air.length, roles.length);

  field.setCloudMode("drift");
  const drift = snapshot(field.frame(8));
  assert.equal(drift.length, air.length);
  for (const i of others) assert.deepEqual(drift[i], air[i]);
  for (const i of clouds) assert.equal(drift[i].key, air[i].key);
  assert.ok(clouds.some(i => drift[i].path.some((v, j) => Math.abs(v - air[i].path[j]) > 1e-4)));

  field.setCloudMode("solo");
  const solo = snapshot(field.frame(8));
  for (const i of others) assert.deepEqual(solo[i], { ...air[i], seen: 0 });
  for (const i of clouds) assert.deepEqual(solo[i], air[i]);

  field.setCloudMode("air");
  assert.deepEqual(snapshot(field.frame(8)), air);

  // (the air keeps stepping while drift is shown)
  control.frame(8);
  field.setCloudMode("drift");
  field.frame(10);
  control.frame(10);
  field.setCloudMode("air");
  assert.deepEqual(snapshot(field.frame(12)), snapshot(control.frame(12)));
});

test("the layered picture passes the cloud mode through", () => {
  const scene = pictureField(picture(), spec), layered = layeredPicture(scene, spec);
  layered.setCloudMode("solo");
  const frame = layered.frame(1, false, "still");
  let shownClouds = 0, shownOthers = 0;
  // (the camera may reorder marks: a cloud's depth is its own)
  for (let i = 0; i < frame.n; i++)
    if (frame.now.seen[i] > 0) Math.abs(frame.now.z[i] - 0.38) < 1e-6 ? shownClouds++ : shownOthers++;
  assert.ok(shownClouds > 0);
  assert.equal(shownOthers, 0);
});
