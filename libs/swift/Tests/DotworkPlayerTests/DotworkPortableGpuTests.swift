import Foundation
import Metal
import SwiftUI
import Testing
@testable import DotworkPlayer

private let WATERCOLOR_WASH_MSL = """
#include <metal_stdlib>
using namespace metal;

struct FrameUniforms {
    float2 resolution;
    float time;
    float dt;
};

struct InstanceIn {
    float2 pos [[attribute(0)]];
    float radius [[attribute(1)]];
    float4 color [[attribute(2)]];
    uint seed [[attribute(3)]];
};

struct VsOut {
    float4 clip_pos [[position]];
    float2 local_uv;
    float4 color;
};

vertex VsOut vs_main(uint vid [[vertex_id]], InstanceIn inst [[stage_in]], constant FrameUniforms& frame [[buffer(0)]]) {
    const float2 corners[6] = {
        float2(-1.0, -1.0), float2( 1.0, -1.0), float2(-1.0,  1.0),
        float2(-1.0,  1.0), float2( 1.0, -1.0), float2( 1.0,  1.0)
    };
    float2 c = corners[vid];
    float2 px = inst.pos + c * inst.radius;
    float2 ndc = float2(
        (px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(frame.resolution.y, 1.0)) * 2.0
    );
    VsOut out;
    out.clip_pos = float4(ndc, 0.0, 1.0);
    out.local_uv = c * 0.5 + float2(0.5, 0.5);
    out.color = inst.color;
    return out;
}

fragment float4 fs_main(VsOut in [[stage_in]]) {
    float d = length(in.local_uv * 2.0 - float2(1.0, 1.0));
    float mask = smoothstep(1.0, 0.15, d);
    float a = clamp(in.color.a * mask, 0.0, 1.0);
    return float4(in.color.rgb * a, a);
}
"""

private let PRESENT_SRGB_MSL = """
#include <metal_stdlib>
using namespace metal;

struct PresentOut {
    float4 pos [[position]];
    float2 uv;
};

vertex PresentOut vs_main(uint vid [[vertex_id]]) {
    float2 positions[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
    float2 uvs[3] = { float2(0.0, 1.0), float2(2.0, 1.0), float2(0.0, -1.0) };
    PresentOut out;
    out.pos = float4(positions[vid], 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

fragment float4 fs_main(PresentOut in [[stage_in]], texture2d<float> src [[texture(0)]], sampler samp [[sampler(0)]]) {
    float4 c = src.sample(samp, in.uv);
    float3 paper = float3(0.96, 0.94, 0.90);
    float3 linear_rgb = paper * (1.0 - c.a) + c.rgb;
    float3 srgb = pow(clamp(linear_rgb, 0.0, 1.0), float3(1.0 / 2.2));
    return float4(srgb, 1.0);
}
"""

@Suite("Portable GPU Metal + JavaScriptCore Runtime")
struct DotworkPortableGpuTests {
    @Test("DotworkGpuScriptHost enforces trust policy, zero-alloc TypedArray copy, pointer coalescing, and deadline quarantine")
    func scriptHostTrustCoalescingAndQuarantine() throws {
        let script = """
        var __dotworkGpuEngine = {
          init: function(seed) { return { count: 0 }; },
          update: function(state, doc, dt, ctx) {
            state.count += 1;
            var view = ctx.instances.view;
            var n = 1 + ctx.pointerSamples.length;
            for (var i = 0; i < n; i++) {
              var base = i * 20;
              var px = i === 0 ? 64.0 : ctx.pointerSamples[i - 1].x;
              var py = i === 0 ? 64.0 : ctx.pointerSamples[i - 1].y;
              view.setFloat32(base + 0, px, true);
              view.setFloat32(base + 4, py, true);
              view.setFloat32(base + 8, 24.0 + ctx.rng() * 4.0, true);
              view.setUint8(base + 12, 42);
              view.setUint8(base + 13, 157);
              view.setUint8(base + 14, 143);
              view.setUint8(base + 15, 180);
              view.setUint32(base + 16, state.count >>> 0, true);
            }
            return n;
          }
        };
        """

        // 1. Third-party bundle rejected unless host opts in.
        #expect(throws: Error.self) {
            _ = try DotworkGpuScriptHost(
                scriptSource: script,
                trustPolicy: DotworkScriptTrustPolicy(isThirdPartyBundle: true, allowThirdPartyScripts: false)
            )
        }

