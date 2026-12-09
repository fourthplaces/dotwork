package com.dotwork.player

import android.opengl.GLES30
import android.opengl.GLSurfaceView
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

/**
 * Pure-native OpenGL ES 3.0 renderer for `dotwork/brushwork` bundles on Android.
 *
 * Runs the **exact same single-source WGSL shaders** (`brushwork_strokes.wgsl` + `brushwork_present.wgsl`)
 * precompiled at build time by Rust + Naga into GLSL ES 3.00 (`glslEs300Vs` / `glslEs300Fs`), driven by
 * the **exact same single-source Rust engine** (`DotworkNativeBrushwork` -> `dotwork-runtime`).
 * Zero WebView, zero duplicated shaders, zero duplicated simulation math.
 */
class DotworkBrushworkGlesRenderer(
    private val bundle: DotworkBundle,
) : GLSurfaceView.Renderer {

    private class CompiledPass(
        val spec: DotworkPortableGpuPass,
        val program: Int,
        val vao: Int,
        val instanceVbo: Int,
        val firstInstanceLoc: Int,
        val samplerLocations: IntArray,
    )

    @Volatile var sceneId: String? = null
    @Volatile var storyboard: Float? = null
    @Volatile var playing: Boolean = true
    @Volatile var calm: Boolean = false

    @Volatile private var pointerX: Double = 0.5
    @Volatile private var pointerY: Double = 0.5
    @Volatile private var pointerActive: Boolean = false
    @Volatile private var pointerDown: Boolean = false

    fun setPointer(xNorm: Double, yNorm: Double, active: Boolean, down: Boolean) {
        pointerX = xNorm
        pointerY = yNorm
        pointerActive = active
        pointerDown = down
    }

    private var engine: DotworkNativeBrushwork? = null
    private val compiledPasses = ArrayList<CompiledPass>()

    private var frameUbo: Int = 0
    private var paramsUbo: Int = 0
    private var offscreenFbo: Int = 0
    private var offscreenTex: Int = 0
    private var surfaceWidth: Int = 1
    private var surfaceHeight: Int = 1
    private var fboWidth: Int = 0
    private var fboHeight: Int = 0

    private var simTimeSecs: Double = 0.0
    private var lastFrameNanos: Long = 0L

    private val frameUniformBuf: FloatBuffer = ByteBuffer.allocateDirect(4 * 4)
        .order(ByteOrder.nativeOrder())
        .asFloatBuffer()
    private val paramsUniformBuf: FloatBuffer = ByteBuffer.allocateDirect(8 * 4)
        .order(ByteOrder.nativeOrder())
        .asFloatBuffer()

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        releaseGlResources()

        val spec = bundle.portableGpuSpec
            ?: throw IllegalStateException("Bundle \"${bundle.title}\" does not contain compiled portableGpu passes.")
        val bookJson = bundle.brushworkBookJson
            ?: throw IllegalStateException("Brushwork bundle \"${bundle.title}\" is missing book.json.")

        if (engine == null) {
            engine = DotworkNativeBrushwork(bookJson, spec.maxInstances)
        }

        val ubos = IntArray(2)
        GLES30.glGenBuffers(2, ubos, 0)
        frameUbo = ubos[0]
        paramsUbo = ubos[1]

        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, frameUbo)
        GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, 16, null, GLES30.GL_DYNAMIC_DRAW)
        GLES30.glBindBufferBase(GLES30.GL_UNIFORM_BUFFER, 0, frameUbo)

        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, paramsUbo)
        GLES30.glBufferData(GLES30.GL_UNIFORM_BUFFER, 32, null, GLES30.GL_DYNAMIC_DRAW)
        GLES30.glBindBufferBase(GLES30.GL_UNIFORM_BUFFER, 1, paramsUbo)
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, 0)

        for (passSpec in spec.passes) {
            compiledPasses.add(compilePass(passSpec))
        }
        lastFrameNanos = System.nanoTime()
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        surfaceWidth = width.coerceAtLeast(1)
        surfaceHeight = height.coerceAtLeast(1)
        ensureOffscreenTarget(surfaceWidth, surfaceHeight)
    }

    override fun onDrawFrame(gl: GL10?) {
        val eng = engine ?: return
        if (compiledPasses.isEmpty()) return

        val now = System.nanoTime()
        val dt = if (playing && lastFrameNanos > 0L) {
            ((now - lastFrameNanos) / 1_000_000_000.0).coerceIn(0.001, 0.05)
        } else {
            0.0
        }
        lastFrameNanos = now
        simTimeSecs += dt

        eng.setPointer(pointerX, pointerY, pointerActive, pointerDown)
        val ok = eng.step(
            timeSecs = simTimeSecs,
            dtSecs = if (dt > 0.0) dt else (1.0 / 60.0),
            widthPx = surfaceWidth.toDouble(),
            heightPx = surfaceHeight.toDouble(),
            sceneId = sceneId,
            storyboard = storyboard,
            calm = calm,
        )
        if (!ok) return

        // Upload Frame UBO (binding 0): vec2 res, f32 time, f32 dt.
        frameUniformBuf.clear()
        frameUniformBuf.put(surfaceWidth.toFloat())
        frameUniformBuf.put(surfaceHeight.toFloat())
        frameUniformBuf.put(simTimeSecs.toFloat())
        frameUniformBuf.put((if (dt > 0.0) dt else 1.0 / 60.0).toFloat())
        frameUniformBuf.flip()
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, frameUbo)
        GLES30.glBufferSubData(GLES30.GL_UNIFORM_BUFFER, 0, 16, frameUniformBuf)

        // Upload BrushworkParams UBO (binding 1): 8 floats produced by Rust.
        paramsUniformBuf.clear()
        paramsUniformBuf.put(eng.paramsUniforms, 0, 8)
        paramsUniformBuf.flip()
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, paramsUbo)
        GLES30.glBufferSubData(GLES30.GL_UNIFORM_BUFFER, 0, 32, paramsUniformBuf)
        GLES30.glBindBuffer(GLES30.GL_UNIFORM_BUFFER, 0)

        ensureOffscreenTarget(surfaceWidth, surfaceHeight)

        for (pass in compiledPasses) {
            val isFinal = pass.spec.isFinalPresent
            GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, if (isFinal) 0 else offscreenFbo)
            GLES30.glViewport(0, 0, surfaceWidth, surfaceHeight)

            if (pass.spec.loadOp != "load") {
                GLES30.glClearColor(0f, 0f, 0f, 0f)
                GLES30.glClear(GLES30.GL_COLOR_BUFFER_BIT)
            }

            applyBlendMode(pass.spec.blend)
            GLES30.glUseProgram(pass.program)
            GLES30.glBindVertexArray(pass.vao)

            if (pass.firstInstanceLoc >= 0) {
                GLES30.glUniform1ui(pass.firstInstanceLoc, 0)
            }

            if (isFinal) {
                // Present pass samples the offscreen brushstroke accumulation texture.
                for (unit in pass.samplerLocations.indices) {
                    GLES30.glActiveTexture(GLES30.GL_TEXTURE0 + unit)
                    GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, offscreenTex)
                    GLES30.glUniform1i(pass.samplerLocations[unit], unit)
                }
                GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, 3)
            } else if (pass.instanceVbo != 0 && eng.lastInstanceCount > 0) {
                GLES30.glBindBuffer(GLES30.GL_ARRAY_BUFFER, pass.instanceVbo)
                GLES30.glBufferData(
                    GLES30.GL_ARRAY_BUFFER,
                    eng.lastInstanceByteLength,
                    eng.instanceBuffer,
                    GLES30.GL_STREAM_DRAW,
                )
                GLES30.glDrawArraysInstanced(
                    GLES30.GL_TRIANGLES,
                    0,
                    6,
                    eng.lastInstanceCount,
                )
            }
        }

        GLES30.glBindVertexArray(0)
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
    }

    fun release() {
        releaseGlResources()
        engine?.close()
        engine = null
    }

    private fun releaseGlResources() {
        for (pass in compiledPasses) {
            if (pass.instanceVbo != 0) GLES30.glDeleteBuffers(1, intArrayOf(pass.instanceVbo), 0)
            if (pass.vao != 0) GLES30.glDeleteVertexArrays(1, intArrayOf(pass.vao), 0)
            if (pass.program != 0) GLES30.glDeleteProgram(pass.program)
        }
        compiledPasses.clear()
        if (frameUbo != 0) { GLES30.glDeleteBuffers(1, intArrayOf(frameUbo), 0); frameUbo = 0 }
        if (paramsUbo != 0) { GLES30.glDeleteBuffers(1, intArrayOf(paramsUbo), 0); paramsUbo = 0 }
        if (offscreenTex != 0) { GLES30.glDeleteTextures(1, intArrayOf(offscreenTex), 0); offscreenTex = 0 }
        if (offscreenFbo != 0) { GLES30.glDeleteFramebuffers(1, intArrayOf(offscreenFbo), 0); offscreenFbo = 0 }
        fboWidth = 0
        fboHeight = 0
    }

    private fun ensureOffscreenTarget(width: Int, height: Int) {
        if (offscreenFbo != 0 && fboWidth == width && fboHeight == height) return
        if (offscreenTex != 0) GLES30.glDeleteTextures(1, intArrayOf(offscreenTex), 0)
        if (offscreenFbo != 0) GLES30.glDeleteFramebuffers(1, intArrayOf(offscreenFbo), 0)

        val texArr = IntArray(1)
        val fboArr = IntArray(1)
        GLES30.glGenTextures(1, texArr, 0)
        GLES30.glGenFramebuffers(1, fboArr, 0)
        offscreenTex = texArr[0]
        offscreenFbo = fboArr[0]

        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, offscreenTex)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE)
        GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE)

        // Prefer RGBA16F for high-precision impasto accumulation; gracefully fall back to RGBA8 on older GPUs.
        GLES30.glTexImage2D(
            GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA16F,
            width, height, 0, GLES30.GL_RGBA, GLES30.GL_HALF_FLOAT, null,
        )
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, offscreenFbo)
        GLES30.glFramebufferTexture2D(
            GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
            GLES30.GL_TEXTURE_2D, offscreenTex, 0,
        )
        if (GLES30.glCheckFramebufferStatus(GLES30.GL_FRAMEBUFFER) != GLES30.GL_FRAMEBUFFER_COMPLETE) {
            GLES30.glTexImage2D(
                GLES30.GL_TEXTURE_2D, 0, GLES30.GL_RGBA8,
                width, height, 0, GLES30.GL_RGBA, GLES30.GL_UNSIGNED_BYTE, null,
            )
            GLES30.glFramebufferTexture2D(
                GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                GLES30.GL_TEXTURE_2D, offscreenTex, 0,
            )
        }
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0)
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0)
        fboWidth = width
        fboHeight = height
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
