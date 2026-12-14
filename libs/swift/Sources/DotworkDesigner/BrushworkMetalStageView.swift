import CoreGraphics
import DotworkPlayer
import Foundation
import Metal
import MetalKit
import SwiftUI

#if os(macOS)
import AppKit
private typealias PlatformViewRepresentable = NSViewRepresentable
#elseif os(iOS)
import UIKit
private typealias PlatformViewRepresentable = UIViewRepresentable
#endif

/// Default built-in pure-Metal Brushwork shaders (premultiplied soft stroke + ground present)
/// used when opening raw Brushwork JSON without precompiled pass descriptors.
public enum DotworkBrushworkDefaultPasses {
    public static func makePasses() -> [DotworkPortablePassDescriptor] {
        let strokesMsl = """
        #include <metal_stdlib>
        using namespace metal;
        struct FrameUniforms { float2 resolution; float time; float dt; };
        struct InstanceIn {
            float2 p0 [[attribute(0)]];
            float2 p1 [[attribute(1)]];
            float2 size_depth [[attribute(2)]];
            float4 color [[attribute(3)]];
            float4 brush [[attribute(4)]];
            float2 motion [[attribute(5)]];
            float4 taper [[attribute(6)]];
            float4 material [[attribute(7)]];
        };
        struct VsOut { float4 clip_pos [[position]]; float2 local_px; float radius; float4 color; };
        vertex VsOut vs_main(uint vid [[vertex_id]], InstanceIn inst [[stage_in]], constant FrameUniforms& frame [[buffer(0)]]) {
            const float2 corners[6] = {
                float2(-1.0, -1.0), float2(1.0, -1.0), float2(-1.0, 1.0),
                float2(-1.0,  1.0), float2(1.0, -1.0), float2( 1.0, 1.0)
            };
            float r = max(2.0, inst.size_depth.x);
            float2 local = corners[vid] * (r + 1.5);
            float2 px = inst.p1 + local;
            float2 ndc = float2(
                (px.x / max(frame.resolution.x, 1.0)) * 2.0 - 1.0,
                1.0 - (px.y / max(frame.resolution.y, 1.0)) * 2.0
            );
            VsOut out;
            out.clip_pos = float4(ndc, 0.0, 1.0);
            out.local_px = local;
            out.radius = r;
            out.color = inst.color;
            return out;
        }
        fragment float4 fs_main(VsOut in [[stage_in]]) {
            float d = length(in.local_px) - in.radius;
            float a = clamp(in.color.a * (1.0 - smoothstep(-0.85, 0.85, d)), 0.0, 1.0);
            return float4(in.color.rgb * a, a);
        }
        """
        let presentMsl = """
        #include <metal_stdlib>
        using namespace metal;
        struct BrushworkParams {
            float4 ground_darker;
            float4 depth_glow;
            float4 paint_surface;
            float4 bloom_grade;
            float4 key_light;
            float4 ambient_alpha;
        };
        struct PresentOut { float4 pos [[position]]; float2 uv; };
        vertex PresentOut vs_main(uint vid [[vertex_id]]) {
            float2 pos[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
            float2 uvs[3] = { float2(0.0, 1.0), float2(2.0, 1.0), float2(0.0, -1.0) };
            PresentOut out; out.pos = float4(pos[vid], 0.0, 1.0); out.uv = uvs[vid]; return out;
        }
        fragment float4 fs_main(PresentOut in [[stage_in]], constant BrushworkParams& params [[buffer(1)]], texture2d<float> src [[texture(0)]], sampler samp [[sampler(0)]]) {
            float4 acc = src.sample(samp, in.uv);
            float3 rgb = clamp(params.ground_darker.xyz * (1.0 - acc.a) + acc.rgb, float3(0.0), float3(1.0));
            return float4(rgb, 1.0);
        }
        """
        let strideBytes = DotworkBrushworkMetalEngine.instanceStrideBytes
        return [
            DotworkPortablePassDescriptor(
                id: "brushwork-strokes",
                metalMsl: strokesMsl,
                blend: .premultipliedAlpha,
                loadOp: .clear,
                isFinalPresent: false,
                instanceStrideBytes: strideBytes,
                instanceAttributes: [
                    DotworkInstanceAttributeDescriptor(location: 0, format: .f32x2, offsetBytes: 0),
                    DotworkInstanceAttributeDescriptor(location: 1, format: .f32x2, offsetBytes: 8),
                    DotworkInstanceAttributeDescriptor(location: 2, format: .f32x2, offsetBytes: 16),
                    DotworkInstanceAttributeDescriptor(location: 3, format: .unorm8x4, offsetBytes: 24),
                    DotworkInstanceAttributeDescriptor(location: 4, format: .unorm8x4, offsetBytes: 28),
                    DotworkInstanceAttributeDescriptor(location: 5, format: .f32x2, offsetBytes: 32),
                    DotworkInstanceAttributeDescriptor(location: 6, format: .unorm8x4, offsetBytes: 40),
                    DotworkInstanceAttributeDescriptor(location: 7, format: .unorm8x4, offsetBytes: 44),
                ]
            ),
            DotworkPortablePassDescriptor(
                id: "brushwork-present",
                metalMsl: presentMsl,
                blend: .none,
                loadOp: .clear,
                isFinalPresent: true
            ),
        ]
    }
}

