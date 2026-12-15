package com.dotwork.player

import android.opengl.GLES30
import android.opengl.GLSurfaceView
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

/**
 * Per-frame input produced by a `portable-gpu` host (e.g. Rust `DotworkNativeBrushwork`,
 * custom native simulation, or JS host) and consumed zero-copy by [DotworkPortableGpuGlesRenderer].
 */
data class DotworkPortableGpuFrameInput(
    val timeSecs: Double,
    val dtSecs: Double,
    val paramsUniforms: FloatArray,
    val instanceBuffer: ByteBuffer?,
    val instanceByteLength: Int,
    val instanceCount: Int,
)

fun interface DotworkPortableGpuFrameProvider {
    fun nextFrame(widthPx: Int, heightPx: Int, timeSecs: Double, dtSecs: Double): DotworkPortableGpuFrameInput?
}

/**
 * Shared multi-pass OpenGL ES 3.0 renderer for any `portable-gpu` pass graph on Android
 * (1:1 architectural peer to Apple's `DotworkPortableGpuRenderer.swift` and WebGL2 `portableGpu.ts`).
 *
 * Used identically by `dotwork/brushwork` (via [DotworkBrushworkGlesRenderer]) and custom
 * `portable-gpu` engines (`water`, `particles`, etc.):
 * - Compiles Naga's precompiled `glslEs300Vs` + `glslEs300Fs` shaders directly
 * - Binds both per-stage Naga UBO blocks (`frame` slot 0, `params` slot 1)
 * - Supports `RGBA16F` (with `RGBA8` fallback) ping-pong feedback targets & `loadOp == "load"`
 * - Streams instanced vertex attributes (`f32*`, `unorm8x4`, `u32`) via `glDrawArraysInstanced`
 * - Zero WebView, zero runtime shader translation.
 */
