import DotworkPlayer
import SwiftUI

struct ContentView: View {
    @State private var wake: Double = 0.14
    @State private var lines: Double = 115
    @State private var scrollProgress: Double = 0.0
    @State private var selectedScene: DocCurrentsArt.Scene = .currentsClassic
    @State private var selectedPalette: Int = 0
    @State private var tapNonce: Int = 0
    @State private var calmMode: Bool = false
    @State private var showControls: Bool = true
    @State private var lastCueLabel: String?

    private let palettes: [(name: String, ink: String, accent: String)] = [
        ("Classic", "#1d1638", "#ff48b0"),
        ("Midnight", "#0c1428", "#48e5ff"),
        ("Ember", "#24120c", "#ff9d3b"),
    ]

    private let primaryScenes: [(label: String, scene: DocCurrentsArt.Scene)] = [
        ("Classic", .currentsClassic),
        ("Cyan Wake", .cyanWake),
        ("Amber Dusk", .amberDusk),
    ]

    var body: some View {
        ZStack(alignment: .bottom) {
            DotworkView("currents")
                .param(DocCurrentsArt.Param.wake.rawValue, wake)
                .param(DocCurrentsArt.Param.lines.rawValue, lines)
                .role(DocCurrentsArt.Role.ink.rawValue, palettes[selectedPalette].ink)
                .role(DocCurrentsArt.Role.accent.rawValue, palettes[selectedPalette].accent)
                .scene(selectedScene.rawValue, spring: .snappy)
                .driver(DocCurrentsArt.Driver.scroll.rawValue, scrollProgress)
                .fireCue(DocCurrentsArt.Cue.tap.rawValue, nonce: tapNonce)
                .calm(calmMode)
                .onCue { event in
                    lastCueLabel = "\(event.type): \(event.id)"
                }
                .ignoresSafeArea()
                .onTapGesture {
                    tapNonce += 1
                }

            VStack(spacing: 12) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Currents")
                            .font(.headline)
                            .foregroundStyle(.white)
                        Text(lastCueLabel ?? "DotworkPlayer · Native Metal")
                            .font(.caption)
                            .foregroundStyle(.white.opacity(0.75))
                    }
                    Spacer()
                    Button(showControls ? "Hide" : "Controls") {
                        withAnimation(.snappy) { showControls.toggle() }
                    }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.small)
                }

                if showControls {
                    VStack(spacing: 10) {
                        Picker("Scene", selection: $selectedScene) {
                            ForEach(primaryScenes, id: \.scene) { item in
                                Text(item.label).tag(item.scene)
                            }
                        }
                        .pickerStyle(.segmented)

                        Picker("Palette", selection: $selectedPalette) {
                            ForEach(Array(palettes.enumerated()), id: \.offset) { idx, item in
                                Text(item.name).tag(idx)
                            }
                        }
                        .pickerStyle(.segmented)

                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text("Scroll")
                                Spacer()
                                Text(String(format: "%.2f", scrollProgress))
                            }
                            .font(.caption.monospacedDigit())
                            Slider(value: $scrollProgress, in: 0...1)
                        }

                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text("Wake")
                                Spacer()
                                Text(String(format: "%.2f", wake))
                            }
                            .font(.caption.monospacedDigit())
                            Slider(value: $wake, in: 0.05...0.30)
                        }

                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text("Lines")
                                Spacer()
                                Text("\(Int(lines))")
                            }
                            .font(.caption.monospacedDigit())
                            Slider(value: $lines, in: 60...160, step: 1)
                        }

                        HStack {
                            Button("Tap Cue") {
                                tapNonce += 1
                            }
                            .buttonStyle(.bordered)

                            Spacer()

                            Toggle("Calm", isOn: $calmMode)
                                .labelsHidden()
                            Text("Calm")
                                .font(.caption)
                        }
                    }
                    .foregroundStyle(.white)
                }
            }
            .padding(16)
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
            .padding(.horizontal, 16)
            .padding(.bottom, 12)
        }
        .preferredColorScheme(.dark)
    }
}
