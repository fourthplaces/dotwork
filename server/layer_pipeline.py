#!/usr/bin/env python3
"""Dotwork — Illustration -> Layered 3D RGBA Decomposition & Entity Regeneration Pipeline.

Turns any flat illustration into semantic, transparent RGBA layers + a continuous 3D depth map,
so @dotwork/particle-shapes renders true 3D living entities instead of a single flat dot image.

Pluggable provider chain (highest fidelity available automatically):
  1. fal.ai (`FAL_KEY`): Qwen-Image-Layered (`fal-ai/qwen-image-layered`) + Depth Anything V2 (`fal-ai/imageutils/depth`)
  2. Replicate (`REPLICATE_API_TOKEN`): `qwen/qwen-image-layered` + `chenxwh/depth-anything-v2`
  3. Local Apple Silicon (`apple-vision`, macOS built-in):
       - Vision `VNGenerateForegroundInstanceMaskRequest` for pixel-accurate RGBA foreground instances
       - Multi-scale CoreImage inpainting behind foreground masks (no black holes when subjects move)
       - Atmospheric glow/starlight separation + continuous 3D depth relief map
  + Vision LLM choreography (Claude / Gemini from designer_backend) to name each layer cleanly
    and assign alive @dotwork/particle-shapes motion (flows, depth, dot budget, brush).

All generated assets are cached under gitignored `data/layered-cache/` and served at `/layered/`.
"""

import base64
import hashlib
import json
import math
import os
import re
import struct
import subprocess
import time
import urllib.error
import urllib.request
import uuid
import zlib
from pathlib import Path

import numpy as np

import designer_backend as designer
import layer_playbook as playbook
import projects_store as store

REPO_ROOT = store.REPO_ROOT
DATA_DIR = store.WORKSPACE_DIR
LAYERED_DIR = store.LAYERED_DIR
COREML_MODELS_DIR = store.COREML_MODELS_DIR
PIPELINE_VERSION = 'v8'


def _call_vision_llm(system: str, user_text: str, images: list[dict], max_tokens: int = 2400) -> str:
    """Call configured Claude or Gemini Vision API with a custom system prompt."""
    info = designer.resolve_provider()
    if not info.get('ready'):
        raise RuntimeError('No LLM provider configured')

    if info['provider'] == 'anthropic':
        content = []
        for img in images:
            content.append({
                'type': 'image',
                'source': {'type': 'base64', 'media_type': img['mime'], 'data': img['b64']},
            })
        content.append({'type': 'text', 'text': user_text})
        candidates = [info['model'], 'claude-sonnet-5-5', 'claude-sonnet-5', 'claude-sonnet-4-6']
        seen = []
        last_err = None
        for model in candidates:
            if not model or model in seen:
                continue
            seen.append(model)
            body = json.dumps({
                'model': model,
                'max_tokens': max_tokens,
                'system': system,
                'messages': [{'role': 'user', 'content': content}],
            }).encode('utf-8')
            req = urllib.request.Request(
                'https://api.anthropic.com/v1/messages',
                data=body,
                headers={
                    'Content-Type': 'application/json',
                    'x-api-key': info['api_key'],
                    'anthropic-version': '2023-06-01',
                },
                method='POST',
            )
            try:
                with urllib.request.urlopen(req, timeout=60) as resp:
                    data = json.loads(resp.read().decode('utf-8'))
                chunks = [b.get('text', '') for b in data.get('content', []) if b.get('type') == 'text']
                return '\n'.join(chunks).strip()
            except urllib.error.HTTPError as err:
                last_err = err
                if err.code == 404:
                    continue
                raise
        raise last_err or RuntimeError('Anthropic call failed')

    if info['provider'] == 'gemini':
        parts = []
        for img in images:
            parts.append({'inlineData': {'mimeType': img['mime'], 'data': img['b64']}})
        parts.append({'text': user_text})
        url = f'https://generativelanguage.googleapis.com/v1beta/models/{info["model"]}:generateContent?key={info["api_key"]}'
        body = json.dumps({
            'systemInstruction': {'parts': [{'text': system}]},
            'contents': [{'role': 'user', 'parts': parts}],
            'generationConfig': {'temperature': 0.35, 'maxOutputTokens': max_tokens},
        }).encode('utf-8')
        req = urllib.request.Request(url, data=body, headers={'Content-Type': 'application/json'}, method='POST')
        with urllib.request.urlopen(req, timeout=60) as resp:
            data = json.loads(resp.read().decode('utf-8'))
        cands = data.get('candidates') or []
        out_parts = ((cands[0].get('content') or {}).get('parts') or []) if cands else []
        return '\n'.join(p.get('text', '') for p in out_parts if isinstance(p, dict) and 'text' in p).strip()

    raise RuntimeError(f'Unsupported provider: {info["provider"]}')


def _resolve_media_keys() -> dict:
    cfg = designer._read_config_file()
    env = {}
    for p in reversed(designer.ENV_CANDIDATES):
        env.update(designer._read_dotenv(p))
    for k in ('FAL_KEY', 'REPLICATE_API_TOKEN'):
        if os.environ.get(k):
            env[k] = os.environ[k]
    return {
        'fal_key': cfg.get('falKey') or env.get('FAL_KEY') or '',
        'replicate_token': cfg.get('replicateToken') or env.get('REPLICATE_API_TOKEN') or '',
    }


def _find_coreml_depth_model() -> Path | None:
    """Auto-detect a local Apple Silicon CoreML depth model (.mlpackage / .mlmodelc) in data/coreml-models/."""
    dirs = [COREML_MODELS_DIR]
    env_dir = os.environ.get('COREML_MODELS_DIR', '').strip()
    if env_dir:
        dirs.insert(0, Path(env_dir))
    for d in dirs:
        if not d.is_dir():
            continue
        for pat in ('*depth*.mlmodelc', '*depth*.mlpackage', '*Depth*.mlmodelc', '*Depth*.mlpackage'):
            matches = sorted(d.glob(pat))
            if matches:
                return matches[0]
    return None


def get_layer_provider_status() -> dict:
    keys = _resolve_media_keys()
    coreml_depth = _find_coreml_depth_model()
    return {
        'ok': True,
        'activeProvider': active_layer_provider(),
        'hasFal': bool(keys['fal_key']),
        'hasReplicate': bool(keys['replicate_token']),
        'hasCoreML': coreml_depth is not None,
        'coremlDepthModel': coreml_depth.name if coreml_depth else None,
        'pipelineVersion': PIPELINE_VERSION,
    }


def active_layer_provider() -> str:
    keys = _resolve_media_keys()
    if keys['fal_key']:
        return 'fal-qwen-layered'
    if keys['replicate_token']:
        return 'replicate-qwen-layered'
    if _find_coreml_depth_model() is not None:
        return 'coreml-vision-layers'
    return 'vision-semantic-layers'


def _run_coreml_depth(src_path: Path, out_path: Path, model_path: Path) -> bool:
    """Run a local Apple Silicon CoreML depth model (e.g. DepthAnythingV2SmallF16P6.mlpackage) via Swift VNCoreMLModel."""
    swift_code = r'''
import Foundation
import CoreML
import Vision
import CoreImage

let args = CommandLine.arguments
guard args.count >= 4 else { exit(2) }
let inUrl = URL(fileURLWithPath: args[1])
let outUrl = URL(fileURLWithPath: args[2])
let modelUrl = URL(fileURLWithPath: args[3])

let compiledUrl: URL
if modelUrl.pathExtension == "mlmodelc" {
    compiledUrl = modelUrl
} else {
    compiledUrl = try MLModel.compileModel(at: modelUrl)
}
let mlCfg = MLModelConfiguration()
mlCfg.computeUnits = .all
let mlModel = try MLModel(contentsOf: compiledUrl, configuration: mlCfg)
let vnModel = try VNCoreMLModel(for: mlModel)

guard let orig = CIImage(contentsOf: inUrl) else { exit(1) }
let req = VNCoreMLRequest(model: vnModel)
req.imageCropAndScaleOption = .scaleFill
let handler = VNImageRequestHandler(ciImage: orig, options: [:])
try handler.perform([req])

let ctx = CIContext(options: [.useSoftwareRenderer: false])
let cs = CGColorSpaceCreateDeviceRGB()

if let pixObs = req.results?.first as? VNPixelBufferObservation {
    let dImg = CIImage(cvPixelBuffer: pixObs.pixelBuffer)
    let sx = orig.extent.width / max(dImg.extent.width, 1)
    let sy = orig.extent.height / max(dImg.extent.height, 1)
    let scaled = dImg.transformed(by: CGAffineTransform(scaleX: sx, y: sy)).cropped(to: orig.extent)
    try ctx.writePNGRepresentation(of: scaled, to: outUrl, format: .RGBA8, colorSpace: cs)
    print("OK")
} else if let featObs = req.results?.first as? VNCoreMLFeatureValueObservation,
          let arr = featObs.featureValue.multiArrayValue {
    let shape = arr.shape.map { $0.intValue }
    let h = shape.count >= 2 ? shape[shape.count - 2] : 518
    let w = shape.count >= 1 ? shape[shape.count - 1] : 518
    var mn = Float.greatestFiniteMagnitude
    var mx = -Float.greatestFiniteMagnitude
    let total = min(arr.count, w * h)
    for i in 0..<total {
        let v = arr[i].floatValue
        if v < mn { mn = v }
        if v > mx { mx = v }
    }
    let span = max(mx - mn, 0.0001)
    var rgba = [UInt8](repeating: 255, count: w * h * 4)
    for i in 0..<total {
        let g = UInt8(max(0, min(255, Int(((arr[i].floatValue - mn) / span) * 255.0))))
        rgba[i * 4] = g; rgba[i * 4 + 1] = g; rgba[i * 4 + 2] = g; rgba[i * 4 + 3] = 255
    }
    let ci = CIImage(bitmapData: Data(rgba), bytesPerRow: w * 4, size: CGSize(width: w, height: h), format: .RGBA8, colorSpace: cs)
    let sx = orig.extent.width / CGFloat(w)
    let sy = orig.extent.height / CGFloat(h)
    let scaled = ci.transformed(by: CGAffineTransform(scaleX: sx, y: sy)).cropped(to: orig.extent)
    try ctx.writePNGRepresentation(of: scaled, to: outUrl, format: .RGBA8, colorSpace: cs)
    print("OK")
} else {
    exit(3)
}
'''
    try:
        res = subprocess.run(
            ['swift', '-e', swift_code, str(src_path), str(out_path), str(model_path)],
            capture_output=True,
            text=True,
            timeout=90,
        )
        return res.returncode == 0 and out_path.is_file()
    except Exception:
        return False


def _decompose_replicate(img_bytes: bytes, mime: str, out_dir: Path, token: str) -> tuple[list[dict], str | None]:
    """Decompose via Replicate API: qwen/qwen-image-layered + chenxwh/depth-anything-v2."""
    b64 = base64.b64encode(img_bytes).decode('ascii')
    data_uri = f'data:{mime};base64,{b64}'
    headers = {'Authorization': f'Bearer {token}', 'Prefer': 'wait=60'}

    def run_model(model_slug: str, inp: dict, timeout_s: int = 180):
        pred = _http_json(
            f'https://api.replicate.com/v1/models/{model_slug}/predictions',
            {'input': inp},
            headers,
            timeout=90,
        )
        deadline = time.time() + timeout_s
        while pred.get('status') in ('starting', 'processing') and time.time() < deadline:
            poll_url = (pred.get('urls') or {}).get('get')
            if not poll_url:
                break
            time.sleep(2.0)
            req = urllib.request.Request(poll_url, headers={'Authorization': f'Bearer {token}'})
            with urllib.request.urlopen(req, timeout=30) as resp:
                pred = json.loads(resp.read().decode('utf-8'))
        if pred.get('status') != 'succeeded':
            raise RuntimeError(f'Replicate {model_slug} failed: {pred.get("error") or pred.get("status")}')
        return pred.get('output')

    raw_out = run_model('qwen/qwen-image-layered', {'image': data_uri, 'num_layers': 5})
    urls = raw_out if isinstance(raw_out, list) else ([raw_out] if isinstance(raw_out, str) else [])
    layers = []
    for idx, url in enumerate(urls):
        u = url.get('url') if isinstance(url, dict) else str(url)
        if not u:
            continue
        fname = f'layer_{idx}.png'
        (out_dir / fname).write_bytes(_download_bytes(u))
        role = 'sky' if idx == 0 else ('far_landscape' if idx == 1 and len(urls) >= 4 else 'subject')
        layers.append({
            'file': fname,
            'role': role,
            'index': idx,
            'bbox': [0.0, 0.0, 1.0, 1.0],
            'area': 1.0 if idx == 0 else 0.35,
        })

    depth_fname = None
    try:
        d_out = run_model('chenxwh/depth-anything-v2', {'image': data_uri}, timeout_s=90)
        d_url = d_out.get('grey_depth') if isinstance(d_out, dict) else (d_out[0] if isinstance(d_out, list) and d_out else d_out)
        if isinstance(d_url, str) and d_url.startswith('http'):
            depth_fname = 'depth.png'
            (out_dir / depth_fname).write_bytes(_download_bytes(d_url))
    except Exception:
        depth_fname = None

    return layers, depth_fname


def _resolve_input_image(image_url: str, tmp_dir: Path) -> tuple[Path, bytes]:
    """Resolve a studio URL (/projects/..., /references/..., /sources/..., /layered/..., or data:image/...) to a file."""
    url = str(image_url or '').strip()
    if url.startswith('data:'):
        m = re.match(r'^data:([^;]+);base64,(.+)$', url, re.S)
        if not m:
            raise ValueError('Invalid data URL for image')
        mime = m.group(1).lower()
        ext = '.png' if 'png' in mime else '.jpg'
        blob = base64.b64decode(m.group(2))
        tmp_dir.mkdir(parents=True, exist_ok=True)
        out = tmp_dir / f'source{ext}'
        out.write_bytes(blob)
        return out, blob

    clean = url.split('?', 1)[0].split('#', 1)[0]
    candidates = []
    if clean.startswith('/references/'):
        candidates.append(store.REFS_DIR / clean[len('/references/'):])
    elif clean.startswith('/sources/'):
        candidates.append(store.SOURCES_DIR / clean[len('/sources/'):])
    elif clean.startswith('/layered/'):
        candidates.append(LAYERED_DIR / clean[len('/layered/'):])
    elif clean.startswith('/projects/'):
        candidates.append(store.PROJECTS_DIR / clean[len('/projects/'):])
    else:
        candidates.append(store.PROJECTS_DIR / clean.lstrip('/'))
        candidates.append(REPO_ROOT / clean.lstrip('/'))

    for path in candidates:
        if path.is_file():
            return path, path.read_bytes()

    raise FileNotFoundError(f'Could not locate illustration file for URL: {image_url}')


