#!/bin/sh
# Doodle -> image -> 3D model, and image -> layers.
#   1. Stability AI "Control: Sketch" turns rabbit-doodle.png into a picture.
#   2. Stability AI "Stable Fast 3D" turns the picture into a 3D model (.glb).
#   3. fal.ai's Qwen-Image-Layered takes the picture apart into transparent layers.
# Usage:
#   STABILITY_API_KEY=sk-... FAL_KEY=... ./run.sh [strength] [layers]
# Keys are read from the environment and are never written to a file.
# Results go in ./out/. Leave FAL_KEY unset to skip step 3.
set -e
cd "$(dirname "$0")"
: "${STABILITY_API_KEY:?Set STABILITY_API_KEY first}"
STRENGTH="${1:-0.7}"; LAYERS="${2:-4}"
mkdir -p out
IMG="out/rabbit-$STRENGTH.png"

echo "1. Doodle to image (strength $STRENGTH)..."
CODE=$(curl -sS -m 120 -o "$IMG" -w "%{http_code}" \
  https://api.stability.ai/v2beta/stable-image/control/sketch \
  -H "authorization: Bearer $STABILITY_API_KEY" -H "accept: image/*" \
  -F image=@rabbit-doodle.png \
  -F "prompt=a photorealistic wild rabbit sitting in profile facing right, full body, soft natural fur, plain pure white background, studio photograph" \
  -F control_strength="$STRENGTH" -F output_format=png)
if [ "$CODE" != "200" ]; then echo "   failed with $CODE:"; cat "$IMG"; echo; rm -f "$IMG"; exit 1; fi
echo "   wrote $IMG"

echo "2. Image to 3D model..."
GLB="out/rabbit-$STRENGTH.glb"
CODE=$(curl -sS -m 180 -o "$GLB" -w "%{http_code}" \
  https://api.stability.ai/v2beta/3d/stable-fast-3d \
  -H "authorization: Bearer $STABILITY_API_KEY" \
  -F image=@"$IMG" -F texture_resolution=1024 -F foreground_ratio=0.85)
if [ "$CODE" != "200" ]; then echo "   failed with $CODE:"; cat "$GLB"; echo; rm -f "$GLB"; else echo "   wrote $GLB"; fi

if [ -z "$FAL_KEY" ]; then echo "FAL_KEY not set; skipping the layers."; exit 0; fi

echo "3. Image to $LAYERS layers..."
python3 - "$IMG" "$LAYERS" > out/request.json <<'PY'
import base64, json, sys
data = base64.b64encode(open(sys.argv[1], 'rb').read()).decode()
print(json.dumps({"image_url": "data:image/png;base64," + data, "num_layers": int(sys.argv[2]), "prompt": "a rabbit on a white background"}))
PY
CODE=$(curl -sS -m 300 -o out/layers.json -w "%{http_code}" \
  https://fal.run/fal-ai/qwen-image-layered \
  -H "Authorization: Key $FAL_KEY" -H "Content-Type: application/json" \
  --data @out/request.json)
rm -f out/request.json
if [ "$CODE" != "200" ]; then echo "   failed with $CODE:"; cat out/layers.json; echo; exit 1; fi
python3 - "$STRENGTH" <<'PY'
import json, sys, urllib.request
d = json.load(open('out/layers.json'))
for i, im in enumerate(d.get('images', [])):
    name = 'out/rabbit-%s-layer-%d.png' % (sys.argv[1], i)
    urllib.request.urlretrieve(im['url'], name)
    print('   wrote', name)
PY
echo "Done."