class DotworkPortableGpuGlesRenderer(
    private val spec: DotworkPortableGpuSpec,
    private val frameProvider: DotworkPortableGpuFrameProvider? = null,
    @Volatile var onError: ((String) -> Unit)? = null,
) : GLSurfaceView.Renderer {

    private class CompiledPass(
        val spec: DotworkPortableGpuPass,
        val program: Int,
        val vao: Int,
        val instanceVbo: Int,
        val firstInstanceLoc: Int,
        val samplerLocations: IntArray,
    )

    private class OffscreenTarget(
        val textures: IntArray,
        val fbos: IntArray,
        val initialized: BooleanArray,
        val width: Int,
        val height: Int,
        var readIndex: Int = 0,
    )

    @Volatile var playing: Boolean = true

    private val compiledPasses = ArrayList<CompiledPass>()
    private val offscreenTargets = HashMap<String, OffscreenTarget>()
    private val failedOffscreenSizes = HashMap<String, Pair<Int, Int>>()

    private var frameUbo: Int = 0
    private var paramsUbo: Int = 0
    private var paramsUboBytes: Int = 0
    private var clearTex: Int = 0
    private var surfaceWidth: Int = 1
    private var surfaceHeight: Int = 1
    private var simTimeSecs: Double = 0.0
    private var lastFrameNanos: Long = 0L

    private val frameUniformBuf: FloatBuffer = ByteBuffer.allocateDirect(4 * 4)
        .order(ByteOrder.nativeOrder())
        .asFloatBuffer()
    private var paramsUniformBuf: FloatBuffer = ByteBuffer.allocateDirect(16 * 4)
        .order(ByteOrder.nativeOrder())
        .asFloatBuffer()
    private val defaultParams = FloatArray(16)

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        releaseGlResources()

        val ubos = IntArray(2)
        GLES30.glGenBuffers(2, ubos, 0)
        frameUbo = ubos[0]
        paramsUbo = ubos[1]

        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, frameUbo)
        GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, 16, null, GLES30.GL_DYNAMIC_DRAW)
        GLES30.glBindBufferBase(GLES30.GL_UNIFORM_BUFFER, 0, frameUbo)

        paramsUboBytes = 64
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, paramsUbo)
        GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, paramsUboBytes, null, GLES30.GL_DYNAMIC_DRAW)
        GLES30.glBindBufferBase(GLES30.GL_UNIFORM_BUFFER, 1, paramsUbo)
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, 0)

        clearTex = makeClearTexture()

        for (passSpec in spec.passes) {
            compiledPasses.add(compilePass(passSpec))
        }
        lastFrameNanos = System.nanoTime()
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        surfaceWidth = width.coerceAtLeast(1)
        surfaceHeight = height.coerceAtLeast(1)
    }

    override fun onDrawFrame(gl: GL10?) {
        val now = System.nanoTime()
        val dt = if (playing && lastFrameNanos > 0L) {
            ((now - lastFrameNanos) / 1_000_000_000.0).coerceIn(0.001, 0.05)
        } else {
            0.0
        }
        lastFrameNanos = now
        simTimeSecs += dt

        val input = frameProvider?.nextFrame(
            widthPx = surfaceWidth,
            heightPx = surfaceHeight,
            timeSecs = simTimeSecs,
            dtSecs = dt,
        ) ?: DotworkPortableGpuFrameInput(
            timeSecs = simTimeSecs,
            dtSecs = dt,
            paramsUniforms = defaultParams,
            instanceBuffer = null,
            instanceByteLength = 0,
            instanceCount = 0,
        )
        drawFrame(input)
    }

    fun drawFrame(input: DotworkPortableGpuFrameInput) {
        if (compiledPasses.isEmpty()) return

        // Upload Frame UBO (binding 0): vec2 res, f32 time, f32 dt.
        frameUniformBuf.clear()
        frameUniformBuf.put(surfaceWidth.toFloat())
        frameUniformBuf.put(surfaceHeight.toFloat())
        frameUniformBuf.put(input.timeSecs.toFloat())
        frameUniformBuf.put(input.dtSecs.toFloat())
        frameUniformBuf.flip()
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, frameUbo)
        GLES30.glBufferSubData(GLES30.GL_UNIFORM_BUFFER, 0, 16, frameUniformBuf)

        // Upload Params UBO (binding 1), growing lazily if a custom engine packs > 16 floats.
        val paramBytes = (input.paramsUniforms.size * 4).coerceAtLeast(16)
        if (paramsUniformBuf.capacity() < input.paramsUniforms.size) {
            paramsUniformBuf = ByteBuffer.allocateDirect(paramBytes)
                .order(ByteOrder.nativeOrder())
                .asFloatBuffer()
        }
        paramsUniformBuf.clear()
        paramsUniformBuf.put(input.paramsUniforms, 0, input.paramsUniforms.size)
        paramsUniformBuf.flip()
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, paramsUbo)
        if (paramBytes > paramsUboBytes) {
            paramsUboBytes = paramBytes
            GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, paramsUboBytes, null, GLES30.GL_DYNAMIC_DRAW)
            GLES30.glBindBufferBase(GLES30.GL_UNIFORM_BUFFER, 1, paramsUbo)
        }
        GLES30.glBufferSubData(GLES30.GL_UNIFORM_BUFFER, 0, paramBytes, paramsUniformBuf)
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, 0)

        var lastOffscreenTex = clearTex

        for (pass in compiledPasses) {
            val ps = pass.spec
            val isFinal = ps.isFinalPresent

            val targetFbo: Int
            val vpW: Int
            val vpH: Int
            var prevFeedbackTex = clearTex
            var targetObj: OffscreenTarget? = null
            var writeIdx = 0

            if (isFinal) {
                targetFbo = 0
                vpW = surfaceWidth
                vpH = surfaceHeight
            } else {
                val pw = (surfaceWidth * ps.scale).toInt().coerceAtLeast(1)
                val ph = (surfaceHeight * ps.scale).toInt().coerceAtLeast(1)
                val off = ensureOffscreenTarget(ps.id, pw, ph, ps.feedback) ?: continue
                writeIdx = if (off.textures.size > 1) 1 - off.readIndex else 0
                prevFeedbackTex = if (off.initialized[off.readIndex]) off.textures[off.readIndex] else clearTex
                targetFbo = off.fbos[writeIdx]
                vpW = off.width
                vpH = off.height
                targetObj = off
            }

            GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, targetFbo)
            GLES30.glViewport(0, 0, vpW, vpH)

            val preserve = !isFinal && ps.loadOp == "load" && (targetObj?.initialized?.get(writeIdx) == true)
            if (!preserve) {
                GLES30.glClearColor(0f, 0f, 0f, 0f)
                GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)
            }

            applyBlendMode(ps.blend)
            GLES30.glUseProgram(pass.program)
            GLES30.glBindVertexArray(pass.vao)

            if (pass.firstInstanceLoc >= 0) {
                GLES30.glUniform1ui(pass.firstInstanceLoc, 0)
            }

            // Bind named pass inputs (`ps.inputs`) on deterministic sampler units 0..N so multi-input
            // passes (e.g. `brushwork-present` sampling both `brushwork-strokes` and `brushwork-bloom-v`)
            // receive their exact declared textures, falling back to feedback or last offscreen pass.
            if (pass.samplerLocations.isNotEmpty()) {
                var unit = 0
                if (ps.inputs.isNotEmpty()) {
                    for (inPassId in ps.inputs) {
                        if (unit >= pass.samplerLocations.size) break
                        val srcOff = offscreenTargets[inPassId]
                        val tex = if (srcOff != null && srcOff.initialized[srcOff.readIndex]) {
                            srcOff.textures[srcOff.readIndex]
                        } else {
                            clearTex
                        }
                        GLES30.glActiveTexture(GLES30.GL_TEXTURE0 + unit)
                        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, tex)
                        GLES30.glUniform1i(pass.samplerLocations[unit], unit)
                        unit++
                    }
                    if (ps.feedback && unit < pass.samplerLocations.size) {
                        GLES30.glActiveTexture(GLES30.GL_TEXTURE0 + unit)
                        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, prevFeedbackTex)
                        GLES30.glUniform1i(pass.samplerLocations[unit], unit)
                        unit++
                    }
                    while (unit < pass.samplerLocations.size) {
                        GLES30.glActiveTexture(GLES30.GL_TEXTURE0 + unit)
                        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, clearTex)
                        GLES30.glUniform1i(pass.samplerLocations[unit], unit)
                        unit++
                    }
                } else {
                    val sampledTex = if (isFinal) lastOffscreenTex else if (ps.feedback) prevFeedbackTex else clearTex
                    for (i in pass.samplerLocations.indices) {
                        GLES30.glActiveTexture(GLES30.GL_TEXTURE0 + i)
                        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, sampledTex)
                        GLES30.glUniform1i(pass.samplerLocations[i], i)
                    }
                }
            }

            if (!isFinal && pass.instanceVbo != 0 && input.instanceCount > 0 && input.instanceBuffer != null && input.instanceByteLength > 0) {
                GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, pass.instanceVbo)
                GLES30.glBufferData(
                    GLES30.GL_ARRAY_BUFFER,
                    input.instanceByteLength,
                    input.instanceBuffer,
                    GLES30.GL_STREAM_DRAW,
                )
                GLES30.glDrawArraysInstanced(GLES30.GL_TRIANGLES, 0, 6, input.instanceCount)
            } else if (isFinal || pass.instanceVbo == 0) {
                GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, 3)
            }

            if (targetObj != null) {
                targetObj.initialized[writeIdx] = true
                targetObj.readIndex = writeIdx
                lastOffscreenTex = targetObj.textures[writeIdx]
            }
        }

        GLES30.glBindVertexArray(0)
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
    }

    fun release() {
        releaseGlResources()
    }

    private fun releaseGlResources() {
        for (pass in compiledPasses) {
            if (pass.instanceVbo != 0) GLES30.glDeleteBuffers(1, intArrayOf(pass.instanceVbo), 0)
            if (pass.vao != 0) GLES30.glDeleteVertexArrays(1, intArrayOf(pass.vao), 0)
            if (pass.program != 0) GLES30.glDeleteProgram(pass.program)
        }
        compiledPasses.clear()
        for (off in offscreenTargets.values) {
            GLES30.glDeleteTextures(off.textures.size, off.textures, 0)
            GLES30.glDeleteFramebuffers(off.fbos.size, off.fbos, 0)
        }
        offscreenTargets.clear()
        failedOffscreenSizes.clear()
        if (frameUbo != 0) { GLES30.glDeleteBuffers(1, intArrayOf(frameUbo), 0); frameUbo = 0 }
        if (paramsUbo != 0) { GLES30.glDeleteBuffers(1, intArrayOf(paramsUbo), 0); paramsUbo = 0 }
        if (clearTex != 0) { GLES30.glDeleteTextures(1, intArrayOf(clearTex), 0); clearTex = 0 }
    }

    private fun ensureOffscreenTarget(passId: String, width: Int, height: Int, pingPong: Boolean): OffscreenTarget? {
        val existing = offscreenTargets[passId]
        if (existing != null && existing.width == width && existing.height == height) {
            return existing
        }
        val sizeKey = width to height
        if (failedOffscreenSizes[passId] == sizeKey) {
            return null
        }
        if (existing != null) {
            // Remove before deleting GL handles so a failed reallocation never leaves stale/recycled names in the map.
            offscreenTargets.remove(passId)
            GLES30.glDeleteTextures(existing.textures.size, existing.textures, 0)
            GLES30.glDeleteFramebuffers(existing.fbos.size, existing.fbos, 0)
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

            GLES30.glTexImage2D(
                GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA16F,
                width, height, 0, GLES30.GL_RGBA, GLES30.GL_HALF_FLOAT, null,
            )
            GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, fbos[i])
            GLES30.glFramebufferTexture2D(
                GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                GLES30.GL_TEXTURE_2D, textures[i], 0,
            )
            if (GLES30.glCheckFramebufferStatus(GLES30.GL_FRAMEBUFFER) != GLES30.GL_FRAMEBUFFER_COMPLETE) {
                GLES30.glTexImage2D(
                    GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA8,
                    width, height, 0, GLES30.GL_RGBA, GLES30.GL_UNSIGNED_BYTE, null,
                )
                GLES30.glFramebufferTexture2D(
                    GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                    GLES30.GL_TEXTURE_2D, textures[i], 0,
                )
                val fallbackStatus = GLES30.glCheckFramebufferStatus(GLES30.GL_FRAMEBUFFER)
                if (fallbackStatus != GLES30.GL_FRAMEBUFFER_COMPLETE) {
                    GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
                    GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)
                    GLES30.glDeleteTextures(textures.size, textures, 0)
                    GLES30.glDeleteFramebuffers(fbos.size, fbos, 0)
                    failedOffscreenSizes[passId] = sizeKey
                    onError?.invoke("offscreen_fbo_incomplete:$passId:$fallbackStatus")
                    return null
                }
            }
            GLES30.glViewport(0, 0, width, height)
            GLES30.glClearColor(0f, 0f, 0f, 0f)
            GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)
        }
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)

        failedOffscreenSizes.remove(passId)
        val created = OffscreenTarget(
            textures = textures,
            fbos = fbos,
            initialized = BooleanArray(count),
            width = width,
            height = height,
        )
        offscreenTargets[passId] = created
        return created
    }

    private fun compilePass(spec: DotworkPortableGpuPass): CompiledPass {
        val vs = compileShader(GLES30.GL_VERTEX_SHADER, spec.glslEs300Vs, "${spec.id}:vs")
        val fs = compileShader(GLES30.GL_FRAGMENT_SHADER, spec.glslEs300Fs, "${spec.id}:fs")
        val program = GLES30.glCreateProgram()
        GLES30.glAttachShader(program, vs)
        GLES30.glAttachShader(program, fs)
        GLES30.glLinkProgram(program)
        GLES30.glDeleteShader(vs)
        GLES30.glDeleteShader(fs)

        val linkStatus = IntArray(1)
        GLES30.glGetProgramiv(program, GLES30.GL_LINK_STATUS, linkStatus, 0)
        if (linkStatus[0] == 0) {
            val log = GLES30.glGetProgramInfoLog(program)
            GLES30.glDeleteProgram(program)
            throw IllegalStateException("GLES3 link failed for pass \"${spec.id}\": $log")
        }

        // Bind both per-stage Naga UBO blocks (`*_block_0Vertex` and `*_block_0Fragment`) to slots 0/1.
        val allUbos = spec.glslVertexUboBlocks + spec.glslFragmentUboBlocks
        for (blockName in allUbos) {
            val idx = GLES30.glGetUniformBlockIndex(program, blockName)
            if (idx != GLES30.GL_INVALID_INDEX) {
                val isParams = blockName.contains("params", ignoreCase = true) ||
                    Regex("_1(Vertex|Fragment)?$").containsMatchIn(blockName)
                GLES30.glUniformBlockBinding(program, idx, if (isParams) 1 else 0)
            }
        }

        // Reflect active sampler2D uniforms sorted by Naga's `_group_G_binding_B` key.
        val activeCount = IntArray(1)
        GLES30.glGetProgramiv(program, GLES30.GL_ACTIVE_UNIFORMS, activeCount, 0)
        val samplerRegex = Regex("_group_(\\d+)_binding_(\\d+)")
        val reflected = ArrayList<Triple<Int, String, Int>>()
        val lengthBuf = IntArray(1)
        val sizeBuf = IntArray(1)
        val typeBuf = IntArray(1)
        val nameBytes = ByteArray(256)
        for (i in 0 until activeCount[0]) {
            GLES30.glGetActiveUniform(program, i, nameBytes.size, lengthBuf, 0, sizeBuf, 0, typeBuf, 0, nameBytes, 0)
            val type = typeBuf[0]
            if (type == GLES30.GL_SAMPLER_2D || type == GLES30.GL_INT_SAMPLER_2D || type == GLES30.GL_UNSIGNED_INT_SAMPLER_2D) {
                val name = String(nameBytes, 0, lengthBuf[0])
                val loc = GLES30.glGetUniformLocation(program, name)
                if (loc >= 0) {
                    val m = samplerRegex.find(name)
                    val key = if (m != null) m.groupValues[1].toInt() * 1000 + m.groupValues[2].toInt() else Int.MAX_VALUE
                    reflected.add(Triple(key, name, loc))
                }
            }
        }
        reflected.sortWith(compareBy<Triple<Int, String, Int>> { it.first }.thenBy { it.second })
        val samplerLocs = IntArray(reflected.size) { reflected[it].third }

        val vaoArr = IntArray(1)
        GLES30.glGenVertexArrays(1, vaoArr, 0)
        val vao = vaoArr[0]
        GLES30.glBindVertexArray(vao)

        var instanceVbo = 0
        if (spec.instanceAttributes.isNotEmpty() && spec.instanceStrideBytes > 0) {
            val vboArr = IntArray(1)
            GLES30.glGenBuffers(1, vboArr, 0)
            instanceVbo = vboArr[0]
            GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, instanceVbo)
            val stride = spec.instanceStrideBytes
            for (attr in spec.instanceAttributes) {
                GLES30.glEnableVertexAttribArray(attr.location)
                when (attr.format) {
                    "f32" -> GLES30.glVertexAttribPointer(attr.location, 1, GLES30.GL_FLOAT, false, stride, attr.offsetBytes)
                    "f32x2" -> GLES30.glVertexAttribPointer(attr.location, 2, GLES30.GL_FLOAT, false, stride, attr.offsetBytes)
                    "f32x3" -> GLES30.glVertexAttribPointer(attr.location, 3, GLES30.GL_FLOAT, false, stride, attr.offsetBytes)
                    "f32x4" -> GLES30.glVertexAttribPointer(attr.location, 4, GLES30.GL_FLOAT, false, stride, attr.offsetBytes)
                    "unorm8x4" -> GLES30.glVertexAttribPointer(attr.location, 4, GLES30.GL_UNSIGNED_BYTE, true, stride, attr.offsetBytes)
                    "u32" -> GLES30.glVertexAttribIPointer(attr.location, 1, GLES30.GL_UNSIGNED_INT, stride, attr.offsetBytes)
                }
                GLES30.glVertexAttribDivisor(attr.location, 1)
            }
        }
        GLES30.glBindVertexArray(0)

        val firstInstLoc = if (spec.glslUsesFirstInstanceUniform) {
            GLES30.glGetUniformLocation(program, "naga_vs_first_instance")
        } else {
            -1
        }

        return CompiledPass(
            spec = spec,
            program = program,
            vao = vao,
            instanceVbo = instanceVbo,
            firstInstanceLoc = firstInstLoc,
            samplerLocations = samplerLocs,
        )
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
            throw IllegalStateException("GLES3 shader compile failed ($label): $log")
        }
        return shader
    }

    private fun makeClearTexture(): Int {
        val arr = IntArray(1)
        GLES30.glGenTextures(1, arr, 0)
        val tex = arr[0]
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, tex)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_NEAREST)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_NEAREST)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)
        val px = ByteBuffer.allocateDirect(4)
        GLES30.glTexImage2D(GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA, 1, 1, 0, GLES30.GL_RGBA, GLES30.GL_UNSIGNED_BYTE, px)
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)
        return tex
    }

    private fun applyBlendMode(mode: String) {
        when (mode) {
            "premultiplied-alpha" -> {
                GLES30.glEnable(GLES30.GL_BLEND)
                GLES30.glBlendFuncSeparate(
                    GLES30.GL_ONE, GLES30.GL_ONE_MINUS_SRC_ALPHA,
                    GLES30.GL_ONE, GLES30.GL_ONE_MINUS_SRC_ALPHA,
                )
            }
            "additive" -> {
                GLES30.glEnable(GLES30.GL_BLEND)
                GLES30.glBlendFuncSeparate(GLES30.GL_ONE, GLES30.GL_ONE, GLES30.GL_ONE, GLES30.GL_ONE)
            }
            "multiply" -> {
                GLES30.glEnable(GLES30.GL_BLEND)
                GLES30.glBlendFuncSeparate(
                    GLES30.GL_DST_COLOR, GLES30.GL_ONE_MINUS_SRC_ALPHA,
                    GLES30.GL_ONE, GLES30.GL_ONE_MINUS_SRC_ALPHA,
                )
            }
            else -> GLES30.glDisable(GLES30.GL_BLEND)
        }
    }
}