def _http_json(url: str, payload: dict, headers: dict, timeout: int = 120) -> dict:
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode('utf-8'),
        headers={'Content-Type': 'application/json', **headers},
        method='POST',
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode('utf-8'))


def _download_bytes(url: str, timeout: int = 90) -> bytes:
    req = urllib.request.Request(url, headers={'User-Agent': 'DotworkStudio/1.0'})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def _decompose_fal(img_bytes: bytes, mime: str, out_dir: Path, fal_key: str) -> tuple[list[dict], str | None]:
    """Decompose via fal.ai Qwen-Image-Layered + Depth Anything V2."""
    b64 = base64.b64encode(img_bytes).decode('ascii')
    data_uri = f'data:{mime};base64,{b64}'
    headers = {'Authorization': f'Key {fal_key}'}

    layered_res = _http_json(
        'https://fal.run/fal-ai/qwen-image-layered',
        {'image_url': data_uri, 'num_layers': 4},
        headers,
        timeout=150,
    )
    raw_images = layered_res.get('images') or layered_res.get('layers') or []
    layers = []
    for idx, item in enumerate(raw_images):
        url = item.get('url') if isinstance(item, dict) else str(item)
        if not url:
            continue
        fname = f'layer_{idx}.png'
        (out_dir / fname).write_bytes(_download_bytes(url))
        role = 'background' if idx == 0 else ('atmosphere' if idx == 1 and len(raw_images) >= 3 else 'subject')
        layers.append({
            'file': fname,
            'role': role,
            'index': idx,
            'bbox': [0.0, 0.0, 1.0, 1.0],
            'area': 1.0 if idx == 0 else 0.35,
        })

    depth_fname = None
    try:
        depth_res = _http_json(
            'https://fal.run/fal-ai/imageutils/depth',
            {'image_url': data_uri},
            headers,
            timeout=90,
        )
        depth_img = depth_res.get('image') or {}
        d_url = depth_img.get('url') if isinstance(depth_img, dict) else None
        if d_url:
            depth_fname = 'depth.png'
            (out_dir / depth_fname).write_bytes(_download_bytes(d_url))
    except Exception:
        depth_fname = None

    return layers, depth_fname


def _decompose_apple_vision(src_path: Path, out_dir: Path) -> tuple[list[dict], str | None]:
    """Local Apple Silicon decomposition: Vision foreground instances + CoreImage background inpainting + 3D depth."""
    swift_code = r'''
import Foundation
import Vision
import CoreImage
import CoreImage.CIFilterBuiltins
import AppKit

let args = CommandLine.arguments
guard args.count >= 3 else { exit(2) }
let inPath = args[1]
let outDir = URL(fileURLWithPath: args[2], isDirectory: true)

let inUrl = URL(fileURLWithPath: inPath)
guard let orig = CIImage(contentsOf: inUrl) else {
    fputs("Failed to load image\n", stderr)
    exit(1)
}
let extent = orig.extent
let W = Int(extent.width)
let H = Int(extent.height)
let ctx = CIContext(options: [.useSoftwareRenderer: false])
let cs = CGColorSpaceCreateDeviceRGB()

let handler = VNImageRequestHandler(ciImage: orig, options: [:])
let req = VNGenerateForegroundInstanceMaskRequest()
var fgInstances: [(idx: Int, mask: CIImage, bbox: [Double], area: Double)] = []
var combinedMask: CIImage? = nil

func maskStats(_ mask: CIImage) -> ([Double], Double) {
    let sw = 128
    let sh = max(48, Int(round(Double(sw) * Double(H) / Double(max(W, 1)))))
    let sx = CGFloat(sw) / extent.width
    let sy = CGFloat(sh) / extent.height
    let scaled = mask.transformed(by: CGAffineTransform(scaleX: sx, y: sy))
    var buf = [UInt8](repeating: 0, count: sw * sh * 4)
    ctx.render(scaled, toBitmap: &buf, rowBytes: sw * 4, bounds: CGRect(x: 0, y: 0, width: sw, height: sh), format: .RGBA8, colorSpace: cs)
    var minX = sw, maxX = 0, minY = sh, maxY = 0, count = 0
    for y in 0..<sh {
        for x in 0..<sw {
            let v = buf[(y * sw + x) * 4]
            if v > 40 {
                count += 1
                if x < minX { minX = x }
                if x > maxX { maxX = x }
                if y < minY { minY = y }
                if y > maxY { maxY = y }
            }
        }
    }
    if count == 0 { return ([0, 0, 1, 1], 0.0) }
    let area = Double(count) / Double(sw * sh)
    // Flip Y for top-left normalized bbox
    let y0 = Double(minY) / Double(sh)
    let y1 = Double(maxY + 1) / Double(sh)
    return ([Double(minX) / Double(sw), y0, Double(maxX + 1) / Double(sw), y1], area)
}

do {
    try handler.perform([req])
    if let obs = req.results?.first {
        let allIds = Array(obs.allInstances).sorted()
        for instId in allIds {
            if let maskBuf = try? obs.generateScaledMaskForImage(forInstances: IndexSet(integer: instId), from: handler) {
                let mImg = CIImage(cvPixelBuffer: maskBuf).cropped(to: extent)
                let (bbox, area) = maskStats(mImg)
                if area >= 0.008 {
                    fgInstances.append((instId, mImg, bbox, area))
                }
            }
        }
        if !fgInstances.isEmpty {
            let keptSet = IndexSet(fgInstances.map { $0.idx })
            if let allBuf = try? obs.generateScaledMaskForImage(forInstances: keptSet, from: handler) {
                combinedMask = CIImage(cvPixelBuffer: allBuf).cropped(to: extent)
            }
        }
    }
} catch {
    fputs("Vision warning: \(error)\n", stderr)
}

// Sort foreground instances largest first (cap at 4)
fgInstances.sort { $0.area > $1.area }
if fgInstances.count > 4 { fgInstances = Array(fgInstances.prefix(4)) }

var manifestLayers: [[String: Any]] = []

// 1. Inpainted clean background layer (removes foreground subjects and fills smoothly behind them)
let bgFile = "layer_bg.png"
let bgUrl = outDir.appendingPathComponent(bgFile)
if let mask = combinedMask {
    // Dilate mask so bright halo/edge pixels around foreground never bleed into the background fill
    let dilated = mask.applyingFilter("CIMorphologyMaximum", parameters: ["inputRadius": 18.0])
        .applyingFilter("CIGaussianBlur", parameters: ["inputRadius": 12.0])
        .cropped(to: extent)
    let invMask = dilated.applyingFilter("CIColorInvert")

    // Sample true outer-border background color (avoids foreground completely)
    var borderBuf = [UInt8](repeating: 0, count: 64 * 64 * 4)
    let smallOrig = orig.transformed(by: CGAffineTransform(scaleX: 64.0 / extent.width, y: 64.0 / extent.height))
    ctx.render(smallOrig, toBitmap: &borderBuf, rowBytes: 64 * 4, bounds: CGRect(x: 0, y: 0, width: 64, height: 64), format: .RGBA8, colorSpace: cs)
    var sr = 0.0, sg = 0.0, sb = 0.0, sc = 0.0
    for y in 0..<64 {
        for x in 0..<64 {
            if x < 4 || x >= 60 || y < 4 || y >= 60 {
                let o = (y * 64 + x) * 4
                sr += Double(borderBuf[o]) / 255.0
                sg += Double(borderBuf[o + 1]) / 255.0
                sb += Double(borderBuf[o + 2]) / 255.0
                sc += 1.0
            }
        }
    }
    let fillColor = CIColor(red: sr / max(sc, 1), green: sg / max(sc, 1), blue: sb / max(sc, 1), alpha: 1.0)
    let fillBase = CIImage(color: fillColor).cropped(to: extent)

    // Pre-fill cutout with true border color, then softly diffuse nearby background inward
    let seeded = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: fillBase,
        kCIInputMaskImageKey: invMask
    ]).cropped(to: extent)
    let diffused = seeded.clampedToExtent()
        .applyingFilter("CIGaussianBlur", parameters: ["inputRadius": max(34.0, Double(min(W, H)) * 0.05)])
        .cropped(to: extent)
    let finalBg = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: diffused,
        kCIInputMaskImageKey: invMask
    ]).cropped(to: extent)
    try ctx.writePNGRepresentation(of: finalBg, to: bgUrl, format: .RGBA8, colorSpace: cs)
} else {
    try ctx.writePNGRepresentation(of: orig, to: bgUrl, format: .RGBA8, colorSpace: cs)
}
manifestLayers.append([
    "file": bgFile,
    "role": "background",
    "index": 0,
    "bbox": [0.0, 0.0, 1.0, 1.0],
    "area": 1.0
])

// 2. Atmospheric glow / highlights / mist layer outside foreground mask
if let mask = combinedMask {
    let invMask = mask.applyingFilter("CIColorInvert")
    let transparent = CIImage(color: CIColor(red: 0, green: 0, blue: 0, alpha: 0)).cropped(to: extent)
    // High-pass / luminous extraction for stars, bokeh, mist, halo
    let blur = orig.clampedToExtent().applyingFilter("CIGaussianBlur", parameters: ["inputRadius": 22.0]).cropped(to: extent)
    let diff = orig.applyingFilter("CIDifferenceBlendMode", parameters: [kCIInputBackgroundImageKey: blur])
    let glowMask = diff.applyingFilter("CIColorControls", parameters: ["inputSaturation": 0.0, "inputContrast": 3.4, "inputBrightness": -0.06])
        .applyingFilter("CIMultiplyCompositing", parameters: [kCIInputBackgroundImageKey: invMask])
        .cropped(to: extent)
    let atmo = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: transparent,
        kCIInputMaskImageKey: glowMask
    ]).cropped(to: extent)
    let atmoFile = "layer_atmosphere.png"
    try ctx.writePNGRepresentation(of: atmo, to: outDir.appendingPathComponent(atmoFile), format: .RGBA8, colorSpace: cs)
    manifestLayers.append([
        "file": atmoFile,
        "role": "atmosphere",
        "index": 1,
        "bbox": [0.0, 0.0, 1.0, 1.0],
        "area": 0.45
    ])
}

// 3. Individual foreground subject RGBA cutouts
let transparent = CIImage(color: CIColor(red: 0, green: 0, blue: 0, alpha: 0)).cropped(to: extent)
for (k, inst) in fgInstances.enumerated() {
    let cutout = orig.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: transparent,
        kCIInputMaskImageKey: inst.mask
    ]).cropped(to: extent)
    let fgFile = "layer_fg_\(k).png"
    try ctx.writePNGRepresentation(of: cutout, to: outDir.appendingPathComponent(fgFile), format: .RGBA8, colorSpace: cs)
    manifestLayers.append([
        "file": fgFile,
        "role": "subject",
        "index": manifestLayers.count,
        "bbox": inst.bbox,
        "area": inst.area
    ])
}

// 4. Continuous 3D depth map (255 = closest foreground with curved 3D dome relief; 0 = distant sky)
let gradFilter = CIFilter.linearGradient()
gradFilter.point0 = CGPoint(x: 0, y: 0) // bottom of image = nearer ground
gradFilter.color0 = CIColor(red: 0.48, green: 0.48, blue: 0.48, alpha: 1)
gradFilter.point1 = CGPoint(x: 0, y: CGFloat(H)) // top of image = distant sky
gradFilter.color1 = CIColor(red: 0.12, green: 0.12, blue: 0.12, alpha: 1)
var depthImg = (gradFilter.outputImage ?? CIImage(color: .gray)).cropped(to: extent)

if let mask = combinedMask {
    // Distance-like soft dome inside foreground mask so subjects have rounded 3D relief
    let softDome = mask.clampedToExtent()
        .applyingFilter("CIGaussianBlur", parameters: ["inputRadius": max(18.0, Double(min(W, H)) * 0.045)])
        .cropped(to: extent)
    let fgPlateau = CIImage(color: CIColor(red: 0.72, green: 0.72, blue: 0.72, alpha: 1)).cropped(to: extent)
    let fgPeak = CIImage(color: CIColor(red: 0.98, green: 0.98, blue: 0.98, alpha: 1)).cropped(to: extent)
    let fgDepth = fgPeak.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: fgPlateau,
        kCIInputMaskImageKey: softDome
    ]).cropped(to: extent)
    depthImg = fgDepth.applyingFilter("CIBlendWithMask", parameters: [
        kCIInputBackgroundImageKey: depthImg,
        kCIInputMaskImageKey: mask
    ]).cropped(to: extent)
}

let depthFile = "depth.png"
try ctx.writePNGRepresentation(of: depthImg, to: outDir.appendingPathComponent(depthFile), format: .RGBA8, colorSpace: cs)

let payload: [String: Any] = ["layers": manifestLayers, "depth": depthFile]
let jsonData = try JSONSerialization.data(withJSONObject: payload, options: [])
print(String(data: jsonData, encoding: .utf8)!)
'''
    res = subprocess.run(
        ['swift', '-e', swift_code, str(src_path), str(out_dir)],
        capture_output=True,
        text=True,
        timeout=60,
    )
    if res.returncode != 0:
        raise RuntimeError(f'Apple Vision decomposition failed: {res.stderr.strip()[:300]}')
    lines = [ln.strip() for ln in res.stdout.splitlines() if ln.strip().startswith('{')]
    if not lines:
        raise RuntimeError('Apple Vision decomposition produced no JSON manifest')
    parsed = json.loads(lines[-1])
    return parsed.get('layers', []), parsed.get('depth')


# ============================================================================
# V7 — 3-STAGE SEMANTIC LAYER EXTRACTION & PER-LAYER VISION ARCHITECT
#   Stage 1: Ask Vision LLM what semantic layers exist -> extract crisp RGBA
#            layers (with clean row-inpainted sky, zero gray holes) + 3D depth.
#   Stage 2: Show the original + extracted layer contact sheet back to Vision
#            LLM and ask per-layer representation, dot density, 3D depth,
#            material-appropriate animation, and optional natural accents.
#   Stage 3: Output multiplane 3D depth & synchronized parallax choreography.
# ============================================================================

def _write_rgba_png(rgba: np.ndarray, out_path: Path) -> None:
    """Write an (H, W, 4) uint8 numpy RGBA array as a valid PNG with zero external deps."""
    arr = np.ascontiguousarray(rgba, dtype=np.uint8)
    h, w, c = arr.shape
    if c != 4:
        raise ValueError(f'Expected (H, W, 4) RGBA array, got shape {arr.shape}')
    rows = np.concatenate([np.zeros((h, 1), dtype=np.uint8), arr.reshape(h, w * 4)], axis=1)
    compressed = zlib.compress(rows.tobytes(), level=4)

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', crc)

    ihdr = struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0)
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', ihdr) + chunk(b'IDAT', compressed) + chunk(b'IEND', b'')
    out_path.write_bytes(png)


