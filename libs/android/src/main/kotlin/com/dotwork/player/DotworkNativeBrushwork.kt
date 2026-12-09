package com.dotwork.player

import org.json.JSONArray
import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Thin zero-allocation JNI wrapper over the single-source Rust Brushwork engine (`dotwork-runtime`).
 *
 * Pre-allocates a direct native-order [ByteBuffer] so every 60/120fps frame copies Rust's packed
 * 32-byte brushstroke instances straight into `GLES30.glBufferSubData` with zero JVM GC pressure.
 */
class DotworkNativeBrushwork(
    bookJsonBytes: ByteArray,
    maxInstances: Int = 65_536,
) : Closeable {
    companion object {
        const val INSTANCE_STRIDE_BYTES = 32

        init {
            System.loadLibrary("dotwork_android_jni")
        }

        @JvmStatic
        private external fun nativeCreate(bookJsonBytes: ByteArray, maxInstances: Int): Long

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
    }

    private var handle: Long
    val sceneNames: List<String>
    val totalPaintingDots: Int

    val instanceBuffer: ByteBuffer
    val paramsUniforms: FloatArray = FloatArray(8)
    private val stepStats: IntArray = IntArray(2)

    var lastInstanceCount: Int = 0
        private set
    var lastInstanceByteLength: Int = 0
        private set
    var lastSceneIndex: Int = 0
        private set

    init {
        val clamped = maxInstances.coerceAtLeast(1024)
        val ptr = nativeCreate(bookJsonBytes, clamped)
        require(ptr != 0L) { "Failed to initialize Rust Brushwork engine from book.json" }
        handle = ptr
        totalPaintingDots = nativeTotalDots(ptr)
        sceneNames = parseStringArray(nativeScenesJson(ptr))
        instanceBuffer = ByteBuffer.allocateDirect(clamped * INSTANCE_STRIDE_BYTES)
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
        lastInstanceByteLength = nativeCopyInstances(h, instanceBuffer)
        instanceBuffer.position(0)
        instanceBuffer.limit(lastInstanceByteLength)
        nativeCopyParams(h, paramsUniforms)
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
