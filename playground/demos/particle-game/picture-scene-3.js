// Written by an AI shown one picture and told to interpret it for the engine, with the main subject sized. Not edited by hand.
const PICTURE_SCENE_3 = {
  "label": "A hare sitting up in a meadow beside a small fire, a stream running past",
  "hare": { "foot": [-0.15, 0.62, 0.6], "height": 0.9, "in_picture": [0.385, 0.39, 0.565, 0.74] },
  "shapes": [
    {
      "id": "meadow",
      "label": "one field of grass under and around everything",
      "form": "blades",
      "particles": ["green", "leaf"],
      "density": 0.6,
      "at": [0.2, 0.62, 1.3],
      "size": [3.2, 0.16, 2.3],
      "count": 1200
    },
    {
      "id": "stream",
      "label": "the stream, coming down the left side and running across the front",
      "form": "band",
      "particles": ["water"],
      "density": 0.6,
      "path": [[-1.75, 0.64, 2.5], [-1.65, 0.64, 1.3], [-1.3, 0.64, 0.35], [-0.4, 0.64, -0.08], [0.7, 0.64, -0.12], [1.9, 0.64, 0.0]],
      "width": 0.4,
      "thickness": 0.05,
      "arrow": { "speed": 0.25 }
    },
    {
      "id": "log_one",
      "label": "a log of the fire, lying left to right",
      "form": "column",
      "particles": ["dark_fur", "earth"],
      "density": 1,
      "from": [0.5, 0.6, 0.2],
      "to": [1.1, 0.56, 0.42],
      "width": 0.09
    },
    {
      "id": "log_two",
      "label": "a second log, crossing the first",
      "form": "column",
      "particles": ["dark_fur", "earth"],
      "density": 1,
      "from": [1.05, 0.6, 0.18],
      "to": [0.58, 0.56, 0.46],
      "width": 0.09
    },
    {
      "id": "embers",
      "label": "the glowing bed where the logs cross",
      "form": "blob",
      "particles": ["ember"],
      "density": 0.9,
      "at": [0.8, 0.56, 0.32],
      "size": [0.3, 0.12, 0.26]
    },
    {
      "id": "flame",
      "label": "the flame, rising",
      "form": "band",
      "particles": ["gold", "ember"],
      "density": 0.55,
      "path": [[0.8, 0.56, 0.32], [0.76, 0.4, 0.32], [0.84, 0.25, 0.32], [0.79, 0.1, 0.32]],
      "width": 0.22,
      "thickness": 0.16,
      "arrow": { "speed": 0.3 },
      "top": { "particle": 1, "above": 0.6 }
    },
    {
      "id": "smoke",
      "label": "thin smoke leaving the flame and leaning with the wind",
      "form": "band",
      "particles": ["mist"],
      "density": 0.15,
      "path": [[0.79, 0.12, 0.32], [0.86, -0.1, 0.4], [1.05, -0.3, 0.55], [1.35, -0.5, 0.75]],
      "width": 0.28,
      "thickness": 0.22,
      "arrow": { "speed": 0.15 }
    },
    {
      "id": "breeze",
      "label": "a breeze passing low over the grass behind the hare",
      "form": "band",
      "particles": ["snow"],
      "density": 0.12,
      "path": [[-1.6, 0.4, 1.5], [-0.5, 0.34, 1.6], [0.6, 0.42, 1.5], [1.7, 0.36, 1.6]],
      "width": 0.45,
      "thickness": 0.14,
      "arrow": { "speed": 0.35 }
    },
    {
      "id": "cloud",
      "label": "one small cloud drifting across the far sky",
      "form": "blob",
      "particles": ["snow", "mist"],
      "density": 0.3,
      "at": [0.4, -0.5, 2.8],
      "size": [1.2, 0.34, 0.6],
      "arrow": { "path": [[-1.9, -0.48, 2.8], [0.2, -0.54, 2.8], [2.2, -0.48, 2.8]], "speed": 0.05 }
    }
  ]
};
if (typeof module !== 'undefined') module.exports = PICTURE_SCENE_3;
