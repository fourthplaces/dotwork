// Written by an AI that was shown one picture, the list of particles, and the six forms. Not edited by hand.
// The picture was a generated meadow: a hare on bare earth, a small fire, grass, a sliver of water, pale sky.
const PICTURE_SCENE = {
 "label": "Hare by a small fire on a grassy bank",
 "shapes": [
 {
  "id": "far_bank",
  "label": "low green rise far off on the left",
  "form": "mound",
  "at": [
   -1.9,
   0.62,
   3.2
  ],
  "size": [
   2.6,
   0.22,
   1.0
  ],
  "peaks": [
   [
    -0.2,
    0.8,
    0.9
   ]
  ],
  "particles": [
   "green"
  ],
  "density": 0.35
 },
 {
  "id": "cloud",
  "label": "small soft cloud",
  "form": "blob",
  "at": [
   -0.45,
   -0.75,
   3.5
  ],
  "size": [
   1.0,
   0.3,
   0.5
  ],
  "particles": [
   "snow"
  ],
  "density": 0.4
 },
 {
  "id": "grass_back",
  "label": "grass tufts behind the hare",
  "form": "blades",
  "at": [
   0.2,
   0.62,
   0.55
  ],
  "size": [
   3.0,
   0.16,
   0.5
  ],
  "count": 260,
  "particles": [
   "green"
  ],
  "density": 0.8
 },
 {
  "id": "dirt_patch",
  "label": "bare earth the hare sits on",
  "form": "mound",
  "at": [
   0.0,
   0.62,
   0.0
  ],
  "size": [
   1.5,
   0.07,
   0.7
  ],
  "peaks": [
   [
    0.2,
    0.9,
    0.8
   ]
  ],
  "particles": [
   "dark_fur"
  ],
  "density": 0.9
 },
 {
  "id": "hare_body",
  "label": "hare's upright body",
  "form": "blob",
  "at": [
   -0.08,
   0.36,
   0.0
  ],
  "size": [
   0.3,
   0.5,
   0.3
  ],
  "particles": [
   "fur"
  ],
  "density": 1
 },
 {
  "id": "hare_head",
  "label": "hare's head, turned right",
  "form": "blob",
  "at": [
   -0.02,
   0.04,
   0.0
  ],
  "size": [
   0.19,
   0.15,
   0.15
  ],
  "particles": [
   "fur"
  ],
  "density": 1
 },
 {
  "id": "hare_ear_left",
  "label": "upright ear",
  "form": "column",
  "from": [
   -0.1,
   -0.02,
   0.0
  ],
  "to": [
   -0.15,
   -0.24,
   0.0
  ],
  "width": 0.05,
  "particles": [
   "fur"
  ],
  "density": 1
 },
 {
  "id": "hare_ear_right",
  "label": "second ear behind",
  "form": "column",
  "from": [
   -0.06,
   -0.03,
   0.04
  ],
  "to": [
   -0.05,
   -0.23,
   0.05
  ],
  "width": 0.04,
  "particles": [
   "dark_fur"
  ],
  "density": 1
 },
 {
  "id": "fire_log_left",
  "label": "stick lying toward the left",
  "form": "column",
  "from": [
   0.12,
   0.56,
   -0.28
  ],
  "to": [
   0.5,
   0.52,
   -0.25
  ],
  "width": 0.05,
  "particles": [
   "dark_fur"
  ],
  "density": 1
 },
 {
  "id": "fire_log_right",
  "label": "stick lying toward the right",
  "form": "column",
  "from": [
   0.48,
   0.5,
   -0.25
  ],
  "to": [
   0.95,
   0.58,
   -0.3
  ],
  "width": 0.05,
  "particles": [
   "fur"
  ],
  "density": 1
 },
 {
  "id": "flame",
  "label": "small flame rising",
  "form": "band",
  "path": [
   [
    0.5,
    0.52,
    -0.27
   ],
   [
    0.47,
    0.42,
    -0.27
   ],
   [
    0.5,
    0.33,
    -0.27
   ],
   [
    0.48,
    0.25,
    -0.27
   ]
  ],
  "width": 0.13,
  "thickness": 0.08,
  "particles": [
   "ember",
   "gold"
  ],
  "top": {
   "particle": 1,
   "above": 0.55
  },
  "density": 0.6,
  "arrow": {
   "speed": 0.5
  }
 },
 {
  "id": "grass_right",
  "label": "taller grass on the right",
  "form": "blades",
  "at": [
   1.1,
   0.62,
   0.25
  ],
  "size": [
   0.9,
   0.22,
   0.5
  ],
  "count": 160,
  "particles": [
   "green"
  ],
  "density": 0.8
 },
 {
  "id": "grass_front",
  "label": "thick near grass on the bank",
  "form": "blades",
  "at": [
   0.25,
   0.62,
   -0.55
  ],
  "size": [
   2.6,
   0.24,
   0.35
  ],
  "count": 420,
  "particles": [
   "green",
   "leaf"
  ],
  "density": 0.9
 },
 {
  "id": "stream",
  "label": "water at the near left corner",
  "form": "band",
  "path": [
   [
    -1.5,
    0.64,
    -0.6
   ],
   [
    -1.1,
    0.64,
    -0.68
   ],
   [
    -0.6,
    0.64,
    -0.75
   ]
  ],
  "width": 0.4,
  "thickness": 0.03,
  "particles": [
   "water"
  ],
  "density": 0.6,
  "arrow": {
   "speed": 0.15
  }
 }
 ]
};
if (typeof module !== 'undefined') module.exports = PICTURE_SCENE;
