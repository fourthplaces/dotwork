# Dotwork Universal Surface Stream Protocol (`v1`)

A minimal, target-agnostic binary + JSON WebSocket contract for streaming **live interactive native UI surfaces** (SwiftUI, Jetpack Compose, Android `scrcpy`, Flutter, Godot, Qt, or remote macOS/Linux VMs) into Dotwork Studio — and tunneling cleanly through authenticated HTTP/WS reverse proxies (including Mothership's `SurfaceProxy` over Tailscale) with **zero WebRTC / ICE / TURN / SDP** complexity.

---

## 1. Architecture Boundaries

```text
Studio (`@dotwork/studio` — 100% blind to target toolchains & codecs)
  └── StageHost (`defineStreamSurfacePlugin()` in `@dotwork/code-runtime`)
        │  WebSocket: /api/dotwork/sessions/{id}/surface-stream/{*path}
        ▼
dotwork-server (`surface_runner.rs` — blind process supervisor + WS proxy)
  ├── External runner discovery: `engines/<name>/runner.json` (zero Rust core edits!)
  └── Built-in leaf adapters:    `runners/swiftui.rs` (macOS offscreen NSWindow + VideoToolbox)
        │  Loopback WebSocket: ws://127.0.0.1:<ephemeralPort>/
        ▼
Target Surface Runner Process (SwiftUI / Compose / Flutter / scrcpy / VM)
```

### Invariants
1. **Zero core coupling:** `@dotwork/studio`, `@dotwork/ui`, and `surface_runner.rs` never import Swift, Kotlin, Android, or video codec internals.
2. **Loopback-only + process-group cleanup:** Runners bind strictly to `127.0.0.1:<ephemeralPort>`, emit `READY port=<N>` on stdout, and are reaped automatically (`kill_on_drop(true)`) on eviction or server shutdown.
3. **External runner sandbox:** `engines/<name>/runner.json` entries must resolve strictly inside `engines/<name>/` (no `..` traversal) and use an allowlisted runtime (`node`, `python3`, `java`, `swift`) or an engine-local executable.
4. **Proxy-friendly:** Relative HTTP + WebSocket URLs pass straight through Vite dev proxy and Mothership's `/proxy/surfaces/{id}/...` (`SurfaceProxy`) with zero hardcoded ports.

---

## 2. Binary Wire Framing (Server → Client)

Every binary WebSocket message carries a **12-byte little-endian header** followed by raw payload bytes:

| `msgType` (byte 0) | Name | Header bytes `1..11` | Payload |
|---|---|---|---|
| `0x01` | `VideoConfig` | `1..3`: reserved · `4..5`: `codedWidth` (`u16 LE`) · `6..7`: `codedHeight` (`u16 LE`) · `8..10`: H.264 `profile`, `compat`, `level` (`u8×3`) · `11`: reserved | Raw ISO 14496-15 **`avcC`** box bytes (passed directly as `VideoDecoderConfig.description`, configuring `avc1.PPCCLL` **synchronously** before the next IDR chunk arrives). |
| `0x02` | `LosslessPng` | `1..3`: reserved · `4..5`: `pixelWidth` (`u16 LE`) · `6..7`: `pixelHeight` (`u16 LE`) · `8..11`: `seq` (`u32 LE`) | Raw PNG bytes. Used for: **(a)** instant 1-frame razor-sharp first paint (zero HW decoder cold-start lag), **(b)** lossless idle-settle sharpness after motion stops, and **(c)** PNG-only runners with `h264: false`. |
| `0x03` | `H264Chunk` | `1`: flags (`bit 0 = isKeyframe`) · `2..3`: reserved · `4..7`: `seq` (`u32 LE`) · `8..11`: `timestampUs` (`u32 LE`) | Raw **AVCC** length-prefixed NALUs (4-byte big-endian length prefix per NALU — native output of Apple `VideoToolbox` `CMBlockBuffer`, zero Annex-B conversion). |

### Production Codec Rules (Empirically Proven)
- **Even-dimension clamping (`clampEven`):** Always clamp pixel dimensions to even integers (`64..4096`) before creating `VTCompressionSession` / YUV420 encoders.
- **PNG-first + H.264-motion + PNG-settle:** Emit `0x02` PNG on initial connect/resize (eliminating hardware `VideoToolbox` 3–4 frame cold-start buffering), stream `0x03` H.264 (`avc1.42002a` Baseline, `RealTime = true`, `AllowFrameReordering = false`) at 60 fps during interaction/animation, and push one `0x02` lossless PNG settle frame when idle before sleeping at `0%` CPU.
- **Synchronous `VideoDecoder.configure()`:** Never `await` inside `ws.onmessage` before `decoder.configure(cfg)` or the immediately following `0x03` IDR keyframe will be dropped.
- **AppKit modal-loop safety (macOS):** Run `NWListener` on a background `ioQueue` and post pointer events via thread-safe `NSApp.postEvent(ev, atStart: false)` so `NSTextField` / `NSSlider` nested modal mouse-tracking loops never deadlock.

---

## 3. JSON Control & Geometry Channel (Bidirectional Text WS Frames)

### Server → Client
- **`hello`:** `{ "type": "hello", "target": "swiftui", "capabilities": { "h264": true, "losslessSettle": true, "input": true, "rects": true }, "components": [...], "component": "...", "width": 393, "height": 852, "pixelWidth": 786, "pixelHeight": 1704, "scale": 2, "colorScheme": "dark" }`
- **`rects`:** `{ "type": "rects", "width": 393, "height": 852, "scale": 2, "rects": { "<runtimeId>": { "x": 20, "y": 80, "width": 140, "height": 64, "sourceId": "<sourceId>" } } }` — 1:1 logical coordinates feeding Studio's Design Mode hover/selection & `hitTest` (optional `sourceId` maps repeated component instances `<sourceId>@0`, `<sourceId>@1` back to their canonical `.pc` AST node).
- **`stats`:** `{ "type": "stats", "idle": true, "framesEncoded": 26, "avgCaptureMs": 2.1, "avgEncodeMs": 0.16 }`

### Client → Server
- **`pointer`:** `{ "type": "pointer", "action": "down" | "drag" | "move" | "up" | "click", "x": 196, "y": 420 }`
- **`wheel`:** `{ "type": "wheel", "x": 196, "y": 420, "deltaX": 0, "deltaY": 120 }`
- **`key`:** `{ "type": "key", "action": "text" | "backspace" | "enter" | "escape" | "releaseModifiers", "text": "a" }` (`blur` / `visibilitychange` always sends `releaseModifiers`).
- **`resize`:** `{ "type": "resize", "width": 820, "height": 1180, "scale": 2 }`
- **`colorScheme`:** `{ "type": "colorScheme", "value": "dark" | "light" }`
- **`component`:** `{ "type": "component", "name": "PulseWorkoutsScreen" }`
- **`requestKeyframe`:** `{ "type": "requestKeyframe" }`

---

## 4. External Engine Runner Manifest (`engines/<name>/runner.json`)

Any custom engine can provide live streaming without touching Dotwork Rust or Studio code:

```json
{
  "targetId": "compose",
  "runtime": "node",
  "entry": "runner.mjs",
  "args": ["{port}"]
}
```

`dotwork-server` injects `DOTWORK_TARGET_ID`, `DOTWORK_COMPILED_JSON` (path to the compiled `TargetEngine` output JSON), and `DOTWORK_PC_PATH`, waits for `READY port=<N>` on stdout, and proxies `/api/dotwork/sessions/{id}/surface-stream/{*path}` to `ws://127.0.0.1:<port>/`.

---

## 5. Shared Cross-Repo Implementation (`fourthplaces/shared`)

The canonical domain-free wire codec, macOS VideoToolbox/Network Swift core, and browser WebCodecs + PNG `<canvas>` decoder live in `fourthplaces/shared` and are consumed by both **Dotwork** and **Mothership** (`M-25`):

- `rust/surface-stream` (`surface-stream`) — 0-dependency 12-byte wire codec + embedded `SWIFT_STREAM_CORE`.
- `swift/SurfaceStreamCore.swift` — composable `SurfaceWire`, `SurfaceH264Encoder`, and `SurfaceWebSocketHub`.
- `ts/surface-stream` (`@fourthplaces/surface-stream`) — 0-dependency wire codec (`.`) and `SurfaceCanvasDecoder` (`./browser`).

- **Mothership `SurfaceProxy`:** Because this protocol uses strictly relative HTTP + RFC 6455 WebSockets (`<= 16 MB` frames), Dotwork Studio's live 60 fps native streams tunnel cleanly through Mothership's authenticated `/proxy/surfaces/{id}/...` proxy over Tailscale with zero changes to Mothership.
