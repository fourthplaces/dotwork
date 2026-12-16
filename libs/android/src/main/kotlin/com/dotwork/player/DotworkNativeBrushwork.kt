package com.dotwork.player

import org.json.JSONArray
import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Thin zero-allocation JNI wrapper over the single-source Rust Brushwork engine (`dotwork-runtime`).
 *
 * Queries instance stride and uniform float count directly from the Rust C-ABI so buffers never
 * drift or silently truncate, and pre-allocates a direct native-order [ByteBuffer] for zero-GC
 * `GLES30.glBufferSubData` uploads at 60/120fps.
 */
class DotworkNativeBrushwork(
    bookJsonBytes: ByteArray,
    maxInstances: Int = 65_536,
    assets: Map<String, ByteArray> = emptyMap(),
) : Closeable {
    companion object {
        init {
            System.loadLibrary("dotwork_android_jni")
        }

        @JvmStatic
        private external fun nativeInstanceStrideBytes(): Int

        @JvmStatic
        private external fun nativeParamsFloatCount(): Int

        @JvmStatic
        private external fun nativeCreate(bookJsonBytes: ByteArray, maxInstances: Int): Long

        @JvmStatic
        private external fun nativeCreateWithAssets(
            bookJsonBytes: ByteArray,
            assetKeys: Array<String>,
            assetBlobs: Array<ByteArray>,
            maxInstances: Int,
        ): Long

        @JvmStatic
        private external fun nativeDestroy(handle: Long)

        @JvmStatic
        private external fun nativeScenesJson(handle: Long): String

        @JvmStatic
        private external fun nativeTotalDots(handle: Long): Int

        @JvmStatic
        private external fun nativeSetPointer(
            handle: Long,
            xNorm: Double,
            yNorm: Double,
            active: Boolean,
            down: Boolean,
        )

        @JvmStatic
        private external fun nativeStep(
            handle: Long,
            timeSecs: Double,
            dtSecs: Double,
            widthPx: Double,
            heightPx: Double,
            sceneIdOrNull: String?,
            hasStoryboard: Boolean,
            storyboard: Double,
            calm: Boolean,
            outStats: IntArray,
        ): Int

        @JvmStatic
        private external fun nativeCopyInstances(handle: Long, directByteBuffer: ByteBuffer): Int

        @JvmStatic
        private external fun nativeCopyParams(handle: Long, outParams: FloatArray): Int

        @JvmStatic
        private external fun nativeSetRoleOverride(handle: Long, role: String, hexOrNull: String?): Boolean

        @JvmStatic
        private external fun nativeClearRoleOverrides(handle: Long)

        @JvmStatic
        private external fun nativeApplyPreviewPatchJson(handle: Long, jsonBytes: ByteArray): Boolean

        @JvmStatic
        private external fun nativeClearPreviewPatch(handle: Long)
    }

    private var handle: Long
    val instanceStrideBytes: Int = nativeInstanceStrideBytes().also {
        require(it > 0) { "Rust Brushwork FFI returned invalid instance stride: $it" }
    }
    val paramsFloatCount: Int = nativeParamsFloatCount().also {
        require(it > 0) { "Rust Brushwork FFI returned invalid params float count: $it" }
    }
    val sceneNames: List<String>
    val totalPaintingDots: Int

    val instanceBuffer: ByteBuffer
    val paramsUniforms: FloatArray = FloatArray(paramsFloatCount)
    private val stepStats: IntArray = IntArray(2)

    var lastInstanceCount: Int = 0
        private set
    var lastInstanceByteLength: Int = 0
        private set
    var lastSceneIndex: Int = 0
        private set

    init {
        val clamped = maxInstances.coerceAtLeast(1024)
        val ptr = if (assets.isEmpty()) {
            nativeCreate(bookJsonBytes, clamped)
        } else {
            val keys = assets.keys.toTypedArray()
            val blobs = Array(keys.size) { i -> assets.getValue(keys[i]) }
            nativeCreateWithAssets(bookJsonBytes, keys, blobs, clamped)
        }
        require(ptr != 0L) { "Failed to initialize Rust Brushwork engine from book.json" }
        handle = ptr
        totalPaintingDots = nativeTotalDots(ptr)
        sceneNames = parseStringArray(nativeScenesJson(ptr))
        instanceBuffer = ByteBuffer.allocateDirect(clamped * instanceStrideBytes)
            .order(ByteOrder.nativeOrder())
    }

    /**
     * Updates interactive touch / pointer wind-wake coordinates in normalized `[0..1]` viewport space.
     */
    @Synchronized
    fun setPointer(xNorm: Double, yNorm: Double, active: Boolean, down: Boolean) {
        val h = handle
        if (h != 0L) {
            nativeSetPointer(h, xNorm, yNorm, active, down)
        }
    }

    @Synchronized
    fun setRoleOverride(role: String, hex: String?): Boolean {
        val h = handle
        return if (h != 0L) nativeSetRoleOverride(h, role, hex) else false
    }

    @Synchronized
    fun clearRoleOverrides() {
        val h = handle
        if (h != 0L) nativeClearRoleOverrides(h)
    }

    @Synchronized
    fun applyPreviewPatchJson(jsonBytes: ByteArray): Boolean {
        val h = handle
        return if (h != 0L && jsonBytes.isNotEmpty()) nativeApplyPreviewPatchJson(h, jsonBytes) else false
    }

    @Synchronized
    fun clearPreviewPatch() {
        val h = handle
        if (h != 0L) nativeClearPreviewPatch(h)
    }

    /**
     * Evaluates one simulation frame in Rust and updates [instanceBuffer] & [paramsUniforms] in place.
     */
    @Synchronized
    fun step(
        timeSecs: Double,
        dtSecs: Double,
        widthPx: Double,
        heightPx: Double,
        sceneId: String? = null,
        storyboard: Float? = null,
        calm: Boolean = false,
    ): Boolean {
        val h = handle
        if (h == 0L) return false
        val rc = nativeStep(
            handle = h,
            timeSecs = timeSecs,
            dtSecs = dtSecs,
            widthPx = widthPx,
            heightPx = heightPx,
            sceneIdOrNull = sceneId,
            hasStoryboard = storyboard != null,
            storyboard = storyboard?.toDouble() ?: 0.0,
            calm = calm,
            outStats = stepStats,
        )
        if (rc != 0) return false
        lastInstanceCount = stepStats[0]
        lastSceneIndex = stepStats[1]
        val copiedBytes = nativeCopyInstances(h, instanceBuffer)
        check(copiedBytes >= 0) {
            "Brushwork instance buffer capacity (${instanceBuffer.capacity()} B) is smaller than Rust output"
        }
        lastInstanceByteLength = copiedBytes
        instanceBuffer.position(0)
        instanceBuffer.limit(lastInstanceByteLength)
        val copiedParams = nativeCopyParams(h, paramsUniforms)
        check(copiedParams >= 0) {
            "Brushwork params buffer length (${paramsUniforms.size}) is smaller than Rust output"
        }
        return true
    }

    @Synchronized
    override fun close() {
        val h = handle
        if (h != 0L) {
            handle = 0L
            nativeDestroy(h)
        }
    }

    private fun parseStringArray(json: String): List<String> {
        val arr = JSONArray(json)
        val out = ArrayList<String>(arr.length())
        for (i in 0 until arr.length()) {
            out.add(arr.getString(i))
        }
        return out
    }
}
