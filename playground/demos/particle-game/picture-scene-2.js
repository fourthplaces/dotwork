// Written by an AI shown one picture and told to interpret it for the engine, not copy it. Not edited by hand.
const PICTURE_SCENE_2 = {
  "label": "A hare sitting by a small fire in a meadow, a stream running past in front",
  "hare": { "foot": [-0.15, 0.62, 0.6], "height": 0.55, "in_picture": [0.39, 0.39, 0.57, 0.74] },
  "shapes": [
    {
      "id": "meadow",
      "label": "one unbroken field of grass from the stream bank to the horizon",
      "form": "ground",
      "particles": ["green", "leaf"],
      "density": 0.7,
      "at": [0, 0.62, 1.6],
      "size": [4.4, 3.7]
    },
    {
      "id": "meadow_blades",
      "label": "short grass standing all over the meadow",
      "form": "blades",
      "particles": ["green", "leaf"],
      "density": 0.6,
      "at": [0, 0.62, 1.5],
      "size": [3.8, 0.1, 2.4],
      "count": 520
    },
    {
      "id": "bank_grass",
      "label": "taller grass along the stream bank, in front of the hare and the fire",
      "form": "blades",
      "particles": ["green", "leaf"],
      "density": 0.8,
      "at": [0, 0.62, 0.0],
      "size": [3.8, 0.2, 0.45],
      "count": 300
    },
    {
      "id": "bare_earth",
      "label": "a small scrape of bare soil where the hare sits and the fire burns, lying on top of the grass",
      "form": "ground",
      "particles": ["earth", "dark_fur"],
      "density": 0.7,
      "at": [0.2, 0.615, 0.5],
      "size": [1.1, 0.4]
    },
    {
      "id": "stream",
      "label": "a stream running the whole way across the foreground, left to right",
      "form": "band",
      "particles": ["water", "mist"],
      "density": 0.6,
      "path": [[-2.1, 0.65, -0.4], [-1.0, 0.65, -0.55], [0.1, 0.65, -0.42], [1.1, 0.65, -0.55], [2.1, 0.65, -0.4]],
      "width": 0.42,
      "thickness": 0.05,
      "arrow": { "speed": 0.25 }
    },
    {
      "id": "log_a",
      "label": "a thick fire log lying on the ground",
      "form": "column",
      "particles": ["dark_fur", "earth"],
      "density": 1,
      "from": [0.38, 0.59, 0.38],
      "to": [0.95, 0.59, 0.5],
      "width": 0.08
    },
    {
      "id": "log_b",
      "label": "a second log crossing the first",
      "form": "column",
      "particles": ["dark_fur", "earth"],
      "density": 1,
      "from": [0.5, 0.59, 0.25],
      "to": [0.8, 0.57, 0.62],
      "width": 0.08
    },
    {
      "id": "embers",
      "label": "the glowing bed of the fire",
      "form": "blob",
      "particles": ["ember", "rose"],
      "density": 1,
      "at": [0.65, 0.56, 0.44],
      "size": [0.26, 0.1, 0.2]
    },
    {
      "id": "flame",
      "label": "the flame rising from the logs, orange below and yellow at the tip",
      "form": "band",
      "particles": ["ember", "gold"],
      "density": 0.9,
      "path": [[0.65, 0.56, 0.44], [0.62, 0.44, 0.44], [0.68, 0.32, 0.44], [0.64, 0.2, 0.44]],
      "width": 0.18,
      "thickness": 0.14,
      "arrow": { "speed": 0.35 },
      "top": { "particle": 1, "above": 0.55 }
    },
    {
      "id": "smoke",
      "label": "thin smoke lifting off the flame and leaning away on the breeze",
      "form": "band",
      "particles": ["mist"],
      "density": 0.15,
      "path": [[0.64, 0.2, 0.44], [0.72, -0.05, 0.5], [0.95, -0.3, 0.65], [1.35, -0.5, 0.9]],
      "width": 0.3,
      "thickness": 0.25,
      "arrow": { "speed": 0.14 }
    },
    {
      "id": "breeze",
      "label": "a faint breeze crossing the meadow behind the hare",
      "form": "band",
      "particles": ["mist", "leaf"],
      "density": 0.15,
      "path": [[-2.0, 0.42, 1.5], [-0.7, 0.36, 1.7], [0.6, 0.44, 1.5], [2.0, 0.38, 1.7]],
      "width": 0.6,
      "thickness": 0.22,
      "arrow": { "speed": 0.18 }
    },
    {
      "id": "far_rise",
      "label": "a low green rise along the horizon",
      "form": "mound",
      "particles": ["pine", "leaf"],
      "density": 0.5,
      "at": [0, 0.62, 3.4],
      "size": [5.0, 0.3, 0.6],
      "peaks": [[-0.7, 0.9, 0.5], [0.1, 0.5, 0.6], [0.75, 0.75, 0.45]]
    },
    {
      "id": "cloud",
      "label": "one soft cloud drifting slowly across the sky",
      "form": "blob",
      "particles": ["snow", "mist"],
      "density": 0.3,
      "at": [-0.3, -0.42, 3.0],
      "size": [1.2, 0.3, 0.5],
      "arrow": { "path": [[-2.0, -0.4, 3.0], [-0.3, -0.44, 3.0], [2.0, -0.4, 3.0]], "speed": 0.04 }
    }
  ]
};
if (typeof module !== 'undefined') module.exports = PICTURE_SCENE_2;
