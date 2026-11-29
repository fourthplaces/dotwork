// Written by hand at Craig's word: two people standing in front of each other, each inside a hollow sphere.
// The two spheres overlap, and inside the overlap there is a third, smaller hollow sphere.
// The two people are two different models, a woman and a man, each turned to face the other. "turn" is about the upright, in radians.
// "tight" keeps a faint shape's particles on its surface; without it, a less dense shape spreads out.
// The numbers: the people stand 1.0 apart; each sphere is 1.5 across, centred on its person; so the overlap is 0.5 wide,
// and the sphere within it is 0.5 across and just fits.
const TWO_PEOPLE_SCENE = {
  "label": "Two people, each in a sphere, and a sphere where they overlap",
  "stand": [
    { "id": "person_left", "label": "the woman on the left, facing right", "model": "woman", "foot": [-0.5, 0.62, 0.5], "height": 0.9, "density": 3, "turn": 1.5708 },
    { "id": "person_right", "label": "the man on the right, facing left", "model": "man", "foot": [0.5, 0.62, 0.5], "height": 0.97, "density": 3, "turn": -1.5708 }
  ],
  "fly": [],
  "shapes": [
    { "id": "sphere_left", "label": "the hollow sphere around the person on the left", "form": "shell", "particles": ["water"], "density": 0.08, "tight": true, "at": [-0.5, 0.145, 0.5], "size": [1.5, 1.5, 1.5] },
    { "id": "sphere_right", "label": "the hollow sphere around the person on the right", "form": "shell", "particles": ["rose"], "density": 0.08, "tight": true, "at": [0.5, 0.145, 0.5], "size": [1.5, 1.5, 1.5] },
    { "id": "sphere_between", "label": "the hollow sphere inside the overlap", "form": "shell", "particles": ["gold"], "density": 0.3, "tight": true, "at": [0, 0.145, 0.5], "size": [0.5, 0.5, 0.5] }
  ]
};
if (typeof module !== 'undefined') module.exports = TWO_PEOPLE_SCENE;