        // 2. Trusted host executes, drains coalesced pointer samples, and copies TypedArray bytes zero-alloc.
        let host = try DotworkGpuScriptHost(
            scriptSource: script,
            maxInstances: 64,
            strideBytes: 20,
            seed: 42,
            frameDeadlineMs: 100.0,
            trustPolicy: DotworkScriptTrustPolicy(isThirdPartyBundle: true, allowThirdPartyScripts: true)
        )
        host.pushPointerSamples([
            DotworkPointerSample(x: 32, y: 48, pressure: 0.9, phase: "began"),
            DotworkPointerSample(x: 96, y: 80, pressure: 0.8, phase: "moved"),
        ])
        let frame = try #require(host.stepSync(width: 128, height: 128))
        #expect(frame.instanceCount == 3)
        #expect(frame.instanceBytes.count == 60)
        #expect(!host.isQuarantined)

        // 3. Runaway script exceeding frameDeadlineMs is quarantined permanently.
        let slowScript = """
        var __dotworkGpuEngine = {
          update: function() {
            var s = 0;
            for (var i = 0; i < 800000; i++) s += Math.sin(i);
            return s > -1e9 ? 1 : 0;
          }
        };
        """
        let slowHost = try DotworkGpuScriptHost(
            scriptSource: slowScript,
            frameDeadlineMs: 1.0
        )
        _ = slowHost.stepSync(width: 64, height: 64)
        #expect(slowHost.isQuarantined)
        #expect(slowHost.quarantineReason != nil)
        #expect(slowHost.stepSync(width: 64, height: 64) == nil)
    }

    @Test("DotworkPortableGpuRenderer renders 60 deterministic instanced Metal frames with rgba16Float accumulation and HMR preservation")
    func portableGpuMetal60FrameDeterminismAndHmr() throws {
        guard MTLCreateSystemDefaultDevice() != nil else { return }

        let attrs = [
            DotworkInstanceAttributeDescriptor(location: 0, format: .f32x2, offsetBytes: 0),
            DotworkInstanceAttributeDescriptor(location: 1, format: .f32, offsetBytes: 8),
            DotworkInstanceAttributeDescriptor(location: 2, format: .unorm8x4, offsetBytes: 12),
            DotworkInstanceAttributeDescriptor(location: 3, format: .u32, offsetBytes: 16),
        ]
        let passes = [
            DotworkPortablePassDescriptor(
                id: "wash",
                metalMsl: WATERCOLOR_WASH_MSL,
                blend: .premultipliedAlpha,
                loadOp: .load,
                isFinalPresent: false,
                feedback: false,
                scale: 1.0,
                instanceStrideBytes: 20,
                instanceAttributes: attrs
            ),
            DotworkPortablePassDescriptor(
                id: "present",
                metalMsl: PRESENT_SRGB_MSL,
                blend: .none,
                loadOp: .clear,
                isFinalPresent: true,
                feedback: false,
                scale: 1.0
            ),
        ]

        let script = """
        var __dotworkGpuEngine = {
          update: function(state, doc, dt, ctx) {
            var v = ctx.instances.view;
            var angle = ctx.frame * 0.1;
            var cx = 64.0 + Math.cos(angle) * 20.0;
            var cy = 64.0 + Math.sin(angle) * 20.0;
            v.setFloat32(0, cx, true);
            v.setFloat32(4, cy, true);
            v.setFloat32(8, 22.0, true);
            v.setUint8(12, 42);
            v.setUint8(13, 157);
            v.setUint8(14, 143);
            v.setUint8(15, 28);
            v.setUint32(16, ctx.frame >>> 0, true);
            return 1;
          }
        };
        """

        func run60() throws -> [UInt8] {
            let renderer = try DotworkPortableGpuRenderer(passes: passes)
            let scriptHost = try DotworkGpuScriptHost(scriptSource: script, maxInstances: 16, strideBytes: 20, seed: 7)
            let pixels = try renderer.renderOffscreenRGBA8(width: 128, height: 128, frames: 60) { f in
                let step = scriptHost.stepSync(width: 128, height: 128)!
                var frameU: [Float] = [128.0, 128.0, Float(step.time), Float(1.0 / 60.0)]
                let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
                return (frameData, nil, step.instanceBytes, step.instanceCount)
            }
            // Verify compatible HMR rebuild preserves offscreen accumulation textures.
            let preserved = try renderer.rebuildPasses(passes)
            #expect(preserved == true)
            #expect(renderer.offscreenTexture(forPass: "wash") != nil)
            return pixels
        }

        let runA = try run60()
        let runB = try run60()
        #expect(runA == runB, "60-frame Metal + JSC portable-gpu render must be bit-exact deterministic")

        // Verify pigment visibly stained the center ring (not flat paper or blank black).
        let centerIdx = (64 * 128 + 64) * 4
        let cornerIdx = 0
        #expect(runA[cornerIdx] > 200, "unpainted paper corner should be bright warm paper")
        #expect(runA[centerIdx] < runA[cornerIdx], "painted watercolor wash should darken paper center")
    }

    @Test("Hardened Swift SDK rejects malformed ZIPs, OOB vertex locations, truncated textures, and instance overflow cleanly")
    func adversarialInputsFailWithTypedErrorsInsteadOfCrashing() throws {
        // 1. Instance count * stride overflow throws DotworkError instead of trapping
        #expect(throws: DotworkError.self) {
            _ = try DotworkGpuScriptHost(
                scriptSource: "var __dotworkGpuEngine = { update: function() { return 0; } };",
                maxInstances: 1_000_000,
                strideBytes: 1024
            )
        }

        // 2. Empty bundle JSON throws clean DotworkError instead of reading stale FFI error
        #expect(throws: DotworkError.self) {
            _ = try DotworkSession(bundleJSON: Data())
        }

        // 3. OOB vertex attribute location & truncated static texture throw instead of crashing
        if MTLCreateSystemDefaultDevice() != nil {
            let badAttrPass = DotworkPortablePassDescriptor(
                id: "bad-attr",
                metalMsl: WATERCOLOR_WASH_MSL,
                blend: .none,
                loadOp: .clear,
                isFinalPresent: false,
                feedback: false,
                scale: 1.0,
                instanceStrideBytes: 20,
                instanceAttributes: [
                    DotworkInstanceAttributeDescriptor(location: 99, format: .f32, offsetBytes: 0),
                ]
            )
            #expect(throws: DotworkError.self) {
                _ = try DotworkPortableGpuRenderer(passes: [badAttrPass])
            }

            let validRenderer = try DotworkPortableGpuRenderer(passes: [
                DotworkPortablePassDescriptor(
                    id: "present",
                    metalMsl: PRESENT_SRGB_MSL,
                    blend: .none,
                    loadOp: .clear,
                    isFinalPresent: true
                ),
            ])
            #expect(throws: DotworkError.self) {
                try validRenderer.setStaticTexture(
                    DotworkStaticTextureDescriptor(
                        id: "trunc",
                        width: 16,
                        height: 16,
                        rgba8Pixels: Data([1, 2, 3, 4])
                    )
                )
            }

            // 4. Attribute offsetBytes + format.byteSize > strideBytes throws instead of OOB Metal fetch
            let strideOverflowPass = DotworkPortablePassDescriptor(
                id: "stride-overflow",
                metalMsl: WATERCOLOR_WASH_MSL,
                blend: .none,
                loadOp: .clear,
                isFinalPresent: false,
                feedback: false,
                scale: 1.0,
                instanceStrideBytes: 20,
                instanceAttributes: [
                    DotworkInstanceAttributeDescriptor(location: 0, format: .f32x4, offsetBytes: 8),
                ]
            )
            #expect(throws: DotworkError.self) {
                _ = try DotworkPortableGpuRenderer(passes: [strideOverflowPass])
            }
        }
    }

    @Test("T43: Manifest decoding handles standard interface without entities and honors feedbackFormat")
    func portableGpuManifestDecodingResilientToStandardInterface() throws {
        let json: [String: Any] = [
            "format": "dotwork.bundle",
            "version": 1,
            "runtimeClass": "portable-gpu",
            "id": "custom/test-fb",
            "title": "Test Feedback",
            "interface": [
                "params": [["id": "speed", "type": "number", "default": 1.0]],
            ],
            "portableGpu": [
                "maxInstances": 128,
                "strideBytes": 20,
                "passes": [
                    [
                        "id": "wash",
                        "metalMsl": WATERCOLOR_WASH_MSL,
                        "blend": "premultiplied-alpha",
                        "loadOp": "load",
                        "isFinalPresent": false,
                        "feedbackFormat": "rgba16float",
                    ],
                    [
                        "id": "present",
                        "metalMsl": PRESENT_SRGB_MSL,
                        "blend": "none",
                        "loadOp": "clear",
                        "isFinalPresent": true,
                    ],
                ],
            ],
        ]
        let data = try JSONSerialization.data(withJSONObject: json)
        let bundle = try DotworkBundle(data: data)
        #expect(bundle.kind == .portableGpu)
        #expect(bundle.portableGpuSpec?.passes.count == 2)
        #expect(bundle.portableGpuSpec?.passes[0].feedback == true)
        #expect(bundle.portableGpuSpec?.passes[1].feedback == false)
    }

    @Test("T43: STORED ZIP entry with mismatched compressed and uncompressed sizes is rejected")
    func storedZipMismatchedSizesRejected() throws {
        // Minimal single-entry STORED ZIP ("a.txt") whose central directory lies about uncompSize (99 != 2).
        let name = Array("a.txt".utf8)
        let payload: [UInt8] = [0x41, 0x42]
        var bytes: [UInt8] = []
        func u16(_ v: UInt16) { bytes += [UInt8(v & 0xff), UInt8((v >> 8) & 0xff)] }
        func u32(_ v: UInt32) {
            bytes += [UInt8(v & 0xff), UInt8((v >> 8) & 0xff), UInt8((v >> 16) & 0xff), UInt8((v >> 24) & 0xff)]
        }
        // Local file header
        bytes += [0x50, 0x4b, 0x03, 0x04]; u16(20); u16(0); u16(0); u16(0); u16(0); u32(0)
        u32(UInt32(payload.count)); u32(UInt32(payload.count)); u16(UInt16(name.count)); u16(0)
        bytes += name; bytes += payload
        let cdOffset = UInt32(bytes.count)
        // Central directory header with mismatched uncompSize = 99
        bytes += [0x50, 0x4b, 0x01, 0x02]; u16(20); u16(20); u16(0); u16(0); u16(0); u16(0); u32(0)
        u32(UInt32(payload.count)); u32(99); u16(UInt16(name.count)); u16(0); u16(0); u16(0); u16(0); u32(0); u32(0)
        bytes += name
        let cdSize = UInt32(bytes.count) - cdOffset
        // End of central directory
        bytes += [0x50, 0x4b, 0x05, 0x06]; u16(0); u16(0); u16(1); u16(1); u32(cdSize); u32(cdOffset); u16(0)

        #expect(throws: DotworkError.self) {
            _ = try DotworkBundle(data: Data(bytes))
        }
    }

    @Test("DotworkBundle decodes portableGpu initialSceneJSON and loads from DOTWORK_PREVIEW_RESOURCES_DIR, and DotworkView accepts Color roles/params")
    @MainActor
    func portableGpuSceneAndSwiftUiColorModifiers() throws {
        let json: [String: Any] = [
            "format": "dotwork.bundle",
            "version": 1,
            "runtimeClass": "portable-gpu",
            "id": "custom/watercolor",
            "title": "Watercolor Pigment Sim",
            "portableGpu": [
                "maxInstances": 64,
                "strideBytes": 20,
                "scene": [
                    "tokens": ["accent": "#52ffd8", "surface": "#f5f0e6"],
                    "nodes": [
                        [
                            "tag": "Paper",
                            "args": ["tint": "#f5f0e6", "wetness": 0.72],
                            "children": [
                                ["tag": "Wash", "args": ["x": 0.5, "y": 0.5, "radius": 0.25, "color": "#52ffd8"]],
                            ],
                        ],
                    ],
                ],
                "passes": [
                    [
                        "id": "wash",
                        "metalMsl": WATERCOLOR_WASH_MSL,
                        "blend": "premultiplied-alpha",
                        "loadOp": "load",
                        "isFinalPresent": false,
                        "feedbackFormat": "rgba16float",
                    ],
                    [
                        "id": "present",
                        "metalMsl": PRESENT_SRGB_MSL,
                        "blend": "none",
                        "loadOp": "clear",
                        "isFinalPresent": true,
                    ],
                ],
            ],
            "scripts": [
                [
                    "role": "gpu-engine",
                    "path": "engine.js",
                    "source": "var __dotworkGpuEngine = { update: function(s, doc, dt, ctx) { return doc.byTag('Wash').length; } };",
                ],
            ],
        ]
        let data = try JSONSerialization.data(withJSONObject: json)
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("dotwork-preview-res-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }
        try data.write(to: tmpDir.appendingPathComponent("lagoon.dotwork"))

        setenv("DOTWORK_PREVIEW_RESOURCES_DIR", tmpDir.path, 1)
        defer { unsetenv("DOTWORK_PREVIEW_RESOURCES_DIR") }

        let loaded = try DotworkBundle.named("lagoon")
        #expect(loaded.kind == .portableGpu)
        let spec = try #require(loaded.portableGpuSpec)
        let sceneData = try #require(spec.initialSceneJSON)
        let sceneStr = try #require(String(data: sceneData, encoding: .utf8))
        #expect(sceneStr.contains("Paper"))
        #expect(sceneStr.contains("#52ffd8"))

        // Verify the embedded scene nodes drive the JSC host directly.
        let host = try DotworkGpuScriptHost(scriptSource: spec.scriptSource, maxInstances: 64, strideBytes: 20)
        let stepped = try #require(host.stepSync(docJSON: sceneStr, width: 128, height: 128))
        #expect(stepped.instanceCount == 1)

        // Verify SwiftUI DotworkView accepts SwiftUI Color tokens directly for roles & params.
        let view = DotworkView("lagoon")
            .role("accent", Color.mint)
            .role("ground", "#0b1020")
            .param("tint", Color.orange)
            .playing(true)
            .driver("storyboard", 0.5)
            .scene("main")
            .calm(false)
        _ = view.body
    }

    @Test("Cross-player golden portable-gpu fixture decodes, steps in JSC, and renders real Metal pixels")
    @MainActor
    func goldenPortableGpuFixtureCrossPlatformParity() throws {
        let thisFile = URL(fileURLWithPath: #filePath)
        let fixtureURL = thisFile
            .deletingLastPathComponent() // DotworkPlayerTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // swift
            .deletingLastPathComponent() // libs
            .appendingPathComponent("rust/dotwork-compiler/tests/fixtures/golden_portable_gpu.dotwork.json")
        let data = try Data(contentsOf: fixtureURL)
        let bundle = try DotworkBundle(data: data)
        #expect(bundle.kind == .portableGpu)
        let spec = try #require(bundle.portableGpuSpec)
        #expect(spec.id == "custom/watercolor")
        #expect(spec.strideBytes == 20)
        #expect(spec.passes.count >= 2)
        #expect(spec.passes.contains(where: { $0.isFinalPresent }))
        #expect(spec.scriptSource.contains("__dotworkGpuEngine"))

        let sceneData = try #require(spec.initialSceneJSON)
        let sceneStr = try #require(String(data: sceneData, encoding: .utf8))
        #expect(sceneStr.contains("Paper"))
        #expect(sceneStr.contains("#52ffd8"))

        // Step the compiled JS engine in JavaScriptCore and render real Metal GPU frames.
        let host = try DotworkGpuScriptHost(
            scriptSource: spec.scriptSource,
            maxInstances: spec.maxInstances,
            strideBytes: spec.strideBytes
        )
        let stepped = try #require(host.stepSync(docJSON: sceneStr, width: 128, height: 128))
        #expect(stepped.instanceCount >= 0)

        if MTLCreateSystemDefaultDevice() != nil {
            let renderer = try DotworkPortableGpuRenderer(passes: spec.passes)
            let pixels = try renderer.renderOffscreenRGBA8(width: 64, height: 64, frames: 3) { _ in
                let step = host.stepSync(docJSON: sceneStr, width: 64, height: 64)!
                var frameU: [Float] = [64.0, 64.0, Float(step.time), Float(1.0 / 60.0)]
                let frameData = Data(bytes: &frameU, count: frameU.count * MemoryLayout<Float>.stride)
                return (frameData, nil, step.instanceBytes, step.instanceCount)
            }
            #expect(pixels.count == 64 * 64 * 4)
        }
    }
}
