package com.dotwork.player

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.nio.charset.StandardCharsets
import java.util.zip.ZipInputStream

enum class DotworkBundleKind {
    SKIN,
    BRUSHWORK,
    PORTABLE_GPU,
}

data class DotworkInstanceAttribute(
    val location: Int,
    val format: String,
    val offsetBytes: Int,
)

data class DotworkPortableGpuPass(
    val id: String,
    val blend: String,
    val loadOp: String,
    val isFinalPresent: Boolean,
    val feedback: Boolean,
    val scale: Double,
    val inputs: List<String> = emptyList(),
    val glslEs300Vs: String,
    val glslEs300Fs: String,
    val glslVertexUboBlocks: List<String>,
    val glslFragmentUboBlocks: List<String>,
    val glslUsesFirstInstanceUniform: Boolean,
    val instanceStrideBytes: Int,
    val instanceAttributes: List<DotworkInstanceAttribute>,
)

data class DotworkPortableGpuSpec(
    val id: String,
    val title: String,
    val maxInstances: Int,
    val strideBytes: Int,
    val fixedStepSecs: Double,
    val seed: Int,
    val passes: List<DotworkPortableGpuPass>,
    val scriptSource: String,
) {
    /** True when this portable-GPU scene executes a script to populate instances/uniforms and therefore requires a host frame provider on platforms without an embedded JS script host. */
    val requiresFrameProvider: Boolean
        get() = scriptSource.isNotBlank()
}

/**
 * Pure-data `.dotwork` bundle reader for Android (supports both JSON and ZIP containers).
 *
 * Supports all three canonical Dotwork runtime classes:
 * - `SKIN` (`dotwork/skin`): multi-pass shader skins driven by Rust `DotworkNativeSession` + Naga GLSL ES 3.00
 * - `BRUSHWORK` (`dotwork/brushwork`): painterly storybooks driven by Rust `DotworkNativeBrushwork` + Naga GLSL ES 3.00
 * - `PORTABLE_GPU` (custom `portable-gpu` engines): multi-pass instanced GPU engines + Naga GLSL ES 3.00
 *
 * Zero runtime shader translation, zero WebView, zero third-party JSON/ZIP dependencies.
 */
