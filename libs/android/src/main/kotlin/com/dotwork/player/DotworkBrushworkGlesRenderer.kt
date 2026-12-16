package com.dotwork.player

import android.opengl.GLSurfaceView
import org.json.JSONObject
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

/**
 * Pure-native OpenGL ES 3.0 renderer for `dotwork/brushwork` bundles on Android.
 *
 * Thin ~70-line adapter coupling the single-source Rust engine ([DotworkNativeBrushwork]) directly
 * into the shared multi-pass [DotworkPortableGpuGlesRenderer] — zero duplicated GLES shader, VAO,
 * or FBO code, zero duplicated simulation math, and zero WebView.
 */
class DotworkBrushworkGlesRenderer(
    private val bundle: DotworkBundle,
    @Volatile var onError: ((String) -> Unit)? = null,
) : GLSurfaceView.Renderer {
    init {
        require(!bundle.requiresBrushworkJs) {
            "Brushwork bundle \"${bundle.title}\" requires brushwork-js and cannot run on native GLES3."
        }
    }

    @Volatile var sceneId: String? = null
    @Volatile var storyboard: Float? = null
    @Volatile var playing: Boolean = true
    @Volatile var calm: Boolean = false
    @Volatile var roles: Map<String, String> = emptyMap()
    @Volatile var params: Map<String, Any?> = emptyMap()

    private var appliedRoles: Map<String, String> = emptyMap()
    private var appliedParams: Map<String, Any?> = emptyMap()

    @Volatile private var pointerX: Double = 0.5
    @Volatile private var pointerY: Double = 0.5
    @Volatile private var pointerActive: Boolean = false
    @Volatile private var pointerDown: Boolean = false

    private var engine: DotworkNativeBrushwork? = null
    private var gpuRenderer: DotworkPortableGpuGlesRenderer? = null

    fun setPointer(xNorm: Double, yNorm: Double, active: Boolean, down: Boolean) {
        pointerX = xNorm
        pointerY = yNorm
        pointerActive = active
        pointerDown = down
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        try {
            val spec = bundle.portableGpuSpec
                ?: throw IllegalStateException("Bundle \"${bundle.title}\" does not contain compiled portableGpu passes.")
            val bookJson = bundle.brushworkBookJson
                ?: throw IllegalStateException("Brushwork bundle \"${bundle.title}\" is missing book.json.")

            if (engine == null) {
                val assets = HashMap<String, ByteArray>()
                for (key in bundle.allAssetKeys) {
                    bundle.assetData(key)?.let { assets[key] = it }
                }
                engine = DotworkNativeBrushwork(bookJson, spec.maxInstances, assets)
            }
            val renderer = gpuRenderer ?: DotworkPortableGpuGlesRenderer(
                spec = spec,
                frameProvider = DotworkPortableGpuFrameProvider { widthPx, heightPx, timeSecs, dtSecs ->
                    val eng = engine ?: return@DotworkPortableGpuFrameProvider null
                    val nextRoles = roles
                    if (nextRoles != appliedRoles) {
                        eng.clearRoleOverrides()
                        for ((role, hex) in nextRoles) {
                            eng.setRoleOverride(role, hex)
                        }
                        appliedRoles = nextRoles
                    }
                    val nextParams = params
                    if (nextParams != appliedParams) {
                        val lookObj = JSONObject()
                        val entries = ArrayList<Pair<String, Any>>()
                        for ((k, v) in nextParams) {
                            if (k == "scene" || k == "sceneId" || k == "storyboard" || k == "calm") continue
                            if (v is Number || v is Boolean || v is String) {
                                lookObj.put(k, v)
                                entries.add(k to v)
                            }
                        }
                        if (entries.isEmpty()) {
                            val clearLook = JSONObject()
                                .put("replace", false)
                                .put("look", JSONObject.NULL)
                                .toString()
                                .toByteArray(Charsets.UTF_8)
                            eng.applyPreviewPatchJson(clearLook)
                        } else {
                            val patch = JSONObject()
                                .put("replace", false)
                                .put("look", lookObj)
                                .toString()
                                .toByteArray(Charsets.UTF_8)
                            if (!eng.applyPreviewPatchJson(patch)) {
                                val clearLook = JSONObject()
                                    .put("replace", false)
                                    .put("look", JSONObject.NULL)
                                    .toString()
                                    .toByteArray(Charsets.UTF_8)
                                eng.applyPreviewPatchJson(clearLook)
                                for ((k, v) in entries) {
                                    val single = JSONObject()
                                        .put("replace", false)
                                        .put("look", JSONObject().put(k, v))
                                        .toString()
                                        .toByteArray(Charsets.UTF_8)
                                    eng.applyPreviewPatchJson(single)
                                }
                            }
                        }
                        appliedParams = nextParams
                    }
                    eng.setPointer(pointerX, pointerY, pointerActive, pointerDown)
                    val ok = eng.step(
                        timeSecs = timeSecs,
                        dtSecs = dtSecs,
                        widthPx = widthPx.toDouble(),
                        heightPx = heightPx.toDouble(),
                        sceneId = sceneId,
                        storyboard = storyboard,
                        calm = calm,
                    )
                    if (!ok) return@DotworkPortableGpuFrameProvider null
                    DotworkPortableGpuFrameInput(
                        timeSecs = timeSecs,
                        dtSecs = dtSecs,
                        paramsUniforms = eng.paramsUniforms,
                        instanceBuffer = eng.instanceBuffer,
                        instanceByteLength = eng.lastInstanceByteLength,
                        instanceCount = eng.lastInstanceCount,
                    )
                },
                onError = { code -> onError?.invoke(code) },
            ).also { gpuRenderer = it }

            renderer.playing = playing
            renderer.onSurfaceCreated(gl, config)
        } catch (t: Throwable) {
            onError?.invoke(t.message ?: "brushwork-gles-init-failed")
        }
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        gpuRenderer?.onSurfaceChanged(gl, width, height)
    }

    override fun onDrawFrame(gl: GL10?) {
        val renderer = gpuRenderer ?: return
        renderer.playing = playing
        renderer.onDrawFrame(gl)
    }

    fun release() {
        gpuRenderer?.release()
        gpuRenderer = null
        engine?.close()
        engine = null
    }
}