/// 120Hz native Apple Metal stage view rendering Brushwork directly into `MTKView` (zero `WebKit`)
/// with zero-copy `UnsafeRawBufferPointer` streaming and live same-frame selection overlay telemetry.
public struct BrushworkMetalStageView: View {
    @ObservedObject private var store: NativeStudioStore
    private let passes: [DotworkPortablePassDescriptor]

    public init(
        store: NativeStudioStore,
        passes: [DotworkPortablePassDescriptor] = DotworkBrushworkDefaultPasses.makePasses()
    ) {
        self.store = store
        self.passes = passes
    }

    public var body: some View {
        ZStack {
            MetalStageRepresentable(
                adapter: store.stageAdapter,
                passes: passes,
                selection: store.state.selection,
                activeSceneName: store.state.activeSceneName,
                playing: store.state.playing,
                telemetry: store.overlayTelemetry,
                onTapStage: { point, additive in
                    store.dispatch(.stageTapped(point, additive: additive))
                }
            )
            NativeSelectionOverlayLayer(telemetry: store.overlayTelemetry)
                .allowsHitTesting(false)
        }
        .background(ThemeTokens.bg)
    }
}

/// Pure out-of-band 120Hz selection overlay (`Canvas`) — re-renders ONLY when the moving entity's
/// screen rect changes without touching Inspector, Layers, or QuickFind views!
private struct NativeSelectionOverlayLayer: View {
    @ObservedObject var telemetry: NativeStageOverlayTelemetry

    var body: some View {
        Canvas { ctx, _ in
            guard let ov = telemetry.overlay, ov.rect.width > 1, ov.rect.height > 1 else { return }
            let rect = ov.rect
            let path = Path(roundedRect: rect, cornerRadius: 3)
            ctx.stroke(path, with: .color(ThemeTokens.accent), lineWidth: 1.5)

            // Crisp 4 corner handles
            let hs: CGFloat = 6
            let corners: [CGPoint] = [
                CGPoint(x: rect.minX, y: rect.minY),
                CGPoint(x: rect.maxX, y: rect.minY),
                CGPoint(x: rect.minX, y: rect.maxY),
                CGPoint(x: rect.maxX, y: rect.maxY),
            ]
            for pt in corners {
                let handle = CGRect(x: pt.x - hs * 0.5, y: pt.y - hs * 0.5, width: hs, height: hs)
                ctx.fill(Path(roundedRect: handle, cornerRadius: 1.5), with: .color(ThemeTokens.ink))
                ctx.stroke(Path(roundedRect: handle, cornerRadius: 1.5), with: .color(ThemeTokens.accent), lineWidth: 1.2)
            }

            // Live entity pill label above top-left corner
            let label = Text(ov.ref.runtimeId)
                .font(.system(size: 10, weight: .semibold, design: .monospaced))
                .foregroundColor(ThemeTokens.bg)
            let resolved = ctx.resolve(label)
            let sz = resolved.measure(in: CGSize(width: 240, height: 24))
            let badgeRect = CGRect(
                x: rect.minX,
                y: max(4, rect.minY - sz.height - 8),
                width: sz.width + 10,
                height: sz.height + 4
            )
            ctx.fill(Path(roundedRect: badgeRect, cornerRadius: 4), with: .color(ThemeTokens.accent))
            ctx.draw(resolved, at: CGPoint(x: badgeRect.midX, y: badgeRect.midY), anchor: .center)
        }
    }
}

