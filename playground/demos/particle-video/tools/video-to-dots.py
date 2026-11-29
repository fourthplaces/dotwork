#!/usr/bin/env python3
"""A video, turned into dots that are FOLLOWED through it. A trial.

    python video-to-dots.py clip.ogv out.js [--dots 6000] [--every 5] [--colours 10] [--all | --people model.onnx]

What it does, in order:
  1. Reads every frame, made smaller.
  2. Finds how the whole picture moved from each frame to the next (the camera), and marks what moved
     differently from that: the things in the picture that are themselves moving. Dots go only there
     (or everywhere, with --all). This did not work on a busy room with a moving camera. With --people, a
     model marks the people in every frame instead, and dots go only on them.
  3. Scatters dots on the first frame and follows each one from frame to frame (Lucas-Kanade). A dot that
     is lost, or drifts off what is moving, ends; its place in the list is given to a new dot somewhere
     that has too few. So dot number 12 is the same bit of the picture for as long as it lives.
  4. Reduces the picture's colours to a few, lifted so that dark clothes still show on a dark ground.
  5. Writes a keyframe every few frames: for each dot, where it is and which colour, and which dots began
     again since the keyframe before (so nothing is drawn as moving from where a dot ended to where one began).

It needs numpy and opencv, and ffmpeg is not needed. Nothing here is part of the engine."""
import sys, json, argparse
import numpy as np, cv2

ap = argparse.ArgumentParser()
ap.add_argument('clip'); ap.add_argument('out')
ap.add_argument('--dots', type=int, default=6000); ap.add_argument('--every', type=int, default=5)
ap.add_argument('--colours', type=int, default=10); ap.add_argument('--width', type=int, default=480)
ap.add_argument('--all', action='store_true', help='dots on the whole picture, not only on what moves')
ap.add_argument('--people', help='a model that marks the people in a picture (u2net_human_seg.onnx); dots go only on them. Needs onnxruntime.')
a = ap.parse_args()
rng = np.random.default_rng(7)

# 1. The frames.
cap = cv2.VideoCapture(a.clip); frames = []
while True:
    ok, f = cap.read()
    if not ok: break
    h, w = f.shape[:2]; frames.append(cv2.resize(f, (a.width, round(h * a.width / w)), interpolation=cv2.INTER_AREA))
fps = cap.get(cv2.CAP_PROP_FPS) or 30
if not frames: sys.exit('No frames could be read from ' + a.clip)
H, W = frames[0].shape[:2]; grey = [cv2.cvtColor(f, cv2.COLOR_BGR2GRAY) for f in frames]
LK = dict(winSize=(21, 21), maxLevel=3, criteria=(cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_COUNT, 30, 0.01))

# 2. What moves apart from the camera. For each frame: line the one before up with it, and see what still differs.
def camera(g0, g1):
    p = cv2.goodFeaturesToTrack(g0, 600, 0.01, 8)
    if p is None: return np.eye(3)
    q, st, _ = cv2.calcOpticalFlowPyrLK(g0, g1, p, None, **LK); keep = st.ravel() == 1
    if keep.sum() < 12: return np.eye(3)
    M, _ = cv2.findHomography(p[keep], q[keep], cv2.RANSAC, 3.0)
    return M if M is not None else np.eye(3)
moving = []
for i in range(len(frames)):
    j = max(0, i - 3) if i >= 3 else min(len(frames) - 1, i + 3)          # compare with a frame a little way off
    lined = cv2.warpPerspective(grey[j], camera(grey[j], grey[i]), (W, H), borderMode=cv2.BORDER_REPLICATE)
    d = cv2.GaussianBlur(cv2.absdiff(lined, grey[i]), (0, 0), 2)
    m = cv2.dilate((d > 14).astype(np.uint8), cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5)))
    moving.append(m)
