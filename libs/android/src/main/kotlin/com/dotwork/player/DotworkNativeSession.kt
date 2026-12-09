package com.dotwork.player

import org.json.JSONArray
import org.json.JSONObject
import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder

data class DotworkSkinPassInput(
    val port: String,
    val textureSlot: Int,
    val sourceKind: String, // "pass" | "baked" | "slot" | "feedback"
    val passIndex: Int = -1,
    val slotId: String? = null,
)

data class DotworkSkinPassInfo(
    val id: String,
    val node: String,
    val module: String,
    val outputFormat: String, // "rgba8unorm" | "rgba16float"
    val outputScale: Double,
    val hasFeedback: Boolean,
    val feedbackOnResize: String?, // "clear" | "resample"
    val feedbackWarmupFrames: Int,
    val inputs: List<DotworkSkinPassInput>,
    val frameOffset: Int,
    val frameLen: Int,
    val paramsOffset: Int,
    val paramsLen: Int,
    val glslEs300: String?,
)

data class DotworkSkinMediaSlot(
    val assetKey: String,
    val slotId: String,
)

data class DotworkFramePlanInfo(
    val arenaLength: Int,
    val passCount: Int,
    val passes: List<DotworkSkinPassInfo>,
)

/**
 * Thread-safe, zero-allocation Android JNI wrapper over Dotwork's single-source Rust `Player`
 * (`dotwork-player-ffi`, identical C ABI to Apple's `DotworkSession.swift`).
 */