class DotworkBundle private constructor(
    val kind: DotworkBundleKind,
    val title: String,
    val capabilities: List<String>,
    val bundleJsonBytes: ByteArray,
    val brushworkBookJson: ByteArray?,
    val portableGpuSpec: DotworkPortableGpuSpec?,
    val posterBytes: ByteArray?,
    private val entries: Map<String, ByteArray>,
    private val assetChunks: Map<String, String>,
) {
    /** True when the bundle requires `brushwork-js` without `brushwork-gpu` (cannot run natively without dropping planes). */
    val requiresBrushworkJs: Boolean
        get() = capabilities.contains("brushwork-js") && !capabilities.contains("brushwork-gpu")
    val allAssetKeys: List<String>
        get() = (entries.keys + assetChunks.keys).distinct().sorted()

    fun assetData(key: String): ByteArray? {
        entries[key]?.let { return it }
        entries["assets/$key"]?.let { return it }
        val chunk = assetChunks[key] ?: return null
        return entries[chunk] ?: entries["assets/$chunk"]
    }

    companion object {
        private const val MAX_ENTRY_BYTES = 64 * 1024 * 1024
        private const val MAX_TOTAL_BYTES = 256 * 1024 * 1024

        fun fromAsset(context: Context, bundleName: String): DotworkBundle {
            val assetPath = if (bundleName.endsWith(".dotwork")) bundleName else "$bundleName.dotwork"
            context.assets.open(assetPath).use { stream ->
                return fromStream(stream)
            }
        }

        fun fromStream(stream: InputStream): DotworkBundle = fromBytes(stream.readBytes())

        fun fromBytes(bytes: ByteArray): DotworkBundle {
            val entries = HashMap<String, ByteArray>()
            val manifestBytes: ByteArray = if (isZip(bytes)) {
                readZipEntries(bytes, entries)
                entries["bundle.json"]
                    ?: throw IllegalArgumentException("ZIP .dotwork archive is missing bundle.json")
            } else {
                bytes
            }

            val root = JSONObject(String(manifestBytes, StandardCharsets.UTF_8))
            val runtimeClass = root.optString("runtimeClass", "")
            val kindStr = root.optString("kind", "")
            val caps = readStringList(root.optJSONArray("capabilities")) +
                readStringList(root.optJSONArray("requiredCapabilities"))

            val pgObj = root.optJSONObject("portableGpu")
            val portableSpec = pgObj?.let { parsePortableGpuSpec(root, it, entries) }

            val isBrushwork = kindStr == "brushwork" ||
                runtimeClass == "brushwork" ||
                caps.contains("brushwork-gpu") ||
                caps.contains("brushwork-js")

            val kind = when {
                isBrushwork -> DotworkBundleKind.BRUSHWORK
                (runtimeClass == "portable-gpu" || caps.contains("portable-gpu")) && portableSpec != null ->
                    DotworkBundleKind.PORTABLE_GPU
                else -> DotworkBundleKind.SKIN
            }

            val bookBytes: ByteArray? = if (kind == DotworkBundleKind.BRUSHWORK) {
                val bookPath = root.optJSONObject("brushwork")?.optString("bookPath", "book.json")
                    ?.takeIf { it.isNotEmpty() } ?: "book.json"
                entries[bookPath]
                    ?: entries["assets/$bookPath"]
                    ?: root.optJSONObject("skin")?.optJSONObject("book")
                        ?.toString()
                        ?.toByteArray(StandardCharsets.UTF_8)
            } else {
                null
            }

            val assetChunks = HashMap<String, String>()
            val bakedAssets = root.optJSONObject("baked")?.optJSONObject("assets")
            if (bakedAssets != null) {
                val keys = bakedAssets.keys()
                while (keys.hasNext()) {
                    val key = keys.next()
                    val entryObj = bakedAssets.optJSONObject(key)
                    val chunk = entryObj?.optString("chunk", "") ?: ""
                    if (chunk.isNotEmpty()) {
                        assetChunks[key] = chunk
                    } else {
                        val b64 = entryObj?.optString("dataBase64", "") ?: ""
                        if (b64.isNotEmpty()) {
                            runCatching { android.util.Base64.decode(b64, android.util.Base64.DEFAULT) }
                                .getOrNull()
                                ?.let { entries[key] = it }
                        }
                    }
                }
            }

            fun resolveAssetBytes(key: String): ByteArray? {
                entries[key]?.let { return it }
                entries["assets/$key"]?.let { return it }
                val chunk = assetChunks[key] ?: return null
                return entries[chunk] ?: entries["assets/$chunk"]
            }

            val bakedPosterKey = root.optJSONObject("baked")?.optString("poster", "") ?: ""
            val posterBytes: ByteArray? =
                (if (bakedPosterKey.isNotEmpty()) resolveAssetBytes(bakedPosterKey) else null)
                    ?: entries["poster.webp"]
                    ?: entries["poster.png"]
                    ?: entries["poster.jpg"]

            val title = root.optString("title", "").ifEmpty { root.optString("id", "Dotwork") }
            return DotworkBundle(
                kind = kind,
                title = title,
                capabilities = caps,
                bundleJsonBytes = manifestBytes,
                brushworkBookJson = bookBytes,
                portableGpuSpec = portableSpec,
                posterBytes = posterBytes,
                entries = entries,
                assetChunks = assetChunks,
            )
        }

        private fun isZip(bytes: ByteArray): Boolean =
            bytes.size >= 4 &&
                bytes[0] == 0x50.toByte() &&
                bytes[1] == 0x4B.toByte() &&
                bytes[2] == 0x03.toByte() &&
                bytes[3] == 0x04.toByte()

        private fun readZipEntries(bytes: ByteArray, out: MutableMap<String, ByteArray>) {
            var totalBytes = 0L
            val chunkBuf = ByteArray(16 * 1024)
            ZipInputStream(ByteArrayInputStream(bytes)).use { zis ->
                while (true) {
                    val entry = zis.nextEntry ?: break
                    val name = entry.name
                    if (!entry.isDirectory) {
                        if (!isSafePath(name)) {
                            throw IllegalArgumentException("Unsafe ZIP entry path: $name")
                        }
                        val baos = ByteArrayOutputStream()
                        var entryBytes = 0L
                        while (true) {
                            val read = zis.read(chunkBuf)
                            if (read < 0) break
                            entryBytes += read
                            if (entryBytes > MAX_ENTRY_BYTES) {
                                throw IllegalArgumentException("ZIP entry $name exceeds maximum allowed size ($MAX_ENTRY_BYTES bytes).")
                            }
                            if (totalBytes + entryBytes > MAX_TOTAL_BYTES) {
                                throw IllegalArgumentException("ZIP archive exceeds maximum total uncompressed size ($MAX_TOTAL_BYTES bytes).")
                            }
                            baos.write(chunkBuf, 0, read)
                        }
                        val data = baos.toByteArray()
                        totalBytes += data.size
                        out[name] = data
                    }
                    zis.closeEntry()
                }
            }
        }

        private fun isSafePath(path: String): Boolean {
            if (path.isEmpty() || path.startsWith("/") || path.contains("\\") || path.contains(":")) {
                return false
            }
            return path.split("/").none { it.isEmpty() || it == "." || it == ".." }
        }

        private fun parsePortableGpuSpec(
            root: JSONObject,
            pg: JSONObject,
            entries: Map<String, ByteArray>,
        ): DotworkPortableGpuSpec? {
            val rawPasses = pg.optJSONArray("passes") ?: return null
            if (rawPasses.length() == 0) return null
            val defaultStride = pg.optInt("strideBytes", 48)
            val passes = ArrayList<DotworkPortableGpuPass>(rawPasses.length())
            for (i in 0 until rawPasses.length()) {
                val p = rawPasses.getJSONObject(i)
                val layoutObj = p.optJSONObject("instanceLayout")
                val attrsArr = layoutObj?.optJSONArray("attributes")
                val attrs = ArrayList<DotworkInstanceAttribute>()
                if (attrsArr != null) {
                    for (j in 0 until attrsArr.length()) {
                        val a = attrsArr.getJSONObject(j)
                        attrs.add(
                            DotworkInstanceAttribute(
                                location = a.getInt("location"),
                                format = a.getString("format"),
                                offsetBytes = a.getInt("offsetBytes"),
                            ),
                        )
                    }
                }
                val hasFeedback = p.optBoolean("feedback", false) ||
                    (p.has("feedbackFormat") && !p.isNull("feedbackFormat"))
                passes.add(
                    DotworkPortableGpuPass(
                        id = p.getString("id"),
                        blend = p.optString("blend", "none"),
                        loadOp = p.optString("loadOp", "clear"),
                        isFinalPresent = p.optBoolean("isFinalPresent", false),
                        feedback = hasFeedback,
                        scale = p.optDouble("scale", 1.0).coerceIn(0.125, 2.0),
                        inputs = readStringList(p.optJSONArray("inputs")),
                        glslEs300Vs = p.getString("glslEs300Vs"),
                        glslEs300Fs = p.getString("glslEs300Fs"),
                        glslVertexUboBlocks = readStringList(p.optJSONArray("glslVertexUboBlocks")),
                        glslFragmentUboBlocks = readStringList(p.optJSONArray("glslFragmentUboBlocks")),
                        glslUsesFirstInstanceUniform = p.optBoolean("glslUsesFirstInstanceUniform", false),
                        instanceStrideBytes = layoutObj?.optInt("strideBytes", defaultStride) ?: defaultStride,
                        instanceAttributes = attrs,
                    ),
                )
            }
            var scriptSource = ""
            val scripts = root.optJSONArray("scripts")
            if (scripts != null) {
                for (i in 0 until scripts.length()) {
                    val s = scripts.optJSONObject(i) ?: continue
                    if (s.optString("role") == "gpu-engine") {
                        scriptSource = s.optString("source", "")
                        break
                    }
                }
            }
            if (scriptSource.isEmpty()) {
                entries["engine.js"]?.let { scriptSource = String(it, StandardCharsets.UTF_8) }
            }
            val id = root.optString("id", "custom/engine")
            val title = root.optString("title", "").ifEmpty { id }
            return DotworkPortableGpuSpec(
                id = id,
                title = title,
                maxInstances = pg.optInt("maxInstances", 65_536),
                strideBytes = defaultStride,
                fixedStepSecs = pg.optDouble("fixedStepSecs", 1.0 / 60.0),
                seed = pg.optInt("seed", 42),
                passes = passes,
                scriptSource = scriptSource,
            )
        }

        private fun readStringList(arr: JSONArray?): List<String> {
            if (arr == null) return emptyList()
            val list = ArrayList<String>(arr.length())
            for (i in 0 until arr.length()) {
                list.add(arr.getString(i))
            }
            return list
        }
    }
}