# Something that moves is still there a moment later even if it pauses: keep each mark for a few frames either side.
held = []
for i in range(len(frames)):
    m = np.zeros((H, W), np.uint8)
    for k in range(max(0, i - 1), min(len(frames), i + 2)): m |= moving[k]
    m = cv2.morphologyEx(m, cv2.MORPH_CLOSE, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (9, 9)))
    held.append(np.ones((H, W), np.uint8) if a.all else m)

# 2b. Or: a model says which part of each frame is people. (u2net_human_seg, from the rembg project.)
if a.people:
    import onnxruntime as ort
    net = ort.InferenceSession(a.people, providers=['CPUExecutionProvider']); name = net.get_inputs()[0].name
    mean, std = np.array([0.485, 0.456, 0.406], np.float32), np.array([0.229, 0.224, 0.225], np.float32)
    held = []
    for f in frames:
        x = cv2.resize(cv2.cvtColor(f, cv2.COLOR_BGR2RGB), (320, 320), interpolation=cv2.INTER_LANCZOS4).astype(np.float32); x = (x / max(1e-6, x.max()) - mean) / std
        y = net.run(None, {name: x.transpose(2, 0, 1)[None]})[0][0, 0]; y = (y - y.min()) / max(1e-6, y.max() - y.min())
        held.append((cv2.resize(y, (W, H), interpolation=cv2.INTER_LINEAR) > 0.5).astype(np.uint8))