private struct MetalStageRepresentable: PlatformViewRepresentable {
    let adapter: BrushworkAuthoringAdapter
    let passes: [DotworkPortablePassDescriptor]
    let selection: SelectionState
    let activeSceneName: String
    let playing: Bool
    let telemetry: NativeStageOverlayTelemetry
    let onTapStage: @MainActor (CGPoint, Bool) -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(
            adapter: adapter,
            passes: passes,
            telemetry: telemetry,
            onTapStage: onTapStage
        )
    }

    #if os(macOS)
    func makeNSView(context: Context) -> InteractiveMTKView {
        let view = InteractiveMTKView(frame: .zero, device: context.coordinator.device)
        configure(mtkView: view, coordinator: context.coordinator)
        view.onClick = { pt, shift in
            context.coordinator.handleTap(point: pt, additive: shift)
        }
        return view
    }

    func updateNSView(_ nsView: InteractiveMTKView, context: Context) {
        context.coordinator.update(
            selection: selection,
            activeSceneName: activeSceneName,
            playing: playing
        )
    }
    #elseif os(iOS)
    func makeUIView(context: Context) -> InteractiveMTKView {
        let view = InteractiveMTKView(frame: .zero, device: context.coordinator.device)
        configure(mtkView: view, coordinator: context.coordinator)
        view.onTap = { pt in
            context.coordinator.handleTap(point: pt, additive: false)
        }
        return view
    }

    func updateUIView(_ uiView: InteractiveMTKView, context: Context) {
        context.coordinator.update(
            selection: selection,
            activeSceneName: activeSceneName,
            playing: playing
        )
    }
    #endif

    private func configure(mtkView: MTKView, coordinator: Coordinator) {
        mtkView.colorPixelFormat = .bgra8Unorm
        mtkView.framebufferOnly = false
        mtkView.preferredFramesPerSecond = 120
        mtkView.isPaused = false
        mtkView.enableSetNeedsDisplay = false
        mtkView.delegate = coordinator
    }

    @MainActor
    final class Coordinator: NSObject, MTKViewDelegate {
        let device: MTLDevice?
        private let commandQueue: MTLCommandQueue?
        private let renderer: DotworkPortableGpuRenderer?
        private let adapter: BrushworkAuthoringAdapter
        private let telemetry: NativeStageOverlayTelemetry
        private let onTapStage: @MainActor (CGPoint, Bool) -> Void

        private var selection = SelectionState()
        private var activeSceneName: String = "main"
        private var playing: Bool = true
        private var simTime: Double = 0
        private var lastTick: CFTimeInterval = CACurrentMediaTime()
        private var smoothedFps: Double = 60

        init(
            adapter: BrushworkAuthoringAdapter,
            passes: [DotworkPortablePassDescriptor],
            telemetry: NativeStageOverlayTelemetry,
            onTapStage: @escaping @MainActor (CGPoint, Bool) -> Void
        ) {
            self.adapter = adapter
            self.telemetry = telemetry
            self.onTapStage = onTapStage
            let dev = MTLCreateSystemDefaultDevice()
            self.device = dev
            let queue = dev?.makeCommandQueue()
            self.commandQueue = queue
            if let dev, let queue {
                self.renderer = try? DotworkPortableGpuRenderer(
                    device: dev,
                    commandQueue: queue,
                    passes: passes
                )
            } else {
                self.renderer = nil
            }
            super.init()
        }

        func update(selection: SelectionState, activeSceneName: String, playing: Bool) {
            self.selection = selection
            self.activeSceneName = activeSceneName
            self.playing = playing
        }

        func handleTap(point: CGPoint, additive: Bool) {
            onTapStage(point, additive)
        }

        func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

        func draw(in view: MTKView) {
            guard let renderer,
                  let commandQueue,
                  let drawable = view.currentDrawable,
                  let cmdBuf = commandQueue.makeCommandBuffer() else {
                return
            }

            let now = CACurrentMediaTime()
            let rawDt = max(1.0 / 240.0, min(0.05, now - lastTick))
            lastTick = now
            if playing {
                simTime += rawDt
            }
            let instFps = 1.0 / rawDt
            smoothedFps = smoothedFps * 0.9 + instFps * 0.1

            // Step Brushwork in logical point coordinates so entity bounds & hitTest match SwiftUI overlay 1:1!
            let logicalSize = CGSize(
                width: max(1, view.bounds.width),
                height: max(1, view.bounds.height)
            )
            let frameUniforms: [Float] = [
                Float(logicalSize.width),
                Float(logicalSize.height),
                Float(simTime),
                Float(rawDt),
            ]

            adapter.stepAndEncode(
                time: simTime,
                dt: playing ? rawDt : 0.0,
                viewportSize: logicalSize,
                sceneId: activeSceneName
            ) { instRaw, count, paramsRaw, _, _ in
                frameUniforms.withUnsafeBytes { frameRaw in
                    try? renderer.encodeFrame(
                        into: cmdBuf,
                        target: drawable.texture,
                        frameUniforms: frameRaw,
                        paramsUniforms: paramsRaw,
                        instanceBytes: instRaw,
                        instanceCount: count
                    )
                }
            }

            cmdBuf.present(drawable)
            cmdBuf.commit()

            let ov = adapter.selectionOverlay(for: selection)
            telemetry.publish(overlay: ov, fps: smoothedFps)
        }
    }
}

#if os(macOS)
private final class InteractiveMTKView: MTKView {
    var onClick: ((CGPoint, Bool) -> Void)?

    override var isFlipped: Bool { true }

    override func mouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        let shift = event.modifierFlags.contains(.shift)
        onClick?(pt, shift)
    }
}
#elseif os(iOS)
private final class InteractiveMTKView: MTKView {
    var onTap: ((CGPoint) -> Void)?

    override init(frame frameRect: CGRect, device: MTLDevice?) {
        super.init(frame: frameRect, device: device)
        let tap = UITapGestureRecognizer(target: self, action: #selector(handleTap(_:)))
        addGestureRecognizer(tap)
    }

    required init(coder: NSCoder) {
        super.init(coder: coder)
    }

    @objc private func handleTap(_ recognizer: UITapGestureRecognizer) {
        let pt = recognizer.location(in: self)
        onTap?(pt)
    }
}
#endif
