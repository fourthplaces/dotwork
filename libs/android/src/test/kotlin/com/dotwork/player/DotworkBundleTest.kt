package com.dotwork.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.nio.charset.StandardCharsets
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class DotworkBundleTest {

    @Test
    fun decodesJsonSkinBundle() {
        val json = """
            {
              "format": "dotwork.bundle",
              "version": 1,
              "id": "currents",
              "title": "Currents",
              "skin": { "document": { "id": "currents", "nodes": [] } }
            }
        """.trimIndent().toByteArray(StandardCharsets.UTF_8)

        val bundle = DotworkBundle.fromBytes(json)
        assertEquals(DotworkBundleKind.SKIN, bundle.kind)
        assertEquals("Currents", bundle.title)
        assertNull(bundle.brushworkBookJson)
        assertNull(bundle.portableGpuSpec)
        assertTrue(bundle.bundleJsonBytes.isNotEmpty())
    }

    @Test
    fun decodesZipBrushworkBundleWithNagaPassesAndRejectsUnsafePaths() {
        val manifest = """
            {
              "format": "dotwork.bundle",
              "version": 1,
              "runtimeClass": "brushwork",
              "title": "The Boat & The Gull",
              "capabilities": ["brushwork-gpu"],
              "brushwork": { "bookPath": "book.json" },
              "portableGpu": {
                "maxInstances": 65536,
                "strideBytes": 48,
                "fixedStepSecs": 0.0166667,
                "passes": [
                  {
                    "id": "brushwork-strokes",
                    "blend": "premultiplied-alpha",
                    "loadOp": "clear",
                    "isFinalPresent": false,
                    "glslEs300Vs": "#version 300 es\nvoid main(){}",
                    "glslEs300Fs": "#version 300 es\nvoid main(){}",
                    "glslVertexUboBlocks": ["Frame_block_0Vertex"],
                    "glslFragmentUboBlocks": ["Params_block_1Fragment"],
                    "glslUsesFirstInstanceUniform": false,
                    "instanceLayout": {
                      "strideBytes": 48,
                      "attributes": [
                        { "location": 0, "format": "f32x2", "offsetBytes": 0 },
                        { "location": 3, "format": "unorm8x4", "offsetBytes": 24 },
                        { "location": 7, "format": "unorm8x4", "offsetBytes": 44 }
                      ]
                    }
                  },
                  {
                    "id": "brushwork-present",
                    "blend": "none",
                    "loadOp": "clear",
                    "isFinalPresent": true,
                    "inputs": ["brushwork-strokes", "brushwork-bloom-v"],
                    "glslEs300Vs": "#version 300 es\nvoid main(){}",
                    "glslEs300Fs": "#version 300 es\nvoid main(){}",
                    "glslVertexUboBlocks": [],
                    "glslFragmentUboBlocks": ["Params_block_1Fragment"],
                    "glslUsesFirstInstanceUniform": false
                  }
                ]
              }
            }
        """.trimIndent().toByteArray(StandardCharsets.UTF_8)

        val book = """{"scenes":[{"name":"boat","holds":{}}]}""".toByteArray(StandardCharsets.UTF_8)

        val zipBytes = ByteArrayOutputStream().use { baos ->
            ZipOutputStream(baos).use { zos ->
                zos.putNextEntry(ZipEntry("bundle.json"))
                zos.write(manifest)
                zos.closeEntry()

                zos.putNextEntry(ZipEntry("book.json"))
                zos.write(book)
                zos.closeEntry()
            }
            baos.toByteArray()
        }

        val bundle = DotworkBundle.fromBytes(zipBytes)
        assertEquals(DotworkBundleKind.BRUSHWORK, bundle.kind)
        assertEquals("The Boat & The Gull", bundle.title)
        assertNotNull(bundle.brushworkBookJson)
        assertNull(bundle.assetData("../escape.txt"))

        // Traversal entry must be rejected by path sanitizer with IllegalArgumentException.
        val unsafeZipBytes = ByteArrayOutputStream().use { baos ->
            ZipOutputStream(baos).use { zos ->
                zos.putNextEntry(ZipEntry("bundle.json"))
                zos.write(manifest)
                zos.closeEntry()

                zos.putNextEntry(ZipEntry("../escape.txt"))
                zos.write("nope".toByteArray(StandardCharsets.UTF_8))
                zos.closeEntry()
            }
            baos.toByteArray()
        }
        var rejectedTraversal = false
        try {
            DotworkBundle.fromBytes(unsafeZipBytes)
        } catch (e: IllegalArgumentException) {
            rejectedTraversal = e.message?.contains("Unsafe ZIP entry path") == true
        }
        assertTrue("expected traversal entry to be rejected", rejectedTraversal)

        val spec = bundle.portableGpuSpec
        assertNotNull(spec)
        assertEquals(65_536, spec!!.maxInstances)
        assertEquals(48, spec.strideBytes)
        assertEquals(2, spec.passes.size)
        assertEquals(3, spec.passes[0].instanceAttributes.size)
        assertEquals(listOf("brushwork-strokes", "brushwork-bloom-v"), spec.passes[1].inputs)
        assertTrue(spec.passes[1].isFinalPresent)
    }

    @Test
    fun decodesPortableGpuBundleWithFeedbackAndScript() {
        val json = """
            {
              "format": "dotwork.bundle",
              "version": 1,
              "runtimeClass": "portable-gpu",
              "id": "custom/water",
              "title": "Water Ripples",
              "capabilities": ["portable-gpu"],
              "portableGpu": {
                "maxInstances": 2048,
                "strideBytes": 20,
                "passes": [
                  {
                    "id": "wash",
                    "blend": "premultiplied-alpha",
                    "loadOp": "load",
                    "isFinalPresent": false,
                    "feedbackFormat": "rgba16float",
                    "scale": 0.5,
                    "glslEs300Vs": "#version 300 es\nvoid main(){}",
                    "glslEs300Fs": "#version 300 es\nvoid main(){}"
                  }
                ]
              },
              "scripts": [{ "role": "gpu-engine", "source": "globalThis.__test = 1;" }]
            }
        """.trimIndent().toByteArray(StandardCharsets.UTF_8)

        val bundle = DotworkBundle.fromBytes(json)
        assertEquals(DotworkBundleKind.PORTABLE_GPU, bundle.kind)
        val spec = bundle.portableGpuSpec!!
        assertEquals("custom/water", spec.id)
        assertTrue(spec.passes[0].feedback)
        assertEquals(0.5, spec.passes[0].scale, 1e-6)
        assertEquals("globalThis.__test = 1;", spec.scriptSource)
    }

    @Test
    fun decodesSharedGoldenPortableGpuFixtureJsonAndZipParity() {
        val candidates = listOf(
            java.io.File("../rust/dotwork-compiler/tests/fixtures/golden_portable_gpu.dotwork.json"),
            java.io.File("libs/rust/dotwork-compiler/tests/fixtures/golden_portable_gpu.dotwork.json"),
        )
        val fixture = candidates.firstOrNull { it.isFile }
            ?: error("Could not locate golden_portable_gpu.dotwork.json from ${java.io.File(".").absolutePath}")
        val rawJson = fixture.readBytes()

        // 1. Direct JSON decode matches Rust, Web, and Swift golden contract.
        val bundle = DotworkBundle.fromBytes(rawJson)
        assertEquals(DotworkBundleKind.PORTABLE_GPU, bundle.kind)
        assertTrue(bundle.capabilities.contains("portable-gpu"))
        val spec = bundle.portableGpuSpec
        assertNotNull(spec)
        assertEquals("custom/watercolor", spec!!.id)
        assertEquals(20, spec.strideBytes)
        assertTrue(spec.passes.size >= 2)
        assertTrue(spec.passes.all { it.glslEs300Vs.contains("#version 300 es") })
        assertTrue(spec.passes.all { it.glslEs300Fs.contains("#version 300 es") })
        assertTrue(spec.passes.any { it.isFinalPresent })
        assertTrue(spec.scriptSource.contains("__dotworkGpuEngine"))

        // 2. ZIP-packed `.dotwork` roundtrip produces identical decoded spec.
        val zipBytes = ByteArrayOutputStream().use { baos ->
            ZipOutputStream(baos).use { zos ->
                zos.putNextEntry(ZipEntry("bundle.json"))
                zos.write(rawJson)
                zos.closeEntry()
            }
            baos.toByteArray()
        }
        val fromZip = DotworkBundle.fromBytes(zipBytes)
        assertEquals(DotworkBundleKind.PORTABLE_GPU, fromZip.kind)
        assertEquals(spec.id, fromZip.portableGpuSpec?.id)
        assertEquals(spec.strideBytes, fromZip.portableGpuSpec?.strideBytes)
        assertEquals(spec.passes.size, fromZip.portableGpuSpec?.passes?.size)
        assertEquals(spec.scriptSource, fromZip.portableGpuSpec?.scriptSource)
    }

    @Test
    fun rejectsMalformedZipAndDetectsBrushworkJsFallbackBoundary() {
        // Corrupt ZIP missing bundle.json must fail closed.
        val emptyZip = ByteArrayOutputStream().use { baos ->
            ZipOutputStream(baos).use { zos ->
                zos.putNextEntry(ZipEntry("README.txt"))
                zos.write("not a bundle".toByteArray(StandardCharsets.UTF_8))
                zos.closeEntry()
            }
            baos.toByteArray()
        }
        var failedMissingManifest = false
        try {
            DotworkBundle.fromBytes(emptyZip)
        } catch (_: IllegalArgumentException) {
            failedMissingManifest = true
        }
        assertTrue("ZIP without bundle.json must throw IllegalArgumentException", failedMissingManifest)

        // Brushwork bundle carrying brushwork-js without brushwork-gpu flags requiresJsFallback honestly.
        val jsOnlyBrushwork = """
            {
              "format": "dotwork.bundle",
              "version": 1,
              "runtimeClass": "brushwork",
              "title": "JS Only",
              "capabilities": ["brushwork-js"],
              "skin": { "book": { "scenes": [] } }
            }
        """.trimIndent().toByteArray(StandardCharsets.UTF_8)
        val parsed = DotworkBundle.fromBytes(jsOnlyBrushwork)
        assertEquals(DotworkBundleKind.BRUSHWORK, parsed.kind)
        assertTrue("brushwork-js without brushwork-gpu must flag requiresBrushworkJs", parsed.requiresBrushworkJs)
    }
}