def _box_blur_2d(img: np.ndarray, radius: int) -> np.ndarray:
    """Fast O(N) separable 2D box blur on (H, W) or (H, W, C) float32 array."""
    r = int(max(0, radius))
    if r == 0:
        return img
    arr = img.astype(np.float32, copy=False)
    # Horizontal pass
    pad_w = np.pad(arr, ((0, 0), (r, r)) + ((0, 0),) * (arr.ndim - 2), mode='edge')
    cs = np.cumsum(pad_w, axis=1, dtype=np.float32)
    z = np.zeros((arr.shape[0], 1) + arr.shape[2:], dtype=np.float32)
    cs = np.concatenate([z, cs], axis=1)
    h_blur = (cs[:, 2 * r + 1:] - cs[:, :arr.shape[1]]) / float(2 * r + 1)
    # Vertical pass
    pad_h = np.pad(h_blur, ((r, r), (0, 0)) + ((0, 0),) * (arr.ndim - 2), mode='edge')
    cs2 = np.cumsum(pad_h, axis=0, dtype=np.float32)
    z2 = np.zeros((1, arr.shape[1]) + arr.shape[2:], dtype=np.float32)
    cs2 = np.concatenate([z2, cs2], axis=0)
    return (cs2[2 * r + 1:, :] - cs2[:arr.shape[0], :]) / float(2 * r + 1)