# 3. Follow the dots.
def fresh(mask, n, taken=None):
    """n new places on the mask, favouring where there are fewest dots already."""
    ys, xs = np.nonzero(mask)
    if len(xs) == 0: ys, xs = np.nonzero(np.ones_like(mask))
    weight = np.ones(len(xs))
    if taken is not None and len(taken):
        crowd = np.zeros((H // 8 + 1, W // 8 + 1)); np.add.at(crowd, (np.clip(taken[:, 1] // 8, 0, H // 8).astype(int), np.clip(taken[:, 0] // 8, 0, W // 8).astype(int)), 1)
        weight = 1 / (1 + crowd[ys // 8, xs // 8]) ** 2
    pick = rng.choice(len(xs), n, p=weight / weight.sum())
    return np.stack([xs[pick] + rng.random(n), ys[pick] + rng.random(n)], 1).astype(np.float32)

# A dot may stray a little off the mark, and the mark may flicker for a frame or two, before the dot ends.
wide = [np.bitwise_or.reduce(held[max(0, i - 2):i + 3]) for i in range(len(held))]
near = [cv2.dilate(h, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (13, 13))) for h in wide]
N = a.dots; at = fresh(held[0], N); ended = 0; life = np.zeros(N, int)       # life: how many times this place in the list has begun again
hist, lives = [at.copy()], [life.copy()]
for i in range(1, len(frames)):
    nxt, st, _ = cv2.calcOpticalFlowPyrLK(grey[i - 1], grey[i], at.reshape(-1, 1, 2), None, **LK)
    back, st2, _ = cv2.calcOpticalFlowPyrLK(grey[i], grey[i - 1], nxt, None, **LK)
    nxt = nxt.reshape(-1, 2); err = np.linalg.norm(back.reshape(-1, 2) - at, axis=1)
    xi, yi = np.clip(nxt[:, 0], 0, W - 1).astype(int), np.clip(nxt[:, 1], 0, H - 1).astype(int)
    alive = (st.ravel() == 1) & (st2.ravel() == 1) & (err < 2.5) & (nxt[:, 0] >= 0) & (nxt[:, 0] < W) & (nxt[:, 1] >= 0) & (nxt[:, 1] < H) & (near[i][yi, xi] > 0)
    was = at; at = nxt.copy(); lost = np.nonzero(~alive)[0]
    if len(lost):
        # A dot that ends begins again AS NEAR AS IT CAN to where it was, among places that have too few dots.
        # (Begun anywhere, one point in six leapt a quarter of the picture at every keyframe, which is what jarred.)
        spare = fresh(held[i], len(lost) * 5, at[alive]); free = np.ones(len(spare), bool)
        for n in rng.permutation(lost):
            d = np.hypot(spare[:, 0] - was[n, 0], spare[:, 1] - was[n, 1]); d[~free] = 1e9; c = int(np.argmin(d)); free[c] = False; at[n] = spare[c]
        ended += len(lost); life[lost] += 1
    hist.append(at.copy()); lives.append(life.copy())
# Each dot's path is smoothed a little over time, within one life, so that it does not shiver.
hist, lives = np.array(hist), np.array(lives); smooth = np.zeros_like(hist); weight = np.zeros(lives.shape)
for off, w in ((-2, 1), (-1, 2), (0, 3), (1, 2), (2, 1)):
    lo, hi = max(0, -off), len(hist) - max(0, off); same = lives[lo + off:hi + off] == lives[lo:hi]
    smooth[lo:hi] += hist[lo + off:hi + off] * (same * w)[..., None]; weight[lo:hi] += same * w
hist = smooth / weight[..., None]
steps = list(range(0, len(frames), a.every))
keys = [(i, hist[i], [int(v) for v in np.nonzero(lives[i] != lives[steps[n - 1]])[0]] if n else []) for n, i in enumerate(steps)]

# 4. A few colours, taken from where the dots are, and lifted.
def lab_at(i, pts):
    lab = cv2.cvtColor(cv2.GaussianBlur(frames[i], (0, 0), 1.2), cv2.COLOR_BGR2LAB)
    return lab[np.clip(pts[:, 1], 0, H - 1).astype(int), np.clip(pts[:, 0], 0, W - 1).astype(int)].astype(np.float32)
samples = np.concatenate([lab_at(i, p) for i, p, _ in keys[::max(1, len(keys) // 6)]])
_, _, centres = cv2.kmeans(samples, a.colours, None, (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_MAX_ITER, 30, 0.5), 3, cv2.KMEANS_PP_CENTERS)
lo, hi = centres[:, 0].min(), centres[:, 0].max()
shown = centres.copy(); shown[:, 0] = 255 * (0.5 + 0.5 * (shown[:, 0] - lo) / max(1, hi - lo))     # spread from dim to bright, so the darkest thing is a dim colour and not nothing
shown[:, 1:] = 128 + (shown[:, 1:] - 128) * 2.2                                                # and a little more colour
rgb = cv2.cvtColor(np.clip(shown, 0, 255).astype(np.uint8).reshape(1, -1, 3), cv2.COLOR_LAB2RGB).reshape(-1, 3)
palette = ['#%02x%02x%02x' % tuple(int(v) for v in c) for c in rgb]

# 5. The keyframes: for each dot, x and y in the picture (tenths of a pixel) and its colour.
out = []
for i, pts, new in keys:
    lab = lab_at(i, pts); which = np.argmin(((lab[:, None, :] - centres[None]) ** 2).sum(2), 1)
    out.append({'t': round(i / fps, 3), 'x': [int(v) for v in np.round(pts[:, 0] * 10)], 'y': [int(v) for v in np.round(pts[:, 1] * 10)], 'c': [int(v) for v in which], 'new': new})      # new: the dots that began again since the keyframe before
data = {'width': W, 'height': H, 'fps': fps, 'seconds': round(len(frames) / fps, 3), 'dots': N, 'palette': palette, 'keys': out}
with open(a.out, 'w') as f: f.write('// Written by tools/video-to-dots.py. Dots followed through a video: see that file.\nconst PARTICLE_VIDEO = ' + json.dumps(data, separators=(',', ':')) + ';\n')
share = np.mean([h.mean() for h in held])
print(f'{len(frames)} frames at {fps:.2f} a second, {W} by {H}. {N} dots, {len(keys)} keyframes.')
print(f'What moves is {share * 100:.0f}% of the picture. {ended} dots ended and were begun again: {ended / (N * (len(frames) - 1)) * 100:.1f}% of dots each frame.')
