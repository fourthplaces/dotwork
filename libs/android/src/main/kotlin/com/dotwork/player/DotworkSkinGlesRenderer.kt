package com.dotwork.player

import android.graphics.BitmapFactory
import android.opengl.GLES30
import android.opengl.GLSurfaceView
import android.opengl.GLUtils
import java.nio.ByteBuffer
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

/**
 * Pure-native multi-pass OpenGL ES 3.0 renderer for any `dotwork/skin` bundle on Android
 * (1:1 architectural peer to Apple's `DotworkMetalRenderer.swift` and WebGL2 `gl.ts`).
 *
 * Uses Dotwork's single-source Rust `Player` (`DotworkNativeSession`) for zero-allocation uniform
 * arena evaluation (`glBindBufferRange` over a single UBO upload per frame), executes Naga's
 * precompiled `glslEs300` fragment shaders directly, supports `RGBA16F` ping-pong feedback with
 * clear/warmup/resample semantics, and binds decoded bundled slot images/masks. Zero WebView.
 */
class DotworkSkinGlesRenderer(
    private val bundle: DotworkBundle,
    private val displayDensity: Float = 2.0f,
) : GLSurfaceView.Renderer {

    private class CompiledSkinPass(
        val info: DotworkSkinPassInfo,
        val program: Int,
        val samplerLocs: IntArray, // indexed by textureSlot (0..7), -1 if unused
    )

    private class PassTargets(
        val textures: IntArray,
        val fbos: IntArray,
        val initialized: BooleanArray,
        val width: Int,
        val height: Int,
        val isFloat: Boolean,
        var readIndex: Int = 0,
    )

    companion object {
        // Canonical fullscreen triangle vertex shader matching `dotwork-compiler` Naga `glsl_es300` FS layout.
        private const val FULLSCREEN_VS = """#version 300 es
precision highp float;
smooth out vec2 _vs2fs_location0;
void main() {
    vec2 pos = vec2(float((gl_VertexID & 1) * 4 - 1), float(((gl_VertexID >> 1) & 1) * 4 - 1));
    _vs2fs_location0 = vec2(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
    gl_Position = vec4(pos, 0.0, 1.0);
}"""

        private const val MAX_TEXTURE_SLOTS = 8
    }

    @Volatile var playing: Boolean = true
    @Volatile var calm: Boolean = false

    private val pendingLock = Any()
    private var pendingParams: Map<String, Any?> = emptyMap()
    private var pendingRoles: Map<String, String> = emptyMap()
    private var pendingDrivers: Map<String, Double> = emptyMap()
    private var pendingSceneId: String? = null
    private var lastAppliedSceneId: String? = null
    private var pendingCue: Pair<String, Int>? = null
    private var lastAppliedCueNonce: Int = -1
    private var stateDirty: Boolean = true

    private var session: DotworkNativeSession? = null
    private val compiledPasses = ArrayList<CompiledSkinPass>()
    private val passTargets = HashMap<Int, PassTargets>()
    private val slotTextures = HashMap<String, Int>()

    private var emptyVao: Int = 0
    private var arenaUbo: Int = 0
    private var clearTex: Int = 0
    private var whiteTex: Int = 0
    private var surfaceWidth: Int = 1
    private var surfaceHeight: Int = 1
    private var lastFrameNanos: Long = 0L

    fun applyConfig(
        params: Map<String, Any?>,
        roles: Map<String, String>,
        drivers: Map<String, Double>,
        sceneId: String?,
        cue: Pair<String, Int>?,
        playing: Boolean,
        calm: Boolean,
    ) {
        synchronized(pendingLock) {
            pendingParams = params
            pendingRoles = roles
            pendingDrivers = drivers
            pendingSceneId = sceneId
            pendingCue = cue
            stateDirty = true
        }
        this.playing = playing
        this.calm = calm
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        releaseGlResources()

        val sess = session ?: DotworkNativeSession(bundle).also { session = it }

        // Query hardware UBO offset alignment (guaranteed >= 1, commonly 256 on Adreno/Mali).
        val alignBuf = IntArray(1)
        GLES30.glGetIntegerv(GLES30.GL_UNIFORM_BUFFER_OFFSET_ALIGNMENT, alignBuf, 0)
        val uboAlign = alignBuf[0].coerceAtLeast(256)

        // Open zero-alloc Rust uniform arena for OpenGL ES 3.0 (`ySign = 1.0f`).
        val plan = sess.openFramePlan(ySign = 1.0f, offsetAlignment = uboAlign)

        val vaoArr = IntArray(1)
        GLES30.glGenVertexArrays(1, vaoArr, 0)
        emptyVao = vaoArr[0]

        val uboArr = IntArray(1)
        GLES30.glGenBuffers(1, uboArr, 0)
        arenaUbo = uboArr[0]
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, arenaUbo)
        GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, plan.arenaLength, null, GLES30.GL_DYNAMIC_DRAW)
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, 0)

        clearTex = makeSolidTexture(0, 0, 0, 0)
        whiteTex = makeSolidTexture(255, 255, 255, 255)

        // Preload bundled image/mask slot textures.
        for (slot in sess.mediaSlots) {
            val bytes = bundle.assetData(slot.assetKey) ?: continue
            val texId = decodeImageTexture(bytes)
            if (texId != 0) {
                slotTextures[slot.slotId] = texId
            }
        }

        // Compile every pass's Naga-emitted GLSL ES 3.00 fragment shader.
        for (pass in plan.passes) {
            val fs = pass.glslEs300
                ?: throw IllegalStateException("Skin pass \"${pass.id}\" has no compiled glslEs300 target.")
            compiledPasses.add(compileSkinPass(pass, fs))
        }

        synchronized(pendingLock) { stateDirty = true }
        lastFrameNanos = System.nanoTime()
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        surfaceWidth = width.coerceAtLeast(1)
        surfaceHeight = height.coerceAtLeast(1)
        val scale = displayDensity.coerceIn(1.0f, 3.0f).toDouble()
        session?.setSurface(
            widthPts = surfaceWidth / scale,
            heightPts = surfaceHeight / scale,
            scale = scale,
        )
    }

    override fun onDrawFrame(gl: GL10?) {
        val sess = session ?: return
        if (compiledPasses.isEmpty()) return

        flushPendingControls(sess)

        val now = System.nanoTime()
        val dt = if (playing && lastFrameNanos > 0L) {
            ((now - lastFrameNanos) / 1_000_000_000.0).coerceIn(0.001, 0.05)
        } else {
            0.0
        }
        lastFrameNanos = now
        sess.setPlaying(playing)
        sess.setCalm(calm)
        if (dt > 0.0) {
            sess.advance(dt)
        }

        val hz = sess.evalFrame()
        if (hz < 0) return

        // Single zero-copy upload of the entire Rust uniform arena for all passes.
        val arena = sess.arenaBuffer
        arena.position(0)
        arena.limit(arena.capacity())
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, arenaUbo)
        GLES30.glBufferSubData(GLES30.GL_UNIFORM_BUFFER, 0, arena.capacity(), arena)
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, 0)

        GLES30.glDisable(GLES30.GL_BLEND)
        GLES30.glBindVertexArray(emptyVao)

        val lastIndex = compiledPasses.size - 1
        for (passIdx in compiledPasses.indices) {
            val compiled = compiledPasses[passIdx]
            val info = compiled.info
            val isFinal = passIdx == lastIndex

            val flagW = sess.flagWidthPx(passIdx)
            val flagH = sess.flagHeightPx(passIdx)
            val passW = if (flagW > 0) flagW else (surfaceWidth * info.outputScale).toInt().coerceAtLeast(1)
            val passH = if (flagH > 0) flagH else (surfaceHeight * info.outputScale).toInt().coerceAtLeast(1)

            val fbClear = sess.flagFeedbackClear(passIdx)
            val fbResample = sess.flagFeedbackResample(passIdx)
            val warmup = sess.flagFeedbackWarmupFrames(passIdx)

            val needsOffscreen = !isFinal || info.hasFeedback
            var targetGroup: PassTargets? = null
            if (needsOffscreen) {
                targetGroup = ensurePassTargets(
                    passIdx = passIdx,
                    width = passW,
                    height = passH,
                    isFloat = info.outputFormat.contains("float", ignoreCase = true),
                    pingPong = info.hasFeedback,
                    resampleOnResize = fbResample || info.feedbackOnResize == "resample",
                    forceClear = fbClear,
                )
            }

            val iterations = if (info.hasFeedback && warmup > 0) warmup else 1
            for (step in 0 until iterations) {
                val writeIdx: Int
                val prevFeedbackTex: Int
                val fboToBind: Int
                val vpW: Int
                val vpH: Int

                if (targetGroup != null) {
                    writeIdx = if (targetGroup.textures.size > 1) 1 - targetGroup.readIndex else 0
                    prevFeedbackTex = if (targetGroup.initialized[targetGroup.readIndex]) {
                        targetGroup.textures[targetGroup.readIndex]
                    } else {
                        clearTex
                    }
                    fboToBind = targetGroup.fbos[writeIdx]
                    vpW = targetGroup.width
                    vpH = targetGroup.height
                } else {
                    writeIdx = 0
                    prevFeedbackTex = clearTex
                    fboToBind = 0
                    vpW = surfaceWidth
                    vpH = surfaceHeight
                }

                GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, fboToBind)
                GLES30.glViewport(0, 0, vpW, vpH)
                GLES30.glUseProgram(compiled.program)

                if (info.frameLen > 0) {
                    GLES30.glBindBufferRange(
                        GLES30.GL_UNIFORM_BUFFER,
                        0,
                        arenaUbo,
                        info.frameOffset,
                        info.frameLen,
                    )
                }
                if (info.paramsLen > 0) {
                    GLES30.glBindBufferRange(
                        GLES30.GL_UNIFORM_BUFFER,
                        1,
                        arenaUbo,
                        info.paramsOffset,
                        info.paramsLen,
                    )
                }

                // Bind input textures per `info.inputs` slot map.
                for (inp in info.inputs) {
                    val slot = inp.textureSlot
                    if (slot !in 0 until MAX_TEXTURE_SLOTS) continue
                    val loc = compiled.samplerLocs[slot]
                    if (loc < 0) continue
                    val texId = when (inp.sourceKind) {
                        "pass" -> passTargets[inp.passIndex]?.let { pt -> pt.textures[pt.readIndex] } ?: clearTex
                        "feedback" -> prevFeedbackTex
                        "slot" -> inp.slotId?.let { slotTextures[it] }
                            ?: if (inp.port.contains("mask", ignoreCase = true)) whiteTex else clearTex
                        else -> clearTex
                    }
                    GLES30.glActiveTexture(GLES30.GL_TEXTURE0 + slot)
                    GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, texId)
                    GLES30.glUniform1i(loc, slot)
                }

                GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, 3)

                if (targetGroup != null) {
                    targetGroup.initialized[writeIdx] = true
                    targetGroup.readIndex = writeIdx
                }
            }

            // If the final pass also uses feedback, blit its latest offscreen texture to screen FBO 0.
            if (isFinal && targetGroup != null) {
                GLES30.glBindFramebuffer(GLES30.GL_READ_FRAMEBUFFER, targetGroup.fbos[targetGroup.readIndex])
                GLES30.glBindFramebuffer(GLES30.GL_DRAW_FRAMEBUFFER, 0)
                GLES30.glBlitFramebuffer(
                    0, 0, targetGroup.width, targetGroup.height,
                    0, 0, surfaceWidth, surfaceHeight,
                    GLES30.GL_COLOR_BUFFER_BIT,
                    GLES30.GL_LINEAR,
                )
            }
        }

        GLES30.glBindVertexArray(0)
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
    }

    fun release() {
        releaseGlResources()
        session?.close()
        session = null
    }

    private fun flushPendingControls(sess: DotworkNativeSession) {
        val params: Map<String, Any?>
        val roles: Map<String, String>
        val drivers: Map<String, Double>
        val sceneId: String?
        val cue: Pair<String, Int>?
        synchronized(pendingLock) {
            if (!stateDirty) return
            params = pendingParams
            roles = pendingRoles
            drivers = pendingDrivers
            sceneId = pendingSceneId
            cue = pendingCue
            stateDirty = false
        }
        for ((k, v) in params) {
            sess.setParam(k, v)
        }
        for ((r, hex) in roles) {
            sess.setRole(r, hex)
        }
        for ((d, v) in drivers) {
            sess.setDriver(d, v)
        }
        if (sceneId != null && sceneId != lastAppliedSceneId) {
            lastAppliedSceneId = sceneId
            sess.goToScene(sceneId)
        }
        if (cue != null && cue.second != lastAppliedCueNonce) {
            lastAppliedCueNonce = cue.second
            sess.fireCue(cue.first)
        }
    }

    private fun releaseGlResources() {
        for (p in compiledPasses) {
            if (p.program != 0) GLES30.glDeleteProgram(p.program)
        }
        compiledPasses.clear()
        for (t in passTargets.values) {
            GLES30.glDeleteTextures(t.textures.size, t.textures, 0)
            GLES30.glDeleteFramebuffers(t.fbos.size, t.fbos, 0)
        }
        passTargets.clear()
        for (tex in slotTextures.values) {
            if (tex != 0) GLES30.glDeleteTextures(1, intArrayOf(tex), 0)
        }
        slotTextures.clear()
        if (emptyVao != 0) { GLES30.glDeleteVertexArrays(1, intArrayOf(emptyVao), 0); emptyVao = 0 }
        if (arenaUbo != 0) { GLES30.glDeleteBuffers(1, intArrayOf(arenaUbo), 0); arenaUbo = 0 }
        if (clearTex != 0) { GLES30.glDeleteTextures(1, intArrayOf(clearTex), 0); clearTex = 0 }
        if (whiteTex != 0) { GLES30.glDeleteTextures(1, intArrayOf(whiteTex), 0); whiteTex = 0 }
    }

    private fun ensurePassTargets(
        passIdx: Int,
        width: Int,
        height: Int,
        isFloat: Boolean,
        pingPong: Boolean,
        resampleOnResize: Boolean,
        forceClear: Boolean,
    ): PassTargets {
        val existing = passTargets[passIdx]
        if (existing != null && existing.width == width && existing.height == height) {
            if (forceClear) {
                for (i in existing.fbos.indices) {
                    GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, existing.fbos[i])
                    GLES30.glViewport(0, 0, width, height)
                    GLES30.glClearColor(0f, 0f, 0f, 0f)
                    GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)
                    existing.initialized[i] = false
                }
                GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
            }
            return existing
        }

        val count = if (pingPong) 2 else 1
        val textures = IntArray(count)
        val fbos = IntArray(count)
        GLES30.glGenTextures(count, textures, 0)
        GLES30.glGenFramebuffers(count, fbos, 0)

        for (i in 0 until count) {
            GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, textures[i])
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR)
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR)
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)

            GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, fbos[i])
            if (isFloat) {
                GLES30.glTexImage2D(
                    GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA16F,
                    width, height, 0, GLES30.GL_RGBA, GLES30.GL_HALF_FLOAT, null,
                )
                GLES30.glFramebufferTexture2D(
                    GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                    GLES30.GL_TEXTURE_2D, textures[i], 0,
                )
            }
            if (!isFloat || GLES30.glCheckFramebufferStatus(GLES30.GL_FRAMEBUFFER) != GLES30.GL_FRAMEBUFFER_COMPLETE) {
                GLES30.glTexImage2D(
                    GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA8,
                    width, height, 0, GLES30.GL_RGBA, GLES30.GL_UNSIGNED_BYTE, null,
                )
                GLES30.glFramebufferTexture2D(
                    GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                    GLES30.GL_TEXTURE_2D, textures[i], 0,
                )
            }
            GLES30.glViewport(0, 0, width, height)
            GLES30.glClearColor(0f, 0f, 0f, 0f)
            GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)
        }

        val created = PassTargets(
            textures = textures,
            fbos = fbos,
            initialized = BooleanArray(count),
            width = width,
            height = height,
            isFloat = isFloat,
            readIndex = 0,
        )

        // Preserve previous feedback history across surface resizes when `onResize == "resample"`.
        if (existing != null) {
            if (resampleOnResize && !forceClear && existing.initialized[existing.readIndex]) {
                GLES30.glBindFramebuffer(GLES30.GL_READ_FRAMEBUFFER, existing.fbos[existing.readIndex])
                GLES30.glBindFramebuffer(GLES30.GL_DRAW_FRAMEBUFFER, created.fbos[0])
                GLES30.glBlitFramebuffer(
                    0, 0, existing.width, existing.height,
                    0, 0, width, height,
                    GLES30.GL_COLOR_BUFFER_BIT,
                    GLES30.GL_LINEAR,
                )
                created.initialized[0] = true
            }
            GLES30.glDeleteTextures(existing.textures.size, existing.textures, 0)
            GLES30.glDeleteFramebuffers(existing.fbos.size, existing.fbos, 0)
        }

        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)
        passTargets[passIdx] = created
        return created
    }

    private fun compileSkinPass(info: DotworkSkinPassInfo, fragmentSource: String): CompiledSkinPass {
        val vs = compileShader(GLES30.GL_VERTEX_SHADER, FULLSCREEN_VS, "${info.id}:vs")
        val fs = compileShader(GLES30.GL_FRAGMENT_SHADER, fragmentSource, "${info.id}:fs")
        val program = GLES30.glCreateProgram()
        GLES30.glAttachShader(program, vs)
        GLES30.glAttachShader(program, fs)
        GLES30.glLinkProgram(program)
        GLES30.glDeleteShader(vs)
        GLES30.glDeleteShader(fs)

        val status = IntArray(1)
        GLES30.glGetProgramiv(program, GLES30.GL_LINK_STATUS, status, 0)
        if (status[0] == 0) {
            val log = GLES30.glGetProgramInfoLog(program)
            GLES30.glDeleteProgram(program)
            throw IllegalStateException("GLES3 skin link failed for pass \"${info.id}\": $log")
        }

        val frameIdx = GLES30.glGetUniformBlockIndex(program, "FrameUniforms_block_0Fragment")
        if (frameIdx != GLES30.GL_INVALID_INDEX) {
            GLES30.glUniformBlockBinding(program, frameIdx, 0)
        }
        val paramsIdx = GLES30.glGetUniformBlockIndex(program, "Params_block_1Fragment")
        if (paramsIdx != GLES30.GL_INVALID_INDEX) {
            GLES30.glUniformBlockBinding(program, paramsIdx, 1)
        }

        val samplerLocs = IntArray(MAX_TEXTURE_SLOTS) { -1 }
        for (k in 0 until MAX_TEXTURE_SLOTS) {
            samplerLocs[k] = GLES30.glGetUniformLocation(program, "_group_0_binding_${2 + 2 * k}_fs")
        }

        return CompiledSkinPass(info = info, program = program, samplerLocs = samplerLocs)
    }

    private fun compileShader(type: Int, source: String, label: String): Int {
        val shader = GLES30.glCreateShader(type)
        GLES30.glShaderSource(shader, source)
        GLES30.glCompileShader(shader)
        val status = IntArray(1)
        GLES30.glGetShaderiv(shader, GLES30.GL_COMPILE_STATUS, status, 0)
        if (status[0] == 0) {
            val log = GLES30.glGetShaderInfoLog(shader)
            GLES30.glDeleteShader(shader)
            throw IllegalStateException("GLES3 skin shader compile failed ($label): $log")
        }
        return shader
    }

    private fun makeSolidTexture(r: Int, g: Int, b: Int, a: Int): Int {
        val arr = IntArray(1)
        GLES30.glGenTextures(1, arr, 0)
        val tex = arr[0]
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, tex)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_NEAREST)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_NEAREST)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)
        val px = ByteBuffer.allocateDirect(4).put(r.toByte()).put(g.toByte()).put(b.toByte()).put(a.toByte())
        px.flip()
        GLES30.glTexImage2D(GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA, 1, 1, 0, GLES30.GL_RGBA, GLES30.GL_UNSIGNED_BYTE, px)
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)
        return tex
    }

    private fun decodeImageTexture(bytes: ByteArray): Int {
        val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return 0
        val arr = IntArray(1)
        GLES30.glGenTextures(1, arr, 0)
        val tex = arr[0]
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, tex)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)
        GLUtils.texImage2D(GLES30.GL_TEXTURE_2D, 0, bmp, 0)
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)
        bmp.recycle()
        return tex
    }
}