def _rgb_to_hsv_lum(rgb01: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Vectorized RGB [0..1] -> (H in 0..360, S in 0..1, V in 0..1, L in 0..1)."""
    r, g, b = rgb01[..., 0], rgb01[..., 1], rgb01[..., 2]
    mx = np.maximum(np.maximum(r, g), b)
    mn = np.minimum(np.minimum(r, g), b)
    diff = mx - mn
    hue = np.zeros_like(mx)
    nz = diff > 1e-5
    r_m = nz & (mx == r)
    g_m = nz & (mx == g) & (~r_m)
    b_m = nz & (~r_m) & (~g_m)
    hue[r_m] = (60.0 * ((g[r_m] - b[r_m]) / diff[r_m])) % 360.0
    hue[g_m] = (60.0 * ((b[g_m] - r[g_m]) / diff[g_m]) + 120.0) % 360.0
    hue[b_m] = (60.0 * ((r[b_m] - g[b_m]) / diff[b_m]) + 240.0) % 360.0
    sat = np.where(mx > 1e-5, diff / np.maximum(mx, 1e-5), 0.0)
    lum = 0.299 * r + 0.587 * g + 0.114 * b
    return hue, sat, mx, lum


def _dump_image_and_fg_mask(src_path: Path, out_dir: Path, max_width: int = 1120) -> tuple[np.ndarray, np.ndarray]:
    """Decode any image to (H, W, 4) uint8 RGBA + Apple Vision foreground mask (H, W) float32 in ~0.35s."""
    swift_code = r'''
import Foundation
import Vision
import CoreImage

let args = CommandLine.arguments
guard args.count >= 4 else { exit(2) }
let inPath = args[1]
let outDir = URL(fileURLWithPath: args[2], isDirectory: true)
let maxW = Double(args[3]) ?? 1120.0

guard let orig = CIImage(contentsOf: URL(fileURLWithPath: inPath)) else {
    fputs("Failed to load image\n", stderr)
    exit(1)
}
let extent = orig.extent
let scale = extent.width > CGFloat(maxW) ? CGFloat(maxW) / extent.width : 1.0
let outW = max(64, Int(round(Double(extent.width) * Double(scale))))
let outH = max(64, Int(round(Double(extent.height) * Double(scale))))
let scaled = orig.transformed(by: CGAffineTransform(scaleX: CGFloat(outW) / extent.width, y: CGFloat(outH) / extent.height))
let ctx = CIContext(options: [.useSoftwareRenderer: false])
let cs = CGColorSpaceCreateDeviceRGB()

var rgbaBuf = [UInt8](repeating: 0, count: outW * outH * 4)
ctx.render(scaled, toBitmap: &rgbaBuf, rowBytes: outW * 4, bounds: CGRect(x: 0, y: 0, width: outW, height: outH), format: .RGBA8, colorSpace: cs)
try Data(rgbaBuf).write(to: outDir.appendingPathComponent("_src.rgba"))

var fgBuf = [UInt8](repeating: 0, count: outW * outH * 4)
let handler = VNImageRequestHandler(ciImage: orig, options: [:])
let req = VNGenerateForegroundInstanceMaskRequest()
do {
    try handler.perform([req])
    if let obs = req.results?.first, !obs.allInstances.isEmpty {
        if let maskBuf = try? obs.generateScaledMaskForImage(forInstances: obs.allInstances, from: handler) {
            let mImg = CIImage(cvPixelBuffer: maskBuf).cropped(to: extent)
            let mScaled = mImg.transformed(by: CGAffineTransform(scaleX: CGFloat(outW) / extent.width, y: CGFloat(outH) / extent.height))
            ctx.render(mScaled, toBitmap: &fgBuf, rowBytes: outW * 4, bounds: CGRect(x: 0, y: 0, width: outW, height: outH), format: .RGBA8, colorSpace: cs)
        }
    }
} catch {
    fputs("Vision warning: \(error)\n", stderr)
}
var fgGray = [UInt8](repeating: 0, count: outW * outH)
for i in 0..<(outW * outH) {
    fgGray[i] = fgBuf[i * 4]
}
try Data(fgGray).write(to: outDir.appendingPathComponent("_fg.gray"))
print("{\"w\": \(outW), \"h\": \(outH)}")
'''
    res = subprocess.run(
        ['swift', '-e', swift_code, str(src_path), str(out_dir), str(max_width)],
        capture_output=True,
        text=True,
        timeout=60,
    )
    if res.returncode != 0:
        raise RuntimeError(f'Image/Vision dump failed: {res.stderr.strip()[:260]}')
    lines = [ln.strip() for ln in res.stdout.splitlines() if ln.strip().startswith('{')]
    meta = json.loads(lines[-1])
    w, h = int(meta['w']), int(meta['h'])
    raw_rgba = (out_dir / '_src.rgba').read_bytes()
    raw_fg = (out_dir / '_fg.gray').read_bytes()
    # Clean temp raw buffers immediately
    (out_dir / '_src.rgba').unlink(missing_ok=True)
    (out_dir / '_fg.gray').unlink(missing_ok=True)
    rgba = np.frombuffer(raw_rgba, dtype=np.uint8).reshape(h, w, 4).copy()
    fg = np.frombuffer(raw_fg, dtype=np.uint8).reshape(h, w).astype(np.float32) / 255.0
    return rgba, fg


def _soft_hue_mask(hue: np.ndarray, hue_ranges: list) -> np.ndarray:
    """Smooth membership mask [0..1] for one or more [h0, h1] hue intervals in [0, 360]."""
    if not hue_ranges:
        return np.ones_like(hue, dtype=np.float32)
    best = np.zeros_like(hue, dtype=np.float32)
    margin = 10.0
    for rng in hue_ranges:
        if not isinstance(rng, (list, tuple)) or len(rng) < 2:
            continue
        h0 = float(rng[0]) % 360.0
        h1 = float(rng[1]) % 360.0
        if h0 <= h1:
            inside = (hue >= h0) & (hue <= h1)
            d0 = np.minimum(np.abs(hue - h0), 360.0 - np.abs(hue - h0))
            d1 = np.minimum(np.abs(hue - h1), 360.0 - np.abs(hue - h1))
            dist = np.where(inside, 0.0, np.minimum(d0, d1))
        else:
            # Wrap-around interval like [330, 50]
            inside = (hue >= h0) | (hue <= h1)
            d0 = np.minimum(np.abs(hue - h0), 360.0 - np.abs(hue - h0))
            d1 = np.minimum(np.abs(hue - h1), 360.0 - np.abs(hue - h1))
            dist = np.where(inside, 0.0, np.minimum(d0, d1))
        m = np.clip(1.0 - dist / margin, 0.0, 1.0)
        best = np.maximum(best, m)
    return best


def _soft_range_mask(val: np.ndarray, lo: float, hi: float, margin: float = 0.08) -> np.ndarray:
    """Smooth membership mask [0..1] for [lo, hi] interval."""
    below = np.clip((val - (lo - margin)) / max(margin, 1e-4), 0.0, 1.0)
    above = np.clip(((hi + margin) - val) / max(margin, 1e-4), 0.0, 1.0)
    return below * above


def _soft_region_mask(h: int, w: int, region: list) -> np.ndarray:
    """Smooth feathered spatial mask for normalized [x0, y0, x1, y1] bounding box."""
    if not isinstance(region, (list, tuple)) or len(region) < 4:
        return np.ones((h, w), dtype=np.float32)
    x0 = max(0.0, min(1.0, float(region[0])))
    y0 = max(0.0, min(1.0, float(region[1])))
    x1 = max(x0 + 0.02, min(1.0, float(region[2])))
    y1 = max(y0 + 0.02, min(1.0, float(region[3])))
    fx = 0.035
    fy = 0.035
    xs = np.linspace(0.0, 1.0, w, dtype=np.float32)[None, :]
    ys = np.linspace(0.0, 1.0, h, dtype=np.float32)[:, None]
    mx = np.clip((xs - (x0 - fx)) / fx, 0.0, 1.0) * np.clip(((x1 + fx) - xs) / fx, 0.0, 1.0)
    my = np.clip((ys - (y0 - fy)) / fy, 0.0, 1.0) * np.clip(((y1 + fy) - ys) / fy, 0.0, 1.0)
    if x0 <= 0.01:
        mx = np.where(xs <= x0 + fx, 1.0, mx)
    if x1 >= 0.99:
        mx = np.where(xs >= x1 - fx, 1.0, mx)
    if y0 <= 0.01:
        my = np.where(ys <= y0 + fy, 1.0, my)
    if y1 >= 0.99:
        my = np.where(ys >= y1 - fy, 1.0, my)
    return (mx * my).astype(np.float32)


def _reconstruct_clean_sky(rgb_u8: np.ndarray, occluded_mask: np.ndarray) -> np.ndarray:
    """Reconstruct a seamless clean painted sky/backdrop behind foreground subjects with ZERO gray smudge.
    Interpolates horizontally from unoccluded sky pixels in each row (borrowing from the nearest
    clean row above for rows completely covered by hills/mountains), then softly blends."""
    h, w, _ = rgb_u8.shape
    rgb = rgb_u8.astype(np.float32)
    # Dilate occlusion slightly so dark/colored halos around trees never bleed into sky fill
    occ_dilated = np.clip(_box_blur_2d((occluded_mask > 0.16).astype(np.float32), 11) * 2.2, 0.0, 1.0)
    occ_bin = occ_dilated > 0.22
    filled = rgb.copy()
    xs = np.arange(w, dtype=np.float32)
    last_clean_row = None

    for y in range(h):
        clean_idx = np.flatnonzero(~occ_bin[y])
        if clean_idx.size >= max(16, int(w * 0.07)):
            row_fill = np.empty((w, 3), dtype=np.float32)
            for c in range(3):
                row_fill[:, c] = np.interp(xs, clean_idx.astype(np.float32), rgb[y, clean_idx, c])
            filled[y] = row_fill
            last_clean_row = row_fill
        elif last_clean_row is not None:
            filled[y] = last_clean_row

    # Backfill top rows if top happened to be fully occluded
    first_clean = None
    for y in range(h):
        clean_idx = np.flatnonzero(~occ_bin[y])
        if clean_idx.size >= max(16, int(w * 0.07)):
            first_clean = filled[y]
            break
    if first_clean is not None:
        for y in range(h):
            clean_idx = np.flatnonzero(~occ_bin[y])
            if clean_idx.size < max(16, int(w * 0.07)):
                filled[y] = first_clean
            else:
                break

    # Smooth ONLY inside filled areas so real clouds/sky keep full brushstroke crispness
    smooth_fill = _box_blur_2d(_box_blur_2d(filled, 12), 8)
    blend = _box_blur_2d(occ_dilated, 5)[..., None]
    out_rgb = np.clip(rgb * (1.0 - blend) + smooth_fill * blend, 0.0, 255.0).astype(np.uint8)
    out_rgba = np.concatenate([out_rgb, np.full((h, w, 1), 255, dtype=np.uint8)], axis=2)
    return out_rgba


def _build_layers_contact_sheet(layer_arrays: list[tuple[str, np.ndarray]], out_path: Path) -> bytes:
    """Composite extracted RGBA layers onto a labeled 2x3 dark-checkerboard preview PNG for Stage 2 Vision."""
    n = len(layer_arrays)
    cols = 3 if n > 4 else 2
    rows = max(1, math.ceil(n / cols))
    cell_w, cell_h = 340, 200
    pad = 10
    sheet_w = cols * cell_w + (cols + 1) * pad
    sheet_h = rows * cell_h + (rows + 1) * pad
    sheet = np.full((sheet_h, sheet_w, 4), [22, 26, 34, 255], dtype=np.uint8)

    # Subtle checkerboard inside each cell so transparent regions are unmistakably clear
    yy, xx = np.mgrid[0:cell_h, 0:cell_w]
    checker = (((yy // 14) + (xx // 14)) % 2 == 0).astype(np.uint8)
    bg_cell = np.where(checker[..., None] == 1, np.array([34, 39, 48], np.uint8), np.array([26, 30, 38], np.uint8))

    for idx, (_name, rgba) in enumerate(layer_arrays):
        r = idx // cols
        c = idx % cols
        y0 = pad + r * (cell_h + pad)
        x0 = pad + c * (cell_w + pad)
        lh, lw, _ = rgba.shape
        # Nearest/area fast downsample into cell
        sy = np.linspace(0, lh - 1, cell_h).astype(np.int32)
        sx = np.linspace(0, lw - 1, cell_w).astype(np.int32)
        thumb = rgba[sy][:, sx].astype(np.float32)
        a = thumb[..., 3:4] / 255.0
        comp = np.clip(thumb[..., :3] * a + bg_cell.astype(np.float32) * (1.0 - a), 0, 255).astype(np.uint8)
        sheet[y0:y0 + cell_h, x0:x0 + cell_w, :3] = comp
        # Thin border accent
        sheet[y0:y0 + 2, x0:x0 + cell_w, :3] = [110, 140, 180]
        sheet[y0 + cell_h - 2:y0 + cell_h, x0:x0 + cell_w, :3] = [110, 140, 180]
        sheet[y0:y0 + cell_h, x0:x0 + 2, :3] = [110, 140, 180]
        sheet[y0:y0 + cell_h, x0 + cell_w - 2:x0 + cell_w, :3] = [110, 140, 180]

    _write_rgba_png(sheet, out_path)
    return out_path.read_bytes()


def _plan_layer_extraction_with_vision_llm(
    src_bytes: bytes,
    src_mime: str,
    label: str,
) -> dict | None:
    """STAGE 1A: Ask Claude Vision to plan semantic layers to carve out of a painterly illustration.
    Returns { "layers": [ { id, label, role, extract: { kind, region, hueRanges, satRange, lumRange, fgMask }, why } ] }."""
    info = designer.resolve_provider()
    if not info.get('ready'):
        return None

    system = (
        'You are the Semantic Layer Decomposer for Dotwork, a real-time 3D painterly multiplane animation engine.\n'
        'Your job is Step 1: look at this illustration and break it into 4 to 6 clean, semantic visual layers ordered BACK-TO-FRONT, '
        'so each layer can be extracted as a crisp transparent RGBA cutout, placed at its own 3D Z-depth, and animated according to its real physical material.\n\n'
        'CRITICAL LAYER SEPARATION PRINCIPLES:\n'
        '- Think like a Studio Ghibli multiplane camera animator! Separate elements that sit at DIFFERENT 3D depths OR move DIFFERENTLY:\n'
        '  * `sky`: background sky, clouds, glow (use `kind: "sky_reconstruct"` — automatically cleanly fills behind foreground subjects!).\n'
        '  * `far_landscape`: distant hazy mountains, far horizon, distant hills (`kind: "color_region"`, `fgMask: "outside"`).\n'
        '  * `ground`: foreground hillside, earth, cliff, shore (`kind: "color_region"`).\n'
        '  * `grass`: sunlit swaying grass blades, meadow crests, wildflowers (`kind: "grass_crest"`) — ALWAYS separate swaying grass blades from the solid hill when grass is visible so the grass can visibly wave in the wind!\n'
        '  * `water`: ocean waves, river, pond surface (`kind: "color_region"`).\n'
        '  * `grounded_structure`: solid tree trunk & dark branches, rocks, boat hull, building (`kind: "color_region"`, e.g. dark/low-sat bark) — ALWAYS separate a tree trunk from its colorful leaves so the trunk stands rock-steady while the leaves flutter!\n'
        '  * `foliage`: tree leaves, canopy, blossom clusters, reeds (`kind: "color_region"`, use `fgMask: "any"` so inner leaves inside branch gaps are ALSO captured!).\n'
        '  * `subject`: other main illustrated hero (animal, figure, butterfly, flower) (`kind: "foreground_rest"` or `"color_region"`).\n\n'
        'Return ONLY compact valid JSON (no markdown fences):\n'
        '{\n'
        '  "layers": [\n'
        '    {\n'
        '      "id": "snake_case_id",\n'
        '      "label": "Human Layer Name",\n'
        '      "role": "sky|far_landscape|ground|grass|water|grounded_structure|foliage|subject|glow",\n'
        '      "extract": {\n'
        '        "kind": "sky_reconstruct|color_region|grass_crest|foreground_rest",\n'
        '        "region": [x0, y0, x1, y1],\n'
        '        "hueRanges": [[h0, h1]],\n'
        '        "satRange": [sMin, sMax],\n'
        '        "lumRange": [lMin, lMax],\n'
        '        "fgMask": "inside|outside|any"\n'
        '      },\n'
        '      "why": "One short sentence why this layer is separated."\n'
        '    }\n'
        '  ]\n'
        '}\n'
        'Coordinate & HSV reference:\n'
        '- `region`: normalized [x0, y0, x1, y1] where (0,0) is TOP-LEFT and (1,1) is BOTTOM-RIGHT. Be generous so you never clip edges!\n'
        '- `hueRanges`: degrees 0..360 (Red=0/360, Orange=25, Yellow=55, Yellow-Green=85, Green=120, Teal=175, Blue=215, Purple=280, Crimson=340..360). Wrap-around like crimson-to-gold is `[[325, 360], [0, 62]]` or `[[325, 62]]`. Use `[]` for neutral/dark colors like bark.\n'
        '- `satRange` and `lumRange`: [0.0..1.0]. Dark bark trunk is typically `hueRanges: [], satRange: [0.0, 0.52], lumRange: [0.0, 0.34], fgMask: "inside"`. Crimson/orange/gold maple leaves are `hueRanges: [[320, 62]], satRange: [0.22, 1.0], lumRange: [0.10, 0.94], fgMask: "any"`.\n'
        '- Layer 0 should almost always be `"kind": "sky_reconstruct"` covering `[0, 0, 1, 1]`.\n'
        '- Emit 4 to 6 layers total. Never invent objects not in the painting.'
    )

    user_text = (
        f'Illustration title: {label or "Untitled Study"}\n'
        'Analyze this painting and return the 4-6 ordered semantic extraction layers (back-to-front) as compact JSON.'
    )
    b64 = base64.b64encode(src_bytes).decode('ascii')
    images = [{'mime': src_mime, 'b64': b64, 'label': 'source illustration'}]

    try:
        raw = _call_vision_llm(system, user_text, images, max_tokens=2200)
        parsed = _parse_llm_json(raw)
        layers = parsed.get('layers')
        if isinstance(layers, list) and len(layers) >= 2:
            return parsed
    except Exception as err:
        print(f'[layer_pipeline] Stage 1 layer blueprint failed: {err}', flush=True)
    return None


def _extract_semantic_layers_np(
    rgba: np.ndarray,
    fg_mask: np.ndarray,
    blueprint: dict,
    out_dir: Path,
) -> tuple[list[dict], str, bytes]:
    """STAGE 1B: Execute the Vision layer blueprint in fast vectorized numpy (~120ms).
    Produces crisp transparent RGBA PNGs, seamless row-inpainted sky, true multi-plane 3D depth.png,
    and a 2x3 contact sheet PNG for Stage 2 inspection."""
    h, w, _ = rgba.shape
    rgb01 = rgba[..., :3].astype(np.float32) / 255.0
    hue, sat, _val, lum = _rgb_to_hsv_lum(rgb01)

    # Local texture / edge contrast (useful for grass blades & fine highlights)
    gx = np.abs(np.diff(lum, axis=1, prepend=lum[:, :1]))
    gy = np.abs(np.diff(lum, axis=0, prepend=lum[:1, :]))
    edge = np.clip((gx + gy) * 6.0, 0.0, 1.0)
    # Local brightness contrast (highlights brighter than local neighborhood -> sunlit grass blades)
    local_lum = _box_blur_2d(lum, max(4, w // 90))
    bright_detail = np.clip((lum - local_lum) * 5.0 + 0.35, 0.0, 1.0)

    raw_specs = (blueprint.get('layers') or [])[:7]
    specs = []
    used_ids: set[str] = set()
    for idx, sp in enumerate(raw_specs):
        if not isinstance(sp, dict):
            continue
        eid = _clean_id(sp.get('id'), f'layer_{idx}', used_ids)
        role = str(sp.get('role') or ('sky' if idx == 0 else 'subject')).lower()
        ext = sp.get('extract') if isinstance(sp.get('extract'), dict) else {}
        specs.append({
            'id': eid,
            'label': str(sp.get('label') or eid.replace('_', ' ').title()).strip()[:48],
            'role': role,
            'why': str(sp.get('why') or '').strip()[:160],
            'extract': ext,
        })

    # Compute raw soft masks for all non-sky layers
    masks: list[np.ndarray | None] = [None] * len(specs)
    claimed_fg = np.zeros((h, w), dtype=np.float32)

    for idx, sp in enumerate(specs):
        ext = sp['extract']
        kind = str(ext.get('kind') or 'color_region').lower()
        if kind == 'sky_reconstruct' or sp['role'] == 'sky':
            masks[idx] = None
            continue

        reg_m = _soft_region_mask(h, w, ext.get('region') or [0.0, 0.0, 1.0, 1.0])
        fg_mode = str(ext.get('fgMask') or 'any').lower()
        if fg_mode == 'inside':
            # Softly dilate Apple Vision fg mask slightly so edges of branches/trunks stay full
            fg_w = np.clip(_box_blur_2d(fg_mask, 3) * 1.35, 0.0, 1.0)
        elif fg_mode == 'outside':
            fg_w = np.clip(1.0 - fg_mask * 1.15, 0.0, 1.0)
        else:
            fg_w = np.ones((h, w), dtype=np.float32)

        if kind == 'foreground_rest':
            m = np.clip(fg_mask - claimed_fg * 0.85, 0.0, 1.0) * reg_m
        else:
            hue_m = _soft_hue_mask(hue, ext.get('hueRanges') or [])
            s_rng = ext.get('satRange') if isinstance(ext.get('satRange'), list) and len(ext.get('satRange')) >= 2 else [0.0, 1.0]
            l_rng = ext.get('lumRange') if isinstance(ext.get('lumRange'), list) and len(ext.get('lumRange')) >= 2 else [0.0, 1.0]
            sat_m = _soft_range_mask(sat, float(s_rng[0]), float(s_rng[1]), 0.07)
            lum_m = _soft_range_mask(lum, float(l_rng[0]), float(l_rng[1]), 0.07)
            m = reg_m * fg_w * hue_m * sat_m * lum_m
            if sp['role'] == 'foliage':
                # Exclude pale bright sky/cloud glare (low sat & high lum) and keep foliage near the tree/subject silhouette
                not_cloud = 1.0 - np.clip((lum - 0.72) / 0.16, 0.0, 1.0) * np.clip((0.36 - sat) / 0.18, 0.0, 1.0)
                if float(np.mean(fg_mask > 0.25)) > 0.02:
                    near_fg = np.clip(_box_blur_2d((fg_mask > 0.15).astype(np.float32), max(18, w // 22)) * 3.0, 0.0, 1.0)
                    m = m * not_cloud * near_fg
                else:
                    m = m * not_cloud
            if kind == 'grass_crest' or sp['role'] == 'grass':
                # Focus on sunlit grass blades, flowers, and high-texture meadow crests (not flat dark shadow)
                crest_boost = np.clip(edge * 0.95 + bright_detail * 0.75 + np.clip((lum - 0.36) * 2.2, 0.0, 0.7), 0.0, 1.0)
                m = m * crest_boost

        # Gentle clean-up to remove 1px noise while preserving crisp organic edges
        m = np.clip(_box_blur_2d(m, 1) * 1.18 - 0.06, 0.0, 1.0)
        masks[idx] = m
        if fg_mode != 'outside' and sp['role'] not in ('grass',):
            claimed_fg = np.maximum(claimed_fg, m)

    # Resolve overlaps back-to-front: foreground solid layers cleanly claim pixels over layers behind them,
    # EXCEPT `grass` gently overlays `ground` so moving grass blades never expose holes in the hill!
    effective_masks: list[np.ndarray | None] = [m.copy() if m is not None else None for m in masks]
    for i in range(len(specs)):
        if effective_masks[i] is None:
            continue
        for j in range(i + 1, len(specs)):
            if effective_masks[j] is None:
                continue
            # Keep solid ground intact underneath swaying grass blades so wind motion never leaves gaps
            if specs[i]['role'] == 'ground' and specs[j]['role'] == 'grass':
                continue
            # Keep grounded trunk cleanly separated from foliage (dark bark belongs to trunk, vibrant leaves to foliage)
            if specs[i]['role'] == 'grounded_structure' and specs[j]['role'] == 'foliage':
                bark_core = np.clip(effective_masks[i] * np.clip((0.30 - lum) / 0.12, 0.0, 1.0), 0.0, 1.0)
                effective_masks[j] = effective_masks[j] * (1.0 - bark_core * 0.92)
                effective_masks[i] = effective_masks[i] * (1.0 - effective_masks[j] * 0.65)
            else:
                effective_masks[i] = effective_masks[i] * (1.0 - effective_masks[j] * 0.88)

    # Ensure no substantial Apple Vision foreground pixels were dropped (attach unclaimed fg pixels to primary subject/foliage/trunk)
    fg_total_claimed = np.zeros((h, w), dtype=np.float32)
    for i, sp in enumerate(specs):
        if effective_masks[i] is not None and sp['role'] in ('grounded_structure', 'foliage', 'subject'):
            fg_total_claimed = np.maximum(fg_total_claimed, effective_masks[i])
    unclaimed_fg = np.clip(fg_mask - fg_total_claimed, 0.0, 1.0)
    if float(np.mean(unclaimed_fg > 0.35)) > 0.004:
        # Split unclaimed fg pixels by luminance/saturation into trunk vs foliage if both exist
        trunk_idx = next((i for i, sp in enumerate(specs) if sp['role'] == 'grounded_structure'), None)
        foliage_idx = next((i for i, sp in enumerate(specs) if sp['role'] in ('foliage', 'subject')), None)
        if trunk_idx is not None and foliage_idx is not None:
            is_dark = (lum < 0.30) & (sat < 0.45)
            effective_masks[trunk_idx] = np.maximum(effective_masks[trunk_idx], unclaimed_fg * is_dark.astype(np.float32))
            effective_masks[foliage_idx] = np.maximum(effective_masks[foliage_idx], unclaimed_fg * (~is_dark).astype(np.float32))
        elif foliage_idx is not None:
            effective_masks[foliage_idx] = np.maximum(effective_masks[foliage_idx], unclaimed_fg)

    # Combined occlusion mask for clean sky reconstruction:
    # Include generously dilated foreground silhouette + any saturated warm non-sky pixels near foreground
    # so inner canopy leaves inside branch loops NEVER streak horizontally across the reconstructed sky!
    fg_hull = np.clip(_box_blur_2d((fg_mask > 0.08).astype(np.float32), max(24, w // 26)) * 4.5, 0.0, 1.0)
    near_fg_env = np.clip(_box_blur_2d((fg_mask > 0.08).astype(np.float32), max(40, w // 14)) * 5.0, 0.0, 1.0)
    warm_inner = ((sat > 0.24) & (lum < 0.84) & ((hue < 75.0) | (hue > 310.0))).astype(np.float32) * near_fg_env
    occluded = np.maximum(np.maximum(np.clip(fg_mask, 0.0, 1.0), fg_hull), warm_inner)
    for i, m in enumerate(effective_masks):
        if m is not None:
            occluded = np.maximum(occluded, m)

    # Write each extracted RGBA layer PNG and assemble a multiplane 3D depth map
    role_default_depth = {
        'sky': 0.10,
        'far_landscape': 0.34,
        'water': 0.50,
        'ground': 0.64,
        'grass': 0.72,
        'grounded_structure': 0.78,
        'subject': 0.80,
        'foliage': 0.88,
        'glow': 0.90,
    }
    yy = np.linspace(0.0, 1.0, h, dtype=np.float32)[:, None]
    depth_map = np.full((h, w), 0.12, dtype=np.float32) + yy * 0.12

    manifest_layers: list[dict] = []
    preview_items: list[tuple[str, np.ndarray]] = []

    for idx, sp in enumerate(specs):
        fname = f'layer_{idx}_{sp["id"]}.png'
        out_path = out_dir / fname
        m = effective_masks[idx]

        if m is None:
            # Clean row-inpainted sky/backdrop
            layer_rgba = _reconstruct_clean_sky(rgba[..., :3], occluded)
            area = 1.0
            bbox = [0.0, 0.0, 1.0, 1.0]
        else:
            area = float(np.mean(m > 0.18))
            if area < 0.002:
                # Skip virtually empty mask so we never emit blank ghost layers
                continue
            ys_nz, xs_nz = np.nonzero(m > 0.18)
            bbox = [
                round(float(xs_nz.min()) / w, 3),
                round(float(ys_nz.min()) / h, 3),
                round(float(xs_nz.max() + 1) / w, 3),
                round(float(ys_nz.max() + 1) / h, 3),
            ]
            alpha_u8 = np.clip(m * 255.0, 0.0, 255.0).astype(np.uint8)
            layer_rgba = np.concatenate([rgba[..., :3], alpha_u8[..., None]], axis=2)

            # Sculpt continuous 3D depth relief for this semantic plane
            base_d = role_default_depth.get(sp['role'], 0.72)
            if sp['role'] in ('ground', 'grass', 'water'):
                # Ground slopes forward toward camera at bottom of frame
                local_d = base_d + (yy - 0.72) * 0.35
            elif sp['role'] == 'foliage':
                # Volumetric canopy dome: sunlit outer/central clusters pop forward in 3D
                dome = _box_blur_2d(m, max(12, w // 42))
                local_d = base_d - 0.06 + dome * 0.14 + lum * 0.06
            elif sp['role'] == 'grounded_structure':
                # Cylindrical trunk relief
                dome = _box_blur_2d(m, max(6, w // 90))
                local_d = base_d - 0.04 + dome * 0.10
            else:
                dome = _box_blur_2d(m, max(8, w // 64))
                local_d = base_d + dome * 0.08
            depth_map = depth_map * (1.0 - m) + np.clip(local_d, 0.05, 0.99) * m

        _write_rgba_png(layer_rgba, out_path)
        preview_items.append((sp['label'], layer_rgba))
        manifest_layers.append({
            'file': fname,
            'id': sp['id'],
            'label': sp['label'],
            'role': sp['role'],
            'why': sp['why'],
            'index': len(manifest_layers),
            'bbox': bbox,
            'area': round(area, 4),
        })

    # Write 3D depth map PNG
    d_u8 = np.clip(depth_map * 255.0, 0.0, 255.0).astype(np.uint8)
    depth_rgba = np.stack([d_u8, d_u8, d_u8, np.full_like(d_u8, 255)], axis=2)
    depth_fname = 'depth.png'
    _write_rgba_png(depth_rgba, out_dir / depth_fname)

    # Write contact sheet preview PNG for Stage 2 Vision LLM
    preview_bytes = _build_layers_contact_sheet(preview_items, out_dir / 'layers_preview.png')
    return manifest_layers, depth_fname, preview_bytes


def _default_choreography(layers: list[dict], label: str) -> list[dict]:
    """Deterministic material-aware 3D depth ordering, representation, and motion defaults per semantic role."""
    out = []
    subject_idx = 0
    for idx, layer in enumerate(layers):
        role = str(layer.get('role') or 'subject').lower()
        eid = layer.get('id') or f'layer_{idx}'
        name = layer.get('label') or eid.replace('_', ' ').title()
        stroke = 0.14
        stroke_scale = 1.0
        runs = None
        swing = None
        body = None
        drift = None
        render_mode = 'particles'
        notes = layer.get('why') or ''

        if role in ('sky', 'background'):
            render_mode = 'plane'
            depth = 0.52
            dots = 9000
            brush = 0.44
            z_relief = 0.10
            stroke = 0.14
            stroke_scale = 1.45
            drift = [0.0038, -0.0003]
            flows = [{'kind': 'curl', 'far': 0.0038, 'grain': 0.85, 'duration': 22.0, 'gust': 0.06}]
            runs = {'by': [0.045, -0.004], 'speed': 0.0045, 'round': True}
        elif role == 'far_landscape':
            render_mode = 'plane'
            depth = 0.30
            dots = 6400
            brush = 0.34
            z_relief = 0.16
            stroke = 0.08
            stroke_scale = 1.25
            drift = [0.0, 0.0]
            flows = [{'kind': 'curl', 'far': 0.0016, 'grain': 1.2, 'duration': 20.0, 'gust': 0.03}]
        elif role == 'water':
            depth = 0.04
            dots = 9500
            brush = 0.24
            z_relief = 0.20
            stroke = 0.34
            flows = [
                {'kind': 'swell', 'far': 0.011, 'duration': 5.2, 'waves': 2.2},
                {'kind': 'curl', 'far': 0.0055, 'grain': 2.6, 'duration': 7.0, 'gust': 0.18},
            ]
        elif role == 'ground':
            depth = -0.02
            dots = 7800
            brush = 0.24
            z_relief = 0.26
            stroke = 0.22
            flows = [{'kind': 'curl', 'far': 0.0036, 'grain': 2.6, 'duration': 9.5, 'gust': 0.14}]
        elif role == 'grass':
            depth = -0.05
            dots = 7600
            brush = 0.19
            z_relief = 0.24
            stroke = 0.48
            stroke_scale = 0.86
            flows = [
                {'kind': 'wave', 'far': 0.014, 'duration': 3.4, 'waves': 2.8, 'moves': 'across', 'along': 'across'},
                {'kind': 'curl', 'far': 0.011, 'grain': 4.0, 'duration': 3.2, 'gust': 0.45},
            ]
        elif role == 'grounded_structure':
            depth = -0.07
            dots = 7200
            brush = 0.19
            z_relief = 0.26
            stroke = 0.06
            stroke_scale = 0.92
            # Rock-solid rooted structure — minimal living breath so leaves & grass pop against it!
            flows = [{'kind': 'curl', 'far': 0.0012, 'grain': 1.6, 'duration': 18.0, 'gust': 0.02}]
        elif role == 'foliage':
            depth = -0.15
            dots = 14800
            brush = 0.21
            z_relief = 0.38
            stroke = 0.40
            stroke_scale = 0.94
            body = {'shape': 'hill', 'rise': 0.12}
            flows = [
                {'kind': 'curl', 'far': 0.0135, 'grain': 4.2, 'duration': 3.6, 'gust': 0.48},
                {'kind': 'wander', 'far': 0.0085, 'duration': 6.4, 'grain': 2.4, 'loose': 0.36},
            ]
        elif role in ('atmosphere', 'glow'):
            depth = -0.20
            dots = 4800
            brush = 0.20
            z_relief = 0.24
            stroke = 0.24
            flows = [{'kind': 'curl', 'far': 0.0065, 'grain': 1.8, 'duration': 10.0, 'gust': 0.18}]
        else:
            subject_idx += 1
            if not layer.get('id'):
                slug = re.sub(r'[^a-z0-9]+', '_', (label or 'subject').lower()).strip('_')[:24] or 'subject'
                eid = slug if subject_idx == 1 else f'{slug}_{subject_idx}'
                name = label.split('—')[0].strip() if (subject_idx == 1 and label) else f'Subject {subject_idx}'
            depth = round(-0.10 - (subject_idx - 1) * 0.07, 2)
            dots = 13500 if subject_idx == 1 else 8500
            brush = 0.20
            z_relief = 0.30
            flows = [{'kind': 'curl', 'far': 0.0036, 'grain': 2.4, 'duration': 10.0, 'gust': 0.12}]

        out.append({
            **layer,
            'id': eid,
            'label': name,
            'role': role,
            'renderMode': render_mode,
            'depth': depth,
            'dots': dots,
            'brush': brush,
            'zRelief': z_relief,
            'stroke': stroke,
            'strokeScale': stroke_scale,
            'drift': drift,
            'runs': runs,
            'swing': swing,
            'body': body,
            'flows': flows,
            'accents': [],
            'notes': notes,
        })
    return out


def _sanitize_flows(raw_flows, role: str = 'subject') -> list[dict]:
    """Validate & bound per-layer flows according to the layer's physical material role."""
    allowed_kinds = {'curl', 'wave', 'pulse', 'orbit', 'twist', 'wander', 'swell'}
    r = str(role or 'subject').lower()
    allow_wave = r in ('grass', 'water', 'foliage')
    is_solid = r in ('grounded_structure', 'far_landscape', 'sky', 'background')
    out = []
    if not isinstance(raw_flows, list):
        return out
    for fl in raw_flows[:3]:
        if not isinstance(fl, dict):
            continue
        kind = str(fl.get('kind') or '').lower()
        if kind not in allowed_kinds:
            continue
        dur = max(1.6, min(30.0, float(fl.get('duration') or 8.0)))
        clean: dict = {'kind': kind, 'duration': round(dur, 2)}
        if kind == 'curl':
            max_far = 0.0020 if r in ('grounded_structure', 'far_landscape') else (0.018 if r in ('foliage', 'grass') else 0.0075)
            max_gust = 0.08 if is_solid else (0.60 if r in ('foliage', 'grass') else 0.28)
            clean['far'] = round(max(0.0008, min(max_far, float(fl.get('far') or 0.004))), 4)
            clean['grain'] = round(max(0.6, min(5.2, float(fl.get('grain') or 2.2))), 2)
            clean['gust'] = round(max(0.02, min(max_gust, float(fl.get('gust') or 0.12))), 2)
        elif kind == 'wave':
            if not allow_wave:
                # Never warp solid landscapes, skies, or trunks like a waving sheet of paper!
                clean['kind'] = 'curl'
                clean['far'] = round(max(0.001, min(0.0035, float(fl.get('far') or 0.002))), 4)
                clean['grain'] = 2.0
                clean['gust'] = 0.06
            else:
                max_w = 0.022 if r == 'grass' else (0.016 if r == 'water' else 0.010)
                clean['far'] = round(max(0.003, min(max_w, float(fl.get('far') or 0.012))), 4)
                clean['waves'] = round(max(1.2, min(5.0, float(fl.get('waves') or 2.6))), 2)
                moves = str(fl.get('moves') or 'across').lower()
                along = str(fl.get('along') or 'across').lower()
                clean['moves'] = moves if moves in ('across', 'upright', 'depth') else 'across'
                clean['along'] = along if along in ('across', 'upright', 'depth') else 'across'
        elif kind == 'swell':
            if r != 'water':
                continue
            clean['far'] = round(max(0.003, min(0.020, float(fl.get('far') or 0.010))), 4)
            clean['waves'] = round(max(0.8, min(4.0, float(fl.get('waves') or 2.0))), 2)
        elif kind == 'wander':
            if is_solid:
                continue
            max_w = 0.013 if r in ('foliage', 'grass') else 0.008
            clean['far'] = round(max(0.002, min(max_w, float(fl.get('far') or 0.007))), 4)
            clean['grain'] = round(max(0.8, min(4.2, float(fl.get('grain') or 2.2))), 2)
            clean['loose'] = round(max(0.0, min(0.65, float(fl.get('loose') or 0.30))), 2)
        elif kind == 'pulse':
            if is_solid or r in ('ground', 'foliage', 'grass'):
                continue
            clean['far'] = round(max(0.002, min(0.02, float(fl.get('far') or 0.007))), 4)
            clean['waves'] = round(max(0.5, min(3.5, float(fl.get('waves') or 1.4))), 2)
        elif kind == 'orbit':
            clean['inner'] = round(max(0.4, min(2.5, float(fl.get('inner') or 1.1))), 2)
            clean['foot'] = round(max(0.4, min(2.5, float(fl.get('foot') or 1.0))), 2)
        elif kind == 'twist':
            if is_solid:
                continue
            clean['angle'] = round(max(-0.5, min(0.5, float(fl.get('angle') or 0.14))), 2)
            clean['waves'] = round(max(0.4, min(3.0, float(fl.get('waves') or 1.2))), 2)
        out.append(clean)
    return out


def _sanitize_accents(raw_accents, layer_depth: float) -> list[dict]:
    """Validate optional lightweight natural wind/pollen accent particles attached to a layer."""
    out = []
    if not isinstance(raw_accents, list):
        return out
    for idx, acc in enumerate(raw_accents[:2]):
        if not isinstance(acc, dict):
            continue
        clean_paths = []
        for path in (acc.get('paths') or [])[:4]:
            if not isinstance(path, list) or len(path) < 2:
                continue
            pts = []
            for pt in path[:10]:
                if isinstance(pt, list) and len(pt) >= 2:
                    pts.append([
                        round(_clamp_f(pt[0], -0.48, 0.48, 0.0), 4),
                        round(_clamp_f(pt[1], -0.46, 0.46, 0.0), 4),
                    ])
            if len(pts) >= 2:
                clean_paths.append(pts)
        if not clean_paths:
            continue
        out.append({
            'id': re.sub(r'[^a-z0-9_]+', '_', str(acc.get('id') or f'accent_{idx + 1}').lower()).strip('_')[:28] or f'accent_{idx + 1}',
            'label': str(acc.get('label') or 'Drifting Wind Motes').strip()[:44],
            'palette': _clean_palette(acc.get('palette'), ['#c63e28', '#e87830', '#f6c44e']),
            'paths': clean_paths,
            'dots': int(_clamp_f(acc.get('dots', 220), 60, 650, 220)),
            'speed': round(_clamp_f(acc.get('speed', 0.065), 0.02, 0.18, 0.065), 4),
            'size': round(_clamp_f(acc.get('size', 1.15), 0.55, 1.9, 1.15), 2),
            'depth': round(_clamp_f(acc.get('depth', layer_depth - 0.05), -0.35, 0.35, layer_depth - 0.05), 3),
            'spread': round(_clamp_f(acc.get('spread', 24.0), 4.0, 56.0, 24.0), 1),
        })
    return out


def _design_each_layer_with_vision_llm(
    src_bytes: bytes,
    src_mime: str,
    layers: list[dict],
    label: str,
    preview_bytes: bytes | None = None,
) -> list[dict]:
    """STAGE 2: Show the original illustration + extracted layer contact sheet to Claude Vision
    and ask about EACH layer: how to represent it on the 3D particle canvas, its 3D depth plane,
    its material-specific animation, and any natural wind/pollen accents."""
    defaults = _default_choreography(layers, label)
    info = designer.resolve_provider()
    if not info.get('ready'):
        return defaults

    roles_present = [str(l.get('role') or 'subject').lower() for l in defaults]
    playbook_block = playbook.retrieve_few_shot_block(roles_present, limit=7)

    system = (
        'You are the Per-Layer Canvas Director for Dotwork, a real-time 3D painterly multiplane engine (@dotwork/particle-shapes).\n'
        'You are given (1) the original illustration and (2) a contact sheet of the extracted RGBA layers (numbered left-to-right, top-to-bottom from index 0).\n'
        'For EACH extracted layer, decide:\n'
        '  1. REPRESENTATION (`renderMode`: `"plane"` or `"particles"`):\n'
        '     - Use `"renderMode": "plane"` for calm distant painted backdrops (`sky`, `far_landscape`) so sunlit skies and hazy distant mountains render as lush, continuous, gap-free painted surfaces unified under the live Oil Painting / Brushed shader pass (with gentle UV cloud `drift`: `[0.0038, -0.0003]` on `sky`), freeing 100% of the particle budget for foreground life!\n'
        '     - Use `"renderMode": "particles"` for ALL living foreground & midground elements (`ground`, `grass`, `grounded_structure`, `foliage`, `water`, `subject`) with rich dot budgets (`dots`), brush softness (`brush` 0.14..0.38), `strokeScale` (0.8..1.3), brushstroke slide `stroke` (0..0.65), 3D surface `zRelief` (0.08..0.44), and optional volumetric `body`: `{"shape":"hill","rise":0.10..0.18}`.\n'
        '  2. MULTIPLANE 3D DEPTH (`depth` from +0.55 farthest sky down to -0.24 nearest foreground):\n'
        '     - Spread background vs foreground BOLDLY so the scene has unmistakable Studio Ghibli multiplane depth!\n'
        '     - Typical spread: sky `+0.52`, distant mountains `+0.28..+0.34`, foreground hill `-0.02`, swaying grass `-0.05`, volumetric leaf canopy `-0.11` (wraps behind & around branches), gnarled tree trunk `-0.14` (so crisp dark twisting branches stay clearly readable inside the canopy!).\n'
        '     - IMPORTANT: Keep the tree trunk, canopy, grass, and hill grouped in the foreground plane (-0.02 to -0.16) so the roots stay solidly planted on the hill while the whole foreground separates BOLDLY from distant mountains (+0.30) and sky (+0.52)!\n'
        '  3. MATERIAL-SPECIFIC ANIMATION (`flows`, optional `drift`, optional `runs`, optional `swing`):\n'
        '     - `sky`: `renderMode: "plane"`, gentle cloud `drift`: `[0.0038, -0.0003]`.\n'
        '     - `far_landscape` (distant mountains): `renderMode: "plane"`, `drift: [0, 0]` — stillness in the distance makes foreground motion feel alive!\n'
        '     - `ground` (solid hill): grounded with soft surface shimmer (`curl` `far:0.0035, grain:2.6, duration:9.5`).\n'
        '     - `grass` (swaying grass blades): LIVELY WIND-SWEPT GRASS! Use `wave` (`far:0.013..0.019, duration:2.8..4.0, waves:2.4..3.6, moves:"across", along:"across"`) + fine gusty `curl` (`far:0.010..0.014, grain:3.8..4.6, duration:3.0..4.2, gust:0.42..0.52`) + high `stroke` (`0.42..0.58`)!\n'
        '     - `grounded_structure` (tree trunk, rocks, architecture): ROCK-SOLID ANCHORED (`curl` `far:0.0010..0.0014, duration:18`, NO `wave`, NO `swing`)!\n'
        '     - `foliage` (tree leaves, canopy, petals): LIVELY LEAF RUSTLE & CANOPY BREEZE! Use fine gusty `curl` (`far:0.012..0.017, grain:3.8..4.8, duration:3.2..4.6, gust:0.44..0.56`) + organic `wander` (`far:0.007..0.011, duration:5.8..7.8, grain:2.4, loose:0.35`) + subtle crown `swing` (`{"about":[cx,cy],"angle":0.016..0.026,"duration":6.8..9.0}`) + `stroke: 0.35..0.48`!\n'
        '  4. NATURAL ACCENTS (`accents`, optional, ONLY when physically faithful — NEVER random orbs!):\n'
        '     - For a windy autumn tree canopy, you MAY attach ONE lightweight `accents` stream of tiny crimson/gold wind-carried maple leaves drifting gently off the downwind edge of the canopy across the open sky (`dots: 140..260`, `palette` matching the real leaves, 2 gentle curved `paths` in [-0.46, 0.46]).\n'
        '     - Leave `accents: []` on layers that do not need detached particles.\n\n'
        + (playbook_block + '\n\n' if playbook_block else '')
        + 'Return ONLY compact valid JSON (no markdown fences):\n'
        '{ "parallax": 0.038, "layers": [ { "index": 0, "id": "...", "label": "...", "role": "sky|far_landscape|ground|grass|grounded_structure|foliage|water|subject", "renderMode": "plane|particles", "depth": 0.52, "zRelief": 0.14, "dots": 12000, "brush": 0.22, "strokeScale": 1.0, "stroke": 0.12, "drift": [0.0038, -0.0003], "body": null, "runs": null, "swing": null, "flows": [...], "accents": [], "notes": "Why this representation and motion." } ] }\n'
        'Total `dots` across `"particles"` layers should be around 38000-46000.'
    )

    desc_lines = [
        f'Illustration title: {label or "Untitled"}',
        f'Extracted semantic RGBA layers ({len(layers)}, ordered back-to-front, matching the contact sheet grid left-to-right, top-to-bottom):',
    ]
    for l in layers:
        desc_lines.append(
            f"  - index {l['index']}: id={l.get('id')}, label=\"{l.get('label')}\", role={l.get('role')}, "
            f"bbox={l.get('bbox')}, coverage={round(float(l.get('area', 0)) * 100, 1)}%, why=\"{l.get('why', '')}\""
        )
    desc_lines.append('Inspect every layer in the contact sheet against the original painting and design the optimal canvas representation, 3D depth, and physical motion for EACH layer.')

    images = [{'mime': src_mime, 'b64': base64.b64encode(src_bytes).decode('ascii'), 'label': 'original illustration'}]
    if preview_bytes:
        images.append({'mime': 'image/png', 'b64': base64.b64encode(preview_bytes).decode('ascii'), 'label': 'extracted layers contact sheet'})

    parallax_strength = 0.036
    try:
        raw = _call_vision_llm(system, '\n'.join(desc_lines), images, max_tokens=3200)
        parsed = _parse_llm_json(raw)
        llm_layers = parsed.get('layers')
        if 'parallax' in parsed:
            parallax_strength = round(_clamp_f(parsed.get('parallax'), 0.0, 0.052, 0.036), 4)
        if not isinstance(llm_layers, list):
            return defaults
    except Exception as err:
        print(f'[layer_pipeline] Stage 2 per-layer design failed: {err}', flush=True)
        return defaults

    by_idx = {int(item.get('index', -1)): item for item in llm_layers if isinstance(item, dict)}
    used_ids: set[str] = set()
    merged = []
    for base in defaults:
        idx = int(base['index'])
        spec = by_idx.get(idx)
        role = base['role']
        if not spec:
            merged.append({**base, 'parallaxStrength': parallax_strength})
            continue
        eid = _clean_id(spec.get('id'), base['id'], used_ids)
        role_out = str(spec.get('role') or role).strip().lower()
        if role_out not in playbook.VALID_ROLES:
            role_out = role
        rm_raw = str(spec.get('renderMode') or base.get('renderMode') or 'particles').strip().lower()
        render_mode = rm_raw if rm_raw in ('plane', 'particles') else base.get('renderMode', 'particles')
        # Keep foliage, grass, trunk, and water as living 3D particles; keep sky/far_landscape cleanly eligible for plane
        if role_out in ('foliage', 'grass', 'water'):
            render_mode = 'particles'
        clean_flows = _sanitize_flows(spec.get('flows'), role=role_out) or base['flows']
        depth = round(_clamp_f(spec.get('depth', base['depth']), -0.32, 0.56, base['depth']), 3)

        clean_drift = base.get('drift')
        if isinstance(spec.get('drift'), list) and len(spec['drift']) >= 2:
            clean_drift = [
                round(_clamp_f(spec['drift'][0], -0.02, 0.02, 0.0), 5),
                round(_clamp_f(spec['drift'][1], -0.008, 0.008, 0.0), 5),
            ]
        elif spec.get('drift') is None and 'drift' in spec:
            clean_drift = None

        # Optional gentle runs (only for sky/clouds/water/atmosphere)
        clean_runs = base.get('runs')
        if isinstance(spec.get('runs'), dict) and role in ('sky', 'background', 'atmosphere', 'glow', 'water'):
            r_by = spec['runs'].get('by')
            if isinstance(r_by, list) and len(r_by) >= 2:
                clean_runs = {
                    'by': [round(_clamp_f(r_by[0], -0.15, 0.15, 0.04), 4), round(_clamp_f(r_by[1], -0.06, 0.06, 0.0), 4)],
                    'speed': round(_clamp_f(spec['runs'].get('speed', 0.005), 0.001, 0.025, 0.005), 4),
                    'round': True,
                }
        elif spec.get('runs') is None and 'runs' in spec:
            clean_runs = None

        # Optional subtle canopy swing (ONLY for foliage / grass / hanging subjects — never trunks or mountains!)
        clean_swing = base.get('swing')
        if isinstance(spec.get('swing'), dict) and role in ('foliage', 'grass', 'subject'):
            ab = spec['swing'].get('about')
            if isinstance(ab, list) and len(ab) >= 2:
                clean_swing = {
                    'about': [round(_clamp_f(ab[0], -0.45, 0.45, 0.0), 3), round(_clamp_f(ab[1], -0.45, 0.45, 0.2), 3)],
                    'angle': round(_clamp_f(spec['swing'].get('angle', 0.018), 0.004, 0.036, 0.018), 4),
                    'duration': round(_clamp_f(spec['swing'].get('duration', 7.5), 3.5, 16.0, 7.5), 2),
                }

        # Optional volumetric 3D hill relief body (great for foliage canopy)
        clean_body = base.get('body')
        if isinstance(spec.get('body'), dict) and str(spec['body'].get('shape') or '').lower() == 'hill' and role in ('foliage', 'subject', 'ground'):
            clean_body = {
                'shape': 'hill',
                'rise': round(_clamp_f(spec['body'].get('rise', 0.12), 0.04, 0.22, 0.12), 3),
            }
        elif spec.get('body') is None and 'body' in spec:
            clean_body = None

        clean_accents = _sanitize_accents(spec.get('accents'), depth) if role in ('foliage', 'grass', 'atmosphere', 'glow') else []

        merged.append({
            **base,
            'id': eid,
            'label': str(spec.get('label') or base['label']).strip()[:48],
            'role': role_out,
            'renderMode': render_mode,
            'depth': depth,
            'zRelief': round(_clamp_f(spec.get('zRelief', base['zRelief']), 0.05, 0.52, base['zRelief']), 3),
            'dots': int(_clamp_f(spec.get('dots', base['dots']), 1800, 24000, base['dots'])),
            'brush': round(_clamp_f(spec.get('brush', base['brush']), 0.08, 0.48, base['brush']), 2),
            'strokeScale': round(_clamp_f(spec.get('strokeScale', base['strokeScale']), 0.72, 1.45, base['strokeScale']), 2),
            'stroke': round(_clamp_f(spec.get('stroke', base['stroke']), 0.0, 0.65, base['stroke']), 2),
            'drift': clean_drift,
            'runs': clean_runs,
            'swing': clean_swing,
            'body': clean_body,
            'flows': clean_flows,
            'accents': clean_accents,
            'notes': str(spec.get('notes') or base.get('notes') or '').strip()[:200],
            'parallaxStrength': parallax_strength,
        })

    # Normalize total dot budget ONLY across active particle layers (painted planes spend 0 dots!)
    particle_layers = [l for l in merged if l.get('renderMode') != 'plane']
    total_dots = sum(l['dots'] for l in particle_layers)
    if total_dots > 48000:
        scale = 45000.0 / float(total_dots)
        for l in particle_layers:
            l['dots'] = max(1800, int(round(l['dots'] * scale)))

    return merged


def _choreograph_with_vision_llm(
    src_bytes: bytes,
    src_mime: str,
    layers: list[dict],
    label: str,
) -> list[dict]:
    """Backwards-compatible wrapper to Stage 2 per-layer Vision director."""
    return _design_each_layer_with_vision_llm(src_bytes, src_mime, layers, label, preview_bytes=None)


HEX_COLOR_RE = re.compile(r'^#[0-9a-fA-F]{6}$')
ALLOWED_DESCRIBED_SHAPES = {
    'ball', 'ring', 'torus', 'torus knot', 'double helix',
    'galaxy', 'earth', 'maple', 'whirlwind', 'atom', 'flock', 'shell',
}


def _clean_hex(value, fallback: str) -> str:
    s = str(value or '').strip()
    if HEX_COLOR_RE.match(s):
        return s.lower()
    return fallback


def _clean_palette(raw, fallback: list[str], min_len: int = 3, max_len: int = 8) -> list[str]:
    if not isinstance(raw, list):
        return list(fallback)
    out = [_clean_hex(c, '') for c in raw]
    out = [c for c in out if c]
    if len(out) < min_len:
        return list(fallback)
    return out[:max_len]


def _clean_id(raw, fallback: str, used: set[str]) -> str:
    slug = re.sub(r'[^a-z0-9_]+', '_', str(raw or fallback).lower()).strip('_')[:28] or fallback
    eid = slug
    n = 2
    while eid in used:
        eid = f'{slug}_{n}'
        n += 1
    used.add(eid)
    return eid


def _clamp_f(val, lo: float, hi: float, default: float) -> float:
    try:
        v = float(val)
        if v != v:  # NaN
            return default
        return max(lo, min(hi, v))
    except Exception:
        return default


def _sanitize_scene_plan(raw_plan: dict) -> dict | None:
    """Validate and bound a Vision-emitted native 3D Dotwork scene blueprint."""
    if not isinstance(raw_plan, dict):
        return None

    used_ids: set[str] = set()
    mode = str(raw_plan.get('mode') or 'layered').lower()
    if mode not in ('primitives', 'hybrid', 'layered'):
        mode = 'layered'
    if mode == 'layered':
        # Scenic / organic paintings stay 100% faithful to the actual artwork via 3D depth-sculpted RGBA layers —
        # zero invented spheres, ripples, or threads.
        return None
    keep_rgba = bool(raw_plan.get('keepRgbaSubjects', mode == 'hybrid'))

    raw_bg = raw_plan.get('backdrop') if isinstance(raw_plan.get('backdrop'), dict) else {}
    bg_kind = str(raw_bg.get('kind') or ('rgba_background' if keep_rgba else 'starry_sky')).lower()
    if bg_kind not in ('starry_sky', 'dark_void', 'light_paper', 'rgba_background'):
        bg_kind = 'starry_sky'
    backdrop = {
        'kind': bg_kind,
        'palette': _clean_palette(
            raw_bg.get('palette'),
            ['#0a1628', '#122b4a', '#1d4a70', '#32728e', '#c8a632', '#f2cf4e', '#fae89c'],
        ),
        'dots': int(_clamp_f(raw_bg.get('dots', 7200), 1200, 12000, 7200)),
    }

    # Optional shared named palettes dictionary so multi-orb scenes stay compact & fast
    named_palettes: dict[str, list[str]] = {}
    if isinstance(raw_plan.get('palettes'), dict):
        for pname, pvals in raw_plan['palettes'].items():
            cleaned = _clean_palette(pvals, [], min_len=3, max_len=8)
            if cleaned:
                named_palettes[str(pname)] = cleaned

    def resolve_pal(raw_pal, fallback: list[str]) -> list[str]:
        if isinstance(raw_pal, str) and raw_pal in named_palettes:
            return list(named_palettes[raw_pal])
        return _clean_palette(raw_pal, fallback)

    spheres = []
    sphere_ids: set[str] = set()
    for idx, sp in enumerate((raw_plan.get('spheres') or [])[:48]):
        if not isinstance(sp, dict):
            continue
        at_raw = sp.get('at') if isinstance(sp.get('at'), list) and len(sp.get('at')) >= 2 else [0.0, 0.0]
        eid = _clean_id(sp.get('id'), f'orb_{idx + 1}', used_ids)
        sphere_ids.add(eid)
        spheres.append({
            'id': eid,
            'label': str(sp.get('label') or f'Orb {idx + 1}').strip()[:44],
            'at': [
                round(_clamp_f(at_raw[0], -0.45, 0.45, 0.0), 4),
                round(_clamp_f(at_raw[1], -0.43, 0.43, 0.0), 4),
            ],
            'size': round(_clamp_f(sp.get('size', 0.055), 0.022, 0.55, 0.055), 4),
            'depth': round(_clamp_f(sp.get('depth', 0.0), -0.42, 0.42, 0.0), 4),
            'palette': resolve_pal(
                sp.get('palette'),
                ['#2c1840', '#6e3488', '#d4689a', '#f8b48c', '#fff4d4'],
            ),
            'dots': int(_clamp_f(sp.get('dots', 480), 220, 8000, 480)),
            'spin': bool(sp.get('spin', False)),
            'float3d': bool(sp.get('float3d', True)),
            'ripple': bool(sp.get('ripple', False)),
            'halo': bool(sp.get('halo', False)),
        })

    ripples = []
    for idx, rp in enumerate((raw_plan.get('ripples') or [])[:16]):
        if not isinstance(rp, dict):
            continue
        at_raw = rp.get('at') if isinstance(rp.get('at'), list) and len(rp.get('at')) >= 2 else [0.0, 0.0]
        eid = _clean_id(rp.get('id'), f'ripple_{idx + 1}', used_ids)
        ripples.append({
            'id': eid,
            'label': str(rp.get('label') or f'Ripple Field {idx + 1}').strip()[:44],
            'at': [
                round(_clamp_f(at_raw[0], -0.45, 0.45, 0.0), 4),
                round(_clamp_f(at_raw[1], -0.43, 0.43, 0.0), 4),
            ],
            'size': round(_clamp_f(rp.get('size', 0.68), 0.08, 1.08, 0.68), 4),
            'rings': int(_clamp_f(rp.get('rings', 5), 2, 10, 5)),
            'depth': round(_clamp_f(rp.get('depth', 0.14), -0.35, 0.45, 0.14), 4),
            'speed': round(_clamp_f(rp.get('speed', 0.022), 0.006, 0.06, 0.022), 4),
            'dots': int(_clamp_f(rp.get('dots', 2200), 240, 6000, 2200)),
            'tilt': round(_clamp_f(rp.get('tilt', 0.0), -1.25, 1.25, 0.0), 3),
            'palette': _clean_palette(
                rp.get('palette'),
                ['#16627c', '#34a4c4', '#7ce2f2', '#dcfbfb'],
            ),
        })

    threads = []
    for idx, th in enumerate((raw_plan.get('threads') or [])[:4]):
        if not isinstance(th, dict):
            continue
        follows = [str(f) for f in (th.get('follows') or []) if str(f) in sphere_ids]
        raw_pts = []
        if not follows and isinstance(th.get('points'), list):
            for pt in th.get('points')[:24]:
                if isinstance(pt, list) and len(pt) >= 2:
                    raw_pts.append([
                        round(_clamp_f(pt[0], -0.46, 0.46, 0.0), 4),
                        round(_clamp_f(pt[1], -0.44, 0.44, 0.0), 4),
                        round(_clamp_f(pt[2] if len(pt) > 2 else 0.0, -0.3, 0.3, 0.0), 4),
                    ])
        if len(follows) < 2 and len(raw_pts) < 2:
            if len(spheres) >= 3 and idx == 0:
                follows = [s['id'] for s in spheres]
            else:
                continue
        eid = _clean_id(th.get('id'), f'golden_thread_{idx + 1}', used_ids)
        threads.append({
            'id': eid,
            'label': str(th.get('label') or 'Living Golden Thread').strip()[:44],
            'follows': follows,
            'points': raw_pts,
            'palette': _clean_palette(
                th.get('palette'),
                ['#d28a1a', '#f2be36', '#fde068', '#fff4b8', '#ffffff'],
            ),
            'width': round(_clamp_f(th.get('width', 0.0022), 0.001, 0.008, 0.0022), 4),
            'speed': round(_clamp_f(th.get('speed', 0.022), 0.005, 0.08, 0.022), 4),
            'loops': round(_clamp_f(th.get('loops', 0.42), 0.0, 1.2, 0.42), 2),
            'loopSize': round(_clamp_f(th.get('loopSize', 0.075), 0.02, 0.25, 0.075), 3),
            'loop': bool(th.get('loop', True)),
            'sparks': bool(th.get('sparks', True)),
            'dots': int(_clamp_f(th.get('dots', 4800), 1200, 8000, 4800)),
        })

    ribbons = []
    for idx, rb in enumerate((raw_plan.get('ribbons') or [])[:6]):
        if not isinstance(rb, dict):
            continue
        clean_paths = []
        for path in (rb.get('paths') or [])[:8]:
            if not isinstance(path, list) or len(path) < 2:
                continue
            pts = []
            for pt in path[:16]:
                if isinstance(pt, list) and len(pt) >= 2:
                    pts.append([
                        round(_clamp_f(pt[0], -0.48, 0.48, 0.0), 4),
                        round(_clamp_f(pt[1], -0.46, 0.46, 0.0), 4),
                    ])
            if len(pts) >= 2:
                clean_paths.append(pts)
        if not clean_paths:
            continue
        eid = _clean_id(rb.get('id'), f'ribbon_{idx + 1}', used_ids)
        ribbons.append({
            'id': eid,
            'label': str(rb.get('label') or f'Flowing Stream {idx + 1}').strip()[:44],
            'paths': clean_paths,
            'palette': _clean_palette(
                rb.get('palette'),
                ['#2c7aa8', '#68c4e8', '#b8f0ff', '#ffffff'],
            ),
            'speed': round(_clamp_f(rb.get('speed', 0.14), 0.02, 0.45, 0.14), 3),
            'dots': int(_clamp_f(rb.get('dots', 3600), 800, 9000, 3600)),
            'depth': round(_clamp_f(rb.get('depth', -0.04), -0.38, 0.38, -0.04), 3),
            'subStrands': int(_clamp_f(rb.get('subStrands', 3), 1, 7, 3)),
            'spread': round(_clamp_f(rb.get('spread', 14), 0, 40, 14), 1),
        })

    described = []
    for idx, ds in enumerate((raw_plan.get('described') or [])[:6]):
        if not isinstance(ds, dict):
            continue
        shape = str(ds.get('shape') or '').strip().lower()
        if shape not in ALLOWED_DESCRIBED_SHAPES:
            continue
        at_raw = ds.get('at') if isinstance(ds.get('at'), list) and len(ds.get('at')) >= 2 else [0.0, 0.0]
        eid = _clean_id(ds.get('id'), f'shape_{idx + 1}', used_ids)
        described.append({
            'id': eid,
            'label': str(ds.get('label') or shape.title()).strip()[:44],
            'shape': shape,
            'at': [
                round(_clamp_f(at_raw[0], -0.45, 0.45, 0.0), 4),
                round(_clamp_f(at_raw[1], -0.43, 0.43, 0.0), 4),
            ],
            'size': round(_clamp_f(ds.get('size', 0.48), 0.08, 1.05, 0.48), 4),
            'depth': round(_clamp_f(ds.get('depth', 0.0), -0.4, 0.4, 0.0), 3),
            'dots': int(_clamp_f(ds.get('dots', 4200), 800, 10000, 4200)),
            'colours': _clean_palette(
                ds.get('colours') or ds.get('palette'),
                ['#1c5d87', '#4ea8d4', '#f2ca4e', '#fff4c2'],
            ),
            'spinDuration': round(_clamp_f(ds.get('spinDuration', 24), 0, 90, 24), 1),
            'tilt': round(_clamp_f(ds.get('tilt', 0.35), -1.4, 1.4, 0.35), 3),
            'flows': _sanitize_flows(ds.get('flows')),
        })

    # Must have meaningful native 3D primitives to count as a semantic scene plan
    primitive_count = len(spheres) + len(ripples) + len(threads) + len(ribbons) + len(described)
    if primitive_count == 0:
        return None

    return {
        'mode': mode,
        'keepRgbaSubjects': keep_rgba,
        'suggestedLook': str(raw_plan.get('suggestedLook') or 'brushed').lower(),
        'ground': _clean_hex(raw_plan.get('ground'), '#0b0c10'),
        'backdrop': backdrop,
        'spheres': spheres,
        'ripples': ripples,
        'threads': threads,
        'ribbons': ribbons,
        'described': described,
        'summary': str(raw_plan.get('summary') or '').strip()[:200],
    }


def _parse_llm_json(raw: str) -> dict:
    """Parse JSON from an LLM reply, tolerating markdown fences and trailing commas."""
    text = str(raw or '').strip()
    if text.startswith('```'):
        text = re.sub(r'^```[a-zA-Z]*\s*', '', text)
        text = re.sub(r'\s*```$', '', text)
    m = re.search(r'\{[\s\S]*\}', text)
    if not m:
        raise ValueError('No JSON object found in model output')
    blob = m.group(0)
    try:
        return json.loads(blob)
    except json.JSONDecodeError:
        # Clean common LLM JSON quirks (trailing commas, single-line comments)
        cleaned = re.sub(r'(?m)//[^\n]*$', '', blob)
        cleaned = re.sub(r',\s*([}\]])', r'\1', cleaned)
        return json.loads(cleaned)


def _plan_semantic_scene_with_vision_llm(
    src_bytes: bytes,
    src_mime: str,
    label: str,
) -> dict | None:
    """Translate an illustration semantically into native 3D @dotwork/particle-shapes primitives
    (3D spheres, radial expanding ripples, live 3D calligraphic threads, flowing spline currents,
    and described 3D shapes), keeping RGBA cutouts ONLY when an organic illustrated hero needs them."""
    info = designer.resolve_provider()
    if not info.get('ready'):
        return None

    system = (
        'You are the Scene Architect for Dotwork, a real-time 3D painterly particle engine (@dotwork/particle-shapes).\n'
        'Your #1 RULE IS STRICT VISUAL FAITHFULNESS TO THE ILLUSTRATION. NEVER invent, hallucinate, or add objects that are NOT clearly drawn in the image!\n\n'
        'First classify the illustration into ONE of three modes:\n'
        'A) `"mode": "layered"` — USE THIS for painterly landscapes, nature scenes, trees, hills, boats, rivers, skies, animals, figures, '
        'or organic paintings (e.g. a maple tree on a hill, a boat on water, mountains & clouds, a butterfly) that do NOT consist of symbolic orbs/ripples/threads.\n'
        '   -> Return ONLY: `{ "mode": "layered", "summary": "Faithful 3D layered painting of ..." }`.\n'
        '   -> The engine will decompose the actual illustration into clean 3D depth-sculpted RGBA layers with natural living sway/drift and ZERO fake shapes.\n\n'
        'B) `"mode": "primitives"` — USE THIS ONLY when the illustration is explicitly made of symbolic/cosmic geometric forms '
        '(distinct drawn orbs/spheres/mandala circles, concentric ripple rings, golden connecting threads, atoms, galaxies, glowing halos) '
        'with no complex organic painted subject. Set `"keepRgbaSubjects": false`.\n\n'
        'C) `"mode": "hybrid"` — USE THIS ONLY when the illustration has BOTH an organic painted hero (like a botanical flower stalk) '
        'AND clearly drawn symbolic orbs, rings, or golden threads around it. Set `"keepRgbaSubjects": true` and `"backdrop": { "kind": "rgba_background" }` '
        '(or `"starry_sky"` only if the background is actually a dark starry night sky).\n\n'
        'STRICT ANTI-HALLUCINATION RULES (for modes B and C):\n'
        '- NEVER turn tree leaves, foliage clusters, clouds, flowers, rocks, or diffuse sunlight glare into `spheres`! '
        'Only emit `spheres` for LITERAL round orbs, planets, moons, or mandala circles clearly drawn in the illustration.\n'
        '- NEVER invent `ripples` unless concentric rings or pond/energy ripples are LITERALLY drawn in the illustration.\n'
        '- NEVER invent `threads` unless glowing filaments/threads are LITERALLY drawn in the illustration.\n'
        '- If in doubt on a scenic or organic painting, ALWAYS choose `"mode": "layered"`!\n\n'
        'Coordinate space (for modes B/C): x in [-0.44, +0.44] (left to right), y in [-0.42, +0.42] (top NEGATIVE, bottom POSITIVE), '
        'depth in [-0.35 (nearest foreground), +0.40 (farthest background)].\n'
        'Primitives available (for modes B/C only):\n'
        '1. `backdrop`: { "kind": "starry_sky|dark_void|light_paper|rgba_background", "palette": [5-7 hex], "dots": 6500 }\n'
        '2. `spheres`: { "id", "label", "at": [x, y], "size": 0.04..0.38, "depth": -0.25..0.35, "palette": "name"|[4-6 hex], "dots": 380..4500, "spin": bool, "float3d": bool, "ripple": bool, "halo": bool }\n'
        '3. `ripples`: { "id", "label", "at": [x, y], "size": 0.25..0.95, "rings": 3..8, "depth": 0.12, "speed": 0.016..0.032, "tilt": 0..1.1, "palette": [4 hex] }\n'
        '4. `threads`: { "id", "label", "follows": ["orb_1", ...], "palette": [5 hex], "width": 0.0022, "speed": 0.022, "loops": 0.35..0.7, "loopSize": 0.06..0.11, "loop": true, "sparks": true }\n'
        '5. `ribbons`: { "id", "label", "paths": [[[x,y], ...]], "palette": [4 hex], "speed": 0.08..0.24, "dots": 3200, "depth": -0.04, "subStrands": 3, "spread": 14 }\n'
        '6. `described`: { "id", "label", "shape": "ball|ring|torus|torus knot|double helix|galaxy|earth|maple|whirlwind|atom|flock|shell", "at": [x, y], "size", "depth", "dots", "colours": [4-6 hex], "spinDuration": 24, "tilt": 0..1.1 }\n\n'
        'Return ONLY compact valid JSON (no markdown fences, no commentary). '
        'When emitting multiple spheres, emit at most 28 key spheres (prioritizing the largest/most prominent orbs cleanly), '
        'define reusable color ramps in top-level `"palettes": { "name": ["#dark", "#mid", "#bright", "#glow"] }`, and reference by name so the JSON stays compact and valid.'
    )

    user_text = (
        f'Illustration title: {label or "Untitled Study"}\n'
        'Look carefully at what is ACTUALLY drawn in this illustration. '
        'If it is a scenic/organic painting (tree, landscape, boat, creature) without drawn orbs/ripples/threads, return {"mode":"layered",...}. '
        'Only emit 3D spheres/ripples/threads/described shapes that are genuinely present in the image.'
    )
    b64 = base64.b64encode(src_bytes).decode('ascii')
    images = [{'mime': src_mime, 'b64': b64, 'label': 'source illustration'}]

    for attempt in range(2):
        try:
            raw = _call_vision_llm(system, user_text, images, max_tokens=8192)
            parsed = _parse_llm_json(raw)
            if isinstance(parsed, dict) and str(parsed.get('mode') or '').lower() == 'layered':
                return None
            plan = _sanitize_scene_plan(parsed)
            if plan:
                return plan
        except Exception as err:
            print(f'[layer_pipeline] semantic scene plan attempt {attempt + 1} failed: {err}', flush=True)
    return None


def decompose_illustration(image_url: str, label: str = '', force: bool = False) -> dict:
    """3-stage semantic illustration pipeline:
    - Symbolic/cosmic illustrations -> native 3D @dotwork/particle-shapes primitives.
    - Painterly/organic illustrations ->
        Stage 1: Vision-planned semantic RGBA layer extraction + clean sky reconstruction + 3D depth map
        Stage 2: Per-layer Vision canvas representation & material-specific animation choreography
        Stage 3: Multiplane 3D depth layering & synchronized parallax metadata."""
    provider = active_layer_provider()
    tmp_dir = LAYERED_DIR / '_tmp'
    src_path, src_bytes = _resolve_input_image(image_url, tmp_dir)
    mime = 'image/png' if src_path.suffix.lower() == '.png' else 'image/jpeg'

    cache_key = hashlib.sha256(src_bytes + f'::{PIPELINE_VERSION}::{provider}'.encode('utf-8')).hexdigest()[:16]
    out_dir = LAYERED_DIR / cache_key
    manifest_file = out_dir / 'manifest.json'

    if manifest_file.is_file() and not force:
        try:
            cached = json.loads(manifest_file.read_text('utf-8'))
            if isinstance(cached, dict) and (cached.get('scenePlan') or cached.get('layers')):
                return cached
        except Exception:
            pass

    out_dir.mkdir(parents=True, exist_ok=True)
    keys = _resolve_media_keys()

    # Classify illustration: pure symbolic primitives/hybrid vs multiplane semantic layers
    scene_plan = _plan_semantic_scene_with_vision_llm(src_bytes, mime, label)
    need_rgba = (
        scene_plan is None
        or scene_plan.get('keepRgbaSubjects', False)
        or (scene_plan.get('backdrop') or {}).get('kind') == 'rgba_background'
    )

    layers_out = []
    depth_file = None
    preview_url = None
    parallax_strength = 0.036
    used_provider = 'vision-3d-primitives'

    if need_rgba:
        preview_bytes = None
        if provider == 'fal-qwen-layered' and keys['fal_key']:
            raw_layers, depth_file = _decompose_fal(src_bytes, mime, out_dir, keys['fal_key'])
            used_provider = f'vision-hybrid+{provider}' if scene_plan else provider
        elif provider == 'replicate-qwen-layered' and keys['replicate_token']:
            raw_layers, depth_file = _decompose_replicate(src_bytes, mime, out_dir, keys['replicate_token'])
            used_provider = f'vision-hybrid+{provider}' if scene_plan else provider
        elif scene_plan is None:
            # Stage 1: Vision-guided semantic multiplane extraction (+ optional local CoreML Depth Anything V2!)
            blueprint = _plan_layer_extraction_with_vision_llm(src_bytes, mime, label)
            if blueprint:
                try:
                    rgba, fg_mask = _dump_image_and_fg_mask(src_path, out_dir)
                    raw_layers, depth_file, preview_bytes = _extract_semantic_layers_np(rgba, fg_mask, blueprint, out_dir)
                    preview_url = f'/layered/{cache_key}/layers_preview.png'
                    coreml_model = _find_coreml_depth_model()
                    if coreml_model is not None and _run_coreml_depth(src_path, out_dir / 'depth_coreml.png', coreml_model):
                        depth_file = 'depth_coreml.png'
                        used_provider = 'coreml-vision-layers'
                    else:
                        used_provider = 'vision-semantic-layers'
                except Exception as err:
                    print(f'[layer_pipeline] Semantic numpy extraction fallback: {err}', flush=True)
                    raw_layers, depth_file = _decompose_apple_vision(src_path, out_dir)
                    used_provider = 'apple-vision'
            else:
                raw_layers, depth_file = _decompose_apple_vision(src_path, out_dir)
                used_provider = 'apple-vision'
        else:
            raw_layers, depth_file = _decompose_apple_vision(src_path, out_dir)
            used_provider = 'vision-hybrid+apple-vision'

        # Stage 2: Ask Vision model about EACH extracted layer (+ Playbook taste memory)
        choreographed = _design_each_layer_with_vision_llm(
            src_bytes, mime, raw_layers, label, preview_bytes=preview_bytes
        )
        if choreographed and 'parallaxStrength' in choreographed[0]:
            parallax_strength = float(choreographed[0]['parallaxStrength'])

        for layer in choreographed:
            if scene_plan:
                bg_kind = (scene_plan.get('backdrop') or {}).get('kind')
                if layer['role'] in ('background', 'sky') and bg_kind != 'rgba_background':
                    continue
                if layer['role'] not in ('background', 'sky') and not scene_plan.get('keepRgbaSubjects'):
                    continue
            layers_out.append({
                'id': layer['id'],
                'label': layer['label'],
                'role': layer['role'],
                'renderMode': layer.get('renderMode', 'particles'),
                'url': f'/layered/{cache_key}/{layer["file"]}',
                'bbox': layer.get('bbox', [0.0, 0.0, 1.0, 1.0]),
                'depth': layer['depth'],
                'zRelief': layer['zRelief'],
                'dots': layer['dots'],
                'brush': layer['brush'],
                'strokeScale': layer.get('strokeScale', 1.0),
                'stroke': layer.get('stroke', 0.14),
                'drift': layer.get('drift'),
                'runs': layer.get('runs'),
                'swing': layer.get('swing'),
                'body': layer.get('body'),
                'flows': layer['flows'],
                'accents': layer.get('accents') or [],
                'notes': layer.get('notes') or '',
            })

    manifest = {
        'ok': True,
        'version': PIPELINE_VERSION,
        'cacheKey': cache_key,
        'provider': used_provider,
        'sourceUrl': image_url,
        'depthUrl': f'/layered/{cache_key}/{depth_file}' if depth_file else None,
        'previewUrl': preview_url,
        'parallax': parallax_strength,
        'scenePlan': scene_plan,
        'layers': layers_out,
    }
    manifest_file.write_text(json.dumps(manifest, indent=2) + '\n', 'utf-8')
    return manifest


def rechoreograph_layers(cache_key: str, label: str = '') -> dict:
    """Fast Stage 2 re-run on already-extracted layers using the latest Living Studio Playbook."""
    clean_key = re.sub(r'[^a-zA-Z0-9_-]+', '', str(cache_key or ''))
    out_dir = LAYERED_DIR / clean_key
    manifest_file = out_dir / 'manifest.json'
    if not manifest_file.is_file():
        raise FileNotFoundError(f'No cached layers for cacheKey={clean_key}')
    manifest = json.loads(manifest_file.read_text('utf-8'))
    src_url = manifest.get('sourceUrl') or ''
    tmp_dir = LAYERED_DIR / '_tmp'
    src_path, src_bytes = _resolve_input_image(src_url, tmp_dir)
    mime = 'image/png' if src_path.suffix.lower() == '.png' else 'image/jpeg'
    preview_path = out_dir / 'layers_preview.png'
    preview_bytes = preview_path.read_bytes() if preview_path.is_file() else None

    raw_layers = []
    for idx, l in enumerate(manifest.get('layers') or []):
        url_tail = str(l.get('url') or '').rsplit('/', 1)[-1]
        raw_layers.append({
            'file': url_tail,
            'id': l.get('id'),
            'label': l.get('label'),
            'role': l.get('role') or 'subject',
            'why': l.get('notes') or '',
            'index': idx,
            'bbox': l.get('bbox') or [0.0, 0.0, 1.0, 1.0],
            'area': 0.35,
        })

    choreographed = _design_each_layer_with_vision_llm(
        src_bytes, mime, raw_layers, label or manifest.get('label') or '', preview_bytes=preview_bytes
    )
    parallax_strength = float(choreographed[0].get('parallaxStrength', 0.036)) if choreographed else 0.036
    manifest['parallax'] = parallax_strength
    manifest['layers'] = [
        {
            'id': l['id'],
            'label': l['label'],
            'role': l['role'],
            'renderMode': l.get('renderMode', 'particles'),
            'url': f'/layered/{clean_key}/{l["file"]}',
            'bbox': l.get('bbox', [0.0, 0.0, 1.0, 1.0]),
            'depth': l['depth'],
            'zRelief': l['zRelief'],
            'dots': l['dots'],
            'brush': l['brush'],
            'strokeScale': l.get('strokeScale', 1.0),
            'stroke': l.get('stroke', 0.14),
            'drift': l.get('drift'),
            'runs': l.get('runs'),
            'swing': l.get('swing'),
            'body': l.get('body'),
            'flows': l['flows'],
            'accents': l.get('accents') or [],
            'notes': l.get('notes') or '',
        }
        for l in choreographed
    ]
    manifest_file.write_text(json.dumps(manifest, indent=2) + '\n', 'utf-8')
    return manifest


def regenerate_entity_layer(
    prompt: str,
    entity_id: str,
    project_title: str = '',
    scene_image_data_url: str = '',
) -> dict:
    """Regenerate a single selected entity as an isolated transparent RGBA layer (PNG via fal/Flux, or rich painterly SVG via Claude/Gemini)."""
    LAYERED_DIR.mkdir(parents=True, exist_ok=True)
    uid = 'regen_' + hex(int(time.time() * 1000))[2:] + '_' + uuid.uuid4().hex[:5]
    keys = _resolve_media_keys()

    # Provider 1: fal.ai Flux + transparent background removal (when FAL_KEY is configured)
    if keys['fal_key']:
        headers = {'Authorization': f'Key {keys["fal_key"]}'}
        gen_prompt = (
            f'{prompt}, isolated single subject centered on a clean solid dark background, '
            f'painterly luminous gouache art style, no text, no border, high detail'
        )
        flux_res = _http_json(
            'https://fal.run/fal-ai/flux/schnell',
            {'prompt': gen_prompt, 'image_size': 'landscape_4_3', 'num_images': 1},
            headers,
            timeout=90,
        )
        imgs = flux_res.get('images') or []
        if imgs and isinstance(imgs[0], dict) and imgs[0].get('url'):
            raw_url = imgs[0]['url']
            try:
                rmbg = _http_json(
                    'https://fal.run/fal-ai/bria/background/remove',
                    {'image_url': raw_url},
                    headers,
                    timeout=90,
                )
                cut_url = (rmbg.get('image') or {}).get('url') or raw_url
            except Exception:
                cut_url = raw_url
            dest = LAYERED_DIR / f'{uid}.png'
            dest.write_bytes(_download_bytes(cut_url))
            return {
                'ok': True,
                'provider': 'fal-flux',
                'paintingName': uid,
                'imageUrl': f'/layered/{uid}.png',
            }

    # Provider 2: Vision LLM (Claude / Gemini) rich painterly transparent SVG illustration
    info = designer.resolve_provider()
    if not info.get('ready'):
        return {'ok': False, 'error': 'No AI provider configured (add FAL_KEY, ANTHROPIC_API_KEY, or GEMINI_API_KEY).'}

    system = (
        'You are a master painterly illustrator creating an isolated subject on a TRANSPARENT background '
        'for a living 3D dot-painting canvas. Output ONLY a single valid standalone SVG document '
        '(<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 720" width="960" height="720">...</svg>) '
        'with NO markdown fences and NO commentary.\n'
        'STRICT RULES:\n'
        '- NO background rectangle! Leave the canvas 100% transparent around the subject.\n'
        '- Center the subject richly within roughly 20%-80% of the 960x720 canvas so it fills its frame cleanly.\n'
        '- Use rich radialGradient / linearGradient fills, layered translucent organic paths, delicate veins/highlights/spots, '
        'and luminous rim details so when sampled into 14,000 painter dots it looks genuinely handcrafted and radiant.'
    )

    user_msg = (
        f'Project: {project_title or "Living Study"}\n'
        f'Entity being regenerated: {entity_id}\n'
        f'Art direction: {prompt}\n'
        'Generate the isolated transparent painterly SVG now.'
    )

    images = []
    if scene_image_data_url.startswith('data:image/'):
        m = re.match(r'^data:(image/[a-zA-Z0-9.+-]+);base64,(.+)$', scene_image_data_url, re.S)
        if m:
            images.append({'mime': m.group(1).lower(), 'b64': m.group(2), 'label': 'current scene style reference'})

    raw = _call_vision_llm(system, user_msg, images, max_tokens=4000)

    m_svg = re.search(r'<svg[\s\S]*?</svg>', raw, re.I)
    if not m_svg:
        return {'ok': False, 'error': 'Model did not return valid SVG artwork.'}

    svg_text = m_svg.group(0)
    if 'xmlns=' not in svg_text[:120]:
        svg_text = svg_text.replace('<svg', '<svg xmlns="http://www.w3.org/2000/svg"', 1)
    dest = LAYERED_DIR / f'{uid}.svg'
    dest.write_text(svg_text, 'utf-8')
    return {
        'ok': True,
        'provider': f'{info["provider"]}-svg',
        'paintingName': uid,
        'imageUrl': f'/layered/{uid}.svg',
    }
