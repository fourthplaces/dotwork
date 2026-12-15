import DotworkPlayer
import Foundation
import Testing
@testable import DotworkBrushworkWeb

@Suite("DotworkBrushworkWeb Bridge & Configuration")
struct DotworkBrushworkWebTests {
    @Test("Serializes Brushwork bridge commands deterministically")
    func serializeBridgeCommands() {
        let cmd = DotworkBrushworkBridgeCommand.goToScene(id: "takecare", manner: "bloom")
        #expect(cmd.toJSONString() == #"{"kind":"goToScene","manner":"bloom","scene":"takecare"}"#)

        let drv = DotworkBrushworkBridgeCommand.setDriver(id: "scroll", value: 0.5)
        #expect(drv.toJSONString() == #"{"driver":"scroll","kind":"setDriver","value":0.5}"#)

        let cue = DotworkBrushworkBridgeCommand.fireCue(id: "open_door")
        #expect(cue.toJSONString() == #"{"cueId":"open_door","kind":"fireCue"}"#)

        let style = DotworkBrushworkBridgeCommand.setStyleOverrides(["grain": .number(0.75)])
        #expect(style.toJSONString() == #"{"kind":"setStyleOverrides","overrides":{"grain":0.75}}"#)
    }

    @Test("Resolves Brushwork runtime JS without global mutable singleton")
    func resolvesExplicitRuntimeJS() throws {
        let manifest = """
        {
          "format": "dotwork.bundle",
          "version": 1,
          "runtimeClass": "brushwork",
          "capabilities": ["brushwork-gpu"],
          "skinHash": "sha256:0000000000000000000000000000000000000000000000000000000000000000",
          "skin": {
            "document": { "schema": "render-document/v2", "id": "voyage" },
            "book": { "name": "Voyage", "entities": {}, "scenes": [] }
          }
        }
        """
        let bundle = try DotworkBundle(data: Data(manifest.utf8))
        let cfgA = DotworkBrushworkRuntimeConfiguration(runtimeJS: "window.__runtimeA = true;")
        let cfgB = DotworkBrushworkRuntimeConfiguration(runtimeJS: "window.__runtimeB = true;")
        #expect(cfgA.resolveRuntimeJS(bundle: bundle) == "window.__runtimeA = true;")
        #expect(cfgB.resolveRuntimeJS(bundle: bundle) == "window.__runtimeB = true;")
    }

    @Test("Host HTML guards firstFrameReady against duplicate posting")
    func hostHTMLDeduplicatesFirstFrame() {
        let html = DotworkBrushworkSchemeHandler.hostHTML
        #expect(html.contains("let firstFramePosted = false;"))
        #expect(html.contains("if (firstFramePosted) return;"))
        // Ensure literal post({ type: 'firstFrameReady' }) appears only once inside notifyFirstFrame.
        let occurrences = html.components(separatedBy: "post({ type: 'firstFrameReady' })").count - 1
        #expect(occurrences == 1)
    }

    @Test("Host HTML enforces strict dotwork-bundle CSP and navigation policy blocks external origins")
    func enforcesZeroNetworkIsolation() {
        let html = DotworkBrushworkSchemeHandler.hostHTML
        #expect(html.contains("Content-Security-Policy"))
        #expect(html.contains("default-src 'none'"))
        #expect(html.contains("connect-src dotwork-bundle:"))

        #expect(DotworkBrushworkSchemeHandler.isAllowedNavigationURL(URL(string: "dotwork-bundle://app/index.html")))
        #expect(DotworkBrushworkSchemeHandler.isAllowedNavigationURL(URL(string: "about:blank")))
        #expect(!DotworkBrushworkSchemeHandler.isAllowedNavigationURL(URL(string: "https://example.com/")))
        #expect(!DotworkBrushworkSchemeHandler.isAllowedNavigationURL(URL(string: "http://127.0.0.1:8080/")))
        #expect(!DotworkBrushworkSchemeHandler.isAllowedNavigationURL(URL(string: "file:///etc/passwd")))
        #expect(!DotworkBrushworkSchemeHandler.isAllowedNavigationURL(nil))
    }
}
