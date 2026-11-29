// Written by an AI from an author's doodle and an earlier AI's reading of it. Then changed by hand, at Craig's word:
// the three birds are taken out (they only drifted by), and the ground and grass are made light (0.35 and 0.4 before).
const DOODLE_SCENE = {
  "label": "An adult and a child stand together on open ground under a big sky",
  "stand": [
    { "id": "adult", "label": "the adult, standing", "model": "adult", "foot": [-0.24, 0.62, 0.8], "height": 0.95 },
    { "id": "child", "label": "the child, standing close beside the adult", "model": "child", "foot": [0.26, 0.62, 0.8], "height": 0.5 }
  ],
  "fly": [],
  "shapes": [
    {
      "id": "open_ground",
      "label": "flat open ground, one field out to the horizon",
      "form": "ground",
      "particles": ["earth", "green"],
      "density": 0.15,
      "at": [0, 0.62, 1.9],
      "size": [5.2, 3.6]
    },
    {
      "id": "short_grass",
      "label": "short grass stirring around their feet",
      "form": "blades",
      "particles": ["green", "leaf"],
      "density": 0.2,
      "at": [0, 0.62, 1.2],
      "size": [3.6, 0.07, 1.6],
      "count": 260
    },
    {
      "id": "cloud_big",
      "label": "the large cloud, drifting slowly to the right",
      "form": "blob",
      "particles": ["snow", "mist"],
      "density": 0.3,
      "at": [-1.05, -0.62, 2.7],
      "size": [1.3, 0.38, 0.6],
      "arrow": { "path": [[-2.9, -0.6, 2.7], [-1.05, -0.62, 2.7], [0.9, -0.6, 2.7], [2.9, -0.62, 2.7]], "speed": 0.03 }
    },
    {
      "id": "cloud_small",
      "label": "the smaller cloud, higher and further off, drifting the same way",
      "form": "blob",
      "particles": ["snow", "mist"],
      "density": 0.3,
      "at": [0.1, -0.82, 3.2],
      "size": [0.85, 0.28, 0.5],
      "arrow": { "path": [[-3.0, -0.8, 3.2], [0.1, -0.82, 3.2], [1.6, -0.8, 3.2], [3.0, -0.82, 3.2]], "speed": 0.022 }
    }
  ]
};
if (typeof module !== 'undefined') module.exports = DOODLE_SCENE;
