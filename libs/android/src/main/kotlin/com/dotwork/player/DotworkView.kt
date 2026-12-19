package com.dotwork.player

import android.graphics.BitmapFactory
import android.opengl.GLSurfaceView
import android.view.MotionEvent
import android.widget.ImageView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.viewinterop.AndroidView

/**
 * Declarative Jetpack Compose view for ANY `.dotwork` bundle (`skin`, `brushwork`, or `portable-gpu`),
 * backed by native OpenGL ES 3.0 and Dotwork's single-source Rust engine (`dotwork-runtime` via JNI).
 *
 * Matches the exact call signature emitted by `paperclip-native` (`target compose`) and provides
 * 1:1 runtime parity with Apple's SwiftUI + Metal `DotworkView`:
 * ```kotlin
 * DotworkView(bundleName = "currents", params = mapOf("wake" to 0.7))
 * DotworkView(bundleName = "brushwork", storyboard = scrollProgress)
 * ```
 */
@Composable
fun DotworkView(
    bundleName: String,
    params: Map<String, Any?> = emptyMap(),
    roles: Map<String, String> = emptyMap(),
    drivers: Map<String, Double> = emptyMap(),
    sceneId: String? = null,
    storyboard: Float? = null,
    cue: Pair<String, Int>? = null,
    playing: Boolean = true,
    calm: Boolean = false,
    portableGpuFrameProvider: DotworkPortableGpuFrameProvider? = null,
    onError: ((String) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val bundle = remember(bundleName) {
        DotworkBundle.fromAsset(context, bundleName)
    }
    DotworkView(
        bundle = bundle,
        params = params,
        roles = roles,
        drivers = drivers,
        sceneId = sceneId,
        storyboard = storyboard,
        cue = cue,
        playing = playing,
        calm = calm,
        portableGpuFrameProvider = portableGpuFrameProvider,
        onError = onError,
        modifier = modifier,
    )
}

@Composable
fun DotworkView(
    bundle: DotworkBundle,
    params: Map<String, Any?> = emptyMap(),
    roles: Map<String, String> = emptyMap(),
    drivers: Map<String, Double> = emptyMap(),
    sceneId: String? = null,
    storyboard: Float? = null,
    cue: Pair<String, Int>? = null,
    playing: Boolean = true,
    calm: Boolean = false,
    portableGpuFrameProvider: DotworkPortableGpuFrameProvider? = null,
    onError: ((String) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    when (bundle.kind) {
        DotworkBundleKind.SKIN -> {
            DotworkSkinView(
                bundle = bundle,
                params = params,
                roles = roles,
                drivers = drivers,
                sceneId = sceneId,
                cue = cue,
                playing = playing,
                calm = calm,
                modifier = modifier,
            )
        }
        DotworkBundleKind.BRUSHWORK -> {
            if (bundle.requiresBrushworkJs) {
                LaunchedEffect(bundle) {
                    onError?.invoke("brushwork_requires_js")
                }
                DotworkPosterFallbackView(posterBytes = bundle.posterBytes, modifier = modifier)
            } else {
                DotworkBrushworkView(
                    bundle = bundle,
                    params = params,
                    roles = roles,
                    drivers = drivers,
                    sceneId = sceneId,
                    storyboard = storyboard,
                    playing = playing,
                    calm = calm,
                    onError = onError,
                    modifier = modifier,
                )
            }
        }
        DotworkBundleKind.PORTABLE_GPU -> {
            val spec = bundle.portableGpuSpec
            if (spec != null) {
                if (spec.requiresFrameProvider && portableGpuFrameProvider == null) {
                    LaunchedEffect(bundle) {
                        onError?.invoke("portable_gpu_requires_frame_provider")
                    }
                    DotworkPosterFallbackView(posterBytes = bundle.posterBytes, modifier = modifier)
                } else {
                    DotworkPortableGpuView(
                        spec = spec,
                        playing = playing,
                        frameProvider = portableGpuFrameProvider,
                        onError = onError,
                        modifier = modifier,
                    )
                }
            }
        }
    }
}

@Composable
private fun DotworkPosterFallbackView(
    posterBytes: ByteArray?,
    modifier: Modifier,
) {
    val bitmap = remember(posterBytes) {
        posterBytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
    }
    if (bitmap != null) {
        AndroidView(
            modifier = modifier,
            factory = { ctx ->
                ImageView(ctx).apply {
                    scaleType = ImageView.ScaleType.CENTER_CROP
                    setImageBitmap(bitmap)
                }
            },
            update = { view ->
                view.setImageBitmap(bitmap)
            },
        )
    }
}

@Composable
private fun DotworkSkinView(
    bundle: DotworkBundle,
    params: Map<String, Any?>,
    roles: Map<String, String>,
    drivers: Map<String, Double>,
    sceneId: String?,
    cue: Pair<String, Int>?,
    playing: Boolean,
    calm: Boolean,
    modifier: Modifier,
) {
    val density = LocalDensity.current.density
    key(bundle, density) {
        val renderer = remember(bundle, density) { DotworkSkinGlesRenderer(bundle, displayDensity = density) }

        AndroidView(
            modifier = modifier,
            factory = { ctx ->
                GLSurfaceView(ctx).apply {
                    setEGLContextClientVersion(3)
                    preserveEGLContextOnPause = true
                    setRenderer(renderer)
                    renderMode = if (playing) {
                        GLSurfaceView.RENDERMODE_CONTINUOUSLY
                    } else {
                        GLSurfaceView.RENDERMODE_WHEN_DIRTY
                    }
                }
            },
            update = { view ->
                renderer.applyConfig(
                    params = params,
                    roles = roles,
                    drivers = drivers,
                    sceneId = sceneId,
                    cue = cue,
                    playing = playing,
                    calm = calm,
                )
                val targetMode = if (playing) {
                    GLSurfaceView.RENDERMODE_CONTINUOUSLY
                } else {
                    GLSurfaceView.RENDERMODE_WHEN_DIRTY
                }
                if (view.renderMode != targetMode) {
                    view.renderMode = targetMode
                }
                if (!playing) {
                    view.requestRender()
                }
            },
            onRelease = { view ->
                view.queueEvent { renderer.release() }
            },
        )
    }
}

@Composable
private fun DotworkBrushworkView(
    bundle: DotworkBundle,
    params: Map<String, Any?>,
    roles: Map<String, String>,
    drivers: Map<String, Double>,
    sceneId: String?,
    storyboard: Float?,
    playing: Boolean,
    calm: Boolean,
    onError: ((String) -> Unit)?,
    modifier: Modifier,
) {
    val resolvedSceneId = sceneId ?: (params["scene"] as? String) ?: (params["sceneId"] as? String)
    val resolvedStoryboard =
        storyboard
            ?: (drivers["storyboard"] ?: drivers["scroll"])?.toFloat()
            ?: (params["storyboard"] as? Number)?.toFloat()
    val resolvedCalm = calm || (params["calm"] as? Boolean == true)

    key(bundle) {
        val renderer = remember(bundle) { DotworkBrushworkGlesRenderer(bundle) }

        AndroidView(
            modifier = modifier,
            factory = { ctx ->
                renderer.onError = onError
                GLSurfaceView(ctx).apply {
                    setEGLContextClientVersion(3)
                    preserveEGLContextOnPause = true
                    setRenderer(renderer)
                    renderMode = if (playing) {
                        GLSurfaceView.RENDERMODE_CONTINUOUSLY
                    } else {
                        GLSurfaceView.RENDERMODE_WHEN_DIRTY
                    }
                    setOnTouchListener { v, event ->
                        val w = v.width.coerceAtLeast(1).toDouble()
                        val h = v.height.coerceAtLeast(1).toDouble()
                        val nx = (event.x / w).coerceIn(0.0, 1.0)
                        val ny = (event.y / h).coerceIn(0.0, 1.0)
                        when (event.actionMasked) {
                            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE -> {
                                renderer.setPointer(nx, ny, active = true, down = true)
                                if (!renderer.playing) requestRender()
                                true
                            }
                            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                                renderer.setPointer(nx, ny, active = false, down = false)
                                if (!renderer.playing) requestRender()
                                true
                            }
                            else -> false
                        }
                    }
                }
            },
            update = { view ->
                renderer.onError = onError
                renderer.sceneId = resolvedSceneId
                renderer.storyboard = resolvedStoryboard
                renderer.roles = roles
                renderer.params = params
                renderer.playing = playing
                renderer.calm = resolvedCalm
                val targetMode = if (playing) {
                    GLSurfaceView.RENDERMODE_CONTINUOUSLY
                } else {
                    GLSurfaceView.RENDERMODE_WHEN_DIRTY
                }
                if (view.renderMode != targetMode) {
                    view.renderMode = targetMode
                }
                if (!playing) {
                    view.requestRender()
                }
            },
            onRelease = { view ->
                view.queueEvent { renderer.release() }
            },
        )
    }
}

@Composable
private fun DotworkPortableGpuView(
    spec: DotworkPortableGpuSpec,
    playing: Boolean,
    frameProvider: DotworkPortableGpuFrameProvider?,
    onError: ((String) -> Unit)?,
    modifier: Modifier,
) {
    key(spec, frameProvider) {
        val renderer = remember(spec, frameProvider) {
            DotworkPortableGpuGlesRenderer(spec, frameProvider = frameProvider)
        }

        AndroidView(
            modifier = modifier,
            factory = { ctx ->
                renderer.onError = onError
                GLSurfaceView(ctx).apply {
                    setEGLContextClientVersion(3)
                    preserveEGLContextOnPause = true
                    setRenderer(renderer)
                    renderMode = if (playing) {
                        GLSurfaceView.RENDERMODE_CONTINUOUSLY
                    } else {
                        GLSurfaceView.RENDERMODE_WHEN_DIRTY
                    }
                }
            },
            update = { view ->
                renderer.onError = onError
                renderer.playing = playing
                val targetMode = if (playing) {
                    GLSurfaceView.RENDERMODE_CONTINUOUSLY
                } else {
                    GLSurfaceView.RENDERMODE_WHEN_DIRTY
                }
                if (view.renderMode != targetMode) {
                    view.renderMode = targetMode
                }
                if (!playing) {
                    view.requestRender()
                }
            },
            onRelease = { view ->
                view.queueEvent { renderer.release() }
            },
        )
    }
}