class DotworkNativeSession(
    val bundle: DotworkBundle,
    optionsJson: String? = null,
) : Closeable {
    companion object {
        const val FLAGS_PER_PASS = 6

        init {
            System.loadLibrary("dotwork_android_jni")
        }

        @JvmStatic private external fun nativeLastError(): String
        @JvmStatic private external fun nativeCreate(bundleJsonBytes: ByteArray, optionsJsonOrNull: String?): Long
        @JvmStatic private external fun nativeDestroy(handle: Long)
        @JvmStatic private external fun nativeInterfaceJson(handle: Long): String
        @JvmStatic private external fun nativePassesJson(handle: Long): String
        @JvmStatic private external fun nativeMediaJson(handle: Long): String
        @JvmStatic private external fun nativeSetParamJson(handle: Long, id: String, valueJson: String): Int
        @JvmStatic private external fun nativeClearParam(handle: Long, id: String): Int
        @JvmStatic private external fun nativeSetRole(handle: Long, role: String, hex: String): Int
        @JvmStatic private external fun nativeGoToSceneJson(handle: Long, sceneId: String, transitionJsonOrNull: String?): Int
        @JvmStatic private external fun nativeSetStatesJson(handle: Long, pinsJson: String): Int
        @JvmStatic private external fun nativeSetDriver(handle: Long, id: String, value: Double): Int
        @JvmStatic private external fun nativeFireCue(handle: Long, id: String): Int
        @JvmStatic private external fun nativeSetSurface(handle: Long, widthPts: Double, heightPts: Double, scale: Double, mmPerPoint: Double)
        @JvmStatic private external fun nativeAdvance(handle: Long, dtSecs: Double)
        @JvmStatic private external fun nativeSetTime(handle: Long, secs: Double)
        @JvmStatic private external fun nativeSetPlaying(handle: Long, playing: Boolean)
        @JvmStatic private external fun nativeSetCalm(handle: Long, calm: Boolean)
        @JvmStatic private external fun nativeOpenFramePlan(handle: Long, ySign: Float, offsetAlignment: Int, outInfo: IntArray): Int
        @JvmStatic private external fun nativeEvalFrameInto(handle: Long, arenaDirectBuf: ByteBuffer, outFlagsInts: IntArray, passCount: Int): Int
    }

    private var handle: Long
    val interfaceJson: String
    val mediaSlots: List<DotworkSkinMediaSlot>

    var arenaBuffer: ByteBuffer = ByteBuffer.allocateDirect(256).order(ByteOrder.nativeOrder())
        private set
    var frameFlags: IntArray = IntArray(FLAGS_PER_PASS)
        private set
    var planInfo: DotworkFramePlanInfo? = null
        private set

    init {
        val ptr = nativeCreate(bundle.bundleJsonBytes, optionsJson)
        require(ptr != 0L) { "Failed to initialize Dotwork skin session: ${nativeLastError()}" }
        handle = ptr
        interfaceJson = nativeInterfaceJson(ptr)
        mediaSlots = parseMediaSlots(nativeMediaJson(ptr))
    }

    @Synchronized
    fun openFramePlan(ySign: Float = 1.0f, offsetAlignment: Int = 256): DotworkFramePlanInfo {
        val h = requireHandle()
        val info = IntArray(2)
        val rc = nativeOpenFramePlan(h, ySign, offsetAlignment, info)
        require(rc == 0) { "openFramePlan failed (rc=$rc): ${nativeLastError()}" }
        val arenaLen = info[0].coerceAtLeast(256)
        val passCount = info[1].coerceAtLeast(0)
        val passes = parsePasses(nativePassesJson(h))
        arenaBuffer = ByteBuffer.allocateDirect(arenaLen).order(ByteOrder.nativeOrder())
        frameFlags = IntArray(passCount.coerceAtLeast(1) * FLAGS_PER_PASS)
        val plan = DotworkFramePlanInfo(arenaLength = arenaLen, passCount = passCount, passes = passes)
        planInfo = plan
        return plan
    }

    /**
     * Zero-allocation hot-path frame evaluation directly into [arenaBuffer] and [frameFlags].
     * Returns recommended target frame rate in Hz (`0` = idle, `60` = ambient, `120` = interactive).
     */
    @Synchronized
    fun evalFrame(): Int {
        val h = handle
        val plan = planInfo
        if (h == 0L || plan == null || plan.passCount <= 0) return -1
        return nativeEvalFrameInto(h, arenaBuffer, frameFlags, plan.passCount)
    }

    fun flagParamsChanged(passIndex: Int): Boolean = frameFlags[passIndex * FLAGS_PER_PASS + 0] != 0
    fun flagFeedbackClear(passIndex: Int): Boolean = frameFlags[passIndex * FLAGS_PER_PASS + 1] != 0
    fun flagFeedbackWarmupFrames(passIndex: Int): Int = frameFlags[passIndex * FLAGS_PER_PASS + 2]
    fun flagFeedbackResample(passIndex: Int): Boolean = frameFlags[passIndex * FLAGS_PER_PASS + 3] != 0
    fun flagWidthPx(passIndex: Int): Int = frameFlags[passIndex * FLAGS_PER_PASS + 4]
    fun flagHeightPx(passIndex: Int): Int = frameFlags[passIndex * FLAGS_PER_PASS + 5]

    @Synchronized
    fun setParam(id: String, value: Any?) {
        val h = handle
        if (h == 0L) return
        if (value == null) {
            nativeClearParam(h, id)
            return
        }
        val json = when (value) {
            is Number -> value.toDouble().toString()
            is Boolean -> if (value) "true" else "false"
            is String -> JSONObject.quote(value)
            is List<*> -> JSONArray(value).toString()
            is Map<*, *> -> JSONObject(value).toString()
            else -> JSONObject.quote(value.toString())
        }
        nativeSetParamJson(h, id, json)
    }

    @Synchronized
    fun setRole(role: String, hex: String) {
        val h = handle
        if (h != 0L) nativeSetRole(h, role, hex)
    }

    @Synchronized
    fun goToScene(sceneId: String, transitionJson: String? = null) {
        val h = handle
        if (h != 0L) nativeGoToSceneJson(h, sceneId, transitionJson)
    }

    @Synchronized
    fun setStates(pins: Map<String, String>) {
        val h = handle
        if (h != 0L) nativeSetStatesJson(h, JSONObject(pins).toString())
    }

    @Synchronized
    fun setDriver(id: String, value: Double) {
        val h = handle
        if (h != 0L) nativeSetDriver(h, id, value)
    }

    @Synchronized
    fun fireCue(id: String) {
        val h = handle
        if (h != 0L) nativeFireCue(h, id)
    }

    @Synchronized
    fun setSurface(widthPts: Double, heightPts: Double, scale: Double, mmPerPoint: Double = -1.0) {
        val h = handle
        if (h != 0L) nativeSetSurface(h, widthPts, heightPts, scale, mmPerPoint)
    }

    @Synchronized
    fun advance(dtSecs: Double) {
        val h = handle
        if (h != 0L) nativeAdvance(h, dtSecs)
    }

    @Synchronized
    fun setTime(secs: Double) {
        val h = handle
        if (h != 0L) nativeSetTime(h, secs)
    }

    @Synchronized
    fun setPlaying(playing: Boolean) {
        val h = handle
        if (h != 0L) nativeSetPlaying(h, playing)
    }

    @Synchronized
    fun setCalm(calm: Boolean) {
        val h = handle
        if (h != 0L) nativeSetCalm(h, calm)
    }

    @Synchronized
    override fun close() {
        val h = handle
        if (h != 0L) {
            handle = 0L
            nativeDestroy(h)
        }
    }

    private fun requireHandle(): Long {
        val h = handle
        check(h != 0L) { "DotworkNativeSession has been closed." }
        return h
    }

    private fun parsePasses(jsonStr: String): List<DotworkSkinPassInfo> {
        val root = JSONObject(jsonStr)
        val arr = root.optJSONArray("passes") ?: return emptyList()
        val out = ArrayList<DotworkSkinPassInfo>(arr.length())
        for (i in 0 until arr.length()) {
            val p = arr.getJSONObject(i)
            val output = p.optJSONObject("output")
            val fb = p.optJSONObject("feedback")
            val inputsArr = p.optJSONArray("inputs")
            val inputs = ArrayList<DotworkSkinPassInput>()
            if (inputsArr != null) {
                for (j in 0 until inputsArr.length()) {
                    val inp = inputsArr.getJSONObject(j)
                    val src = inp.optJSONObject("source")
                    val kind = src?.optString("kind", "") ?: ""
                    inputs.add(
                        DotworkSkinPassInput(
                            port = inp.optString("port", ""),
                            textureSlot = inp.optInt("textureSlot", j),
                            sourceKind = kind,
                            passIndex = src?.optInt("passIndex", -1) ?: -1,
                            slotId = src?.optString("slot")?.takeIf { it.isNotEmpty() },
                        ),
                    )
                }
            }
            val glsl = if (p.has("glslEs300") && !p.isNull("glslEs300")) p.optString("glslEs300") else null
            out.add(
                DotworkSkinPassInfo(
                    id = p.getString("id"),
                    node = p.optString("node", ""),
                    module = p.optString("module", ""),
                    outputFormat = output?.optString("format", "rgba8unorm") ?: "rgba8unorm",
                    outputScale = output?.optDouble("scale", 1.0) ?: 1.0,
                    hasFeedback = fb != null,
                    feedbackOnResize = fb?.optString("onResize"),
                    feedbackWarmupFrames = fb?.optInt("warmupFrames", 0) ?: 0,
                    inputs = inputs,
                    frameOffset = p.optInt("frameOffset", 0),
                    frameLen = p.optInt("frameLen", 48),
                    paramsOffset = p.optInt("paramsOffset", 0),
                    paramsLen = p.optInt("paramsLen", 0),
                    glslEs300 = glsl,
                ),
            )
        }
        return out
    }

    private fun parseMediaSlots(jsonStr: String): List<DotworkSkinMediaSlot> {
        val root = JSONObject(jsonStr)
        val assets = root.optJSONArray("assets") ?: return emptyList()
        val out = ArrayList<DotworkSkinMediaSlot>()
        for (i in 0 until assets.length()) {
            val a = assets.optJSONObject(i) ?: continue
            val key = a.optString("key", "")
            val uses = a.optJSONArray("uses") ?: continue
            for (j in 0 until uses.length()) {
                val u = uses.optJSONObject(j) ?: continue
                if (u.optString("use") == "slot") {
                    val slot = u.optString("slot", "")
                    if (key.isNotEmpty() && slot.isNotEmpty()) {
                        out.add(DotworkSkinMediaSlot(assetKey = key, slotId = slot))
                    }
                }
            }
        }
        return out
    }
}
