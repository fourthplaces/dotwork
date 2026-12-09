package com.dotwork.player

import android.opengl.GLSurfaceView
import android.view.MotionEvent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView

/**
 * Declarative Jetpack Compose view for any `.dotwork` bundle, backed by native OpenGL ES 3.0
 * and Dotwork's single-source Rust simulation engine (`dotwork-runtime` via JNI).
 *
 * Matches the exact call signature emitted by `paperclip-native` (`target compose`):
 * ```kotlin
 * DotworkView(bundleName = "brushwork")
 * DotworkView(bundleName = "brushwork", params = mapOf("storyboard" to scrollProgress))
 * ```
 */
@Composable
fun DotworkView(
    bundleName: String,
    params: Map<String, Any?> = emptyMap(),
    sceneId: String? = null,
    storyboard: Float? = null,
    playing: Boolean = true,
    calm: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val bundle = remember(bundleName) {
        DotworkBundle.fromAsset(context, bundleName)
    }
    DotworkView(
        bundle = bundle,
        params = params,
        sceneId = sceneId,
        storyboard = storyboard,
        playing = playing,
        calm = calm,
        modifier = modifier,
    )
}

@Composable
fun DotworkView(
    bundle: DotworkBundle,
    params: Map<String, Any?> = emptyMap(),
    sceneId: String? = null,
    storyboard: Float? = null,
    playing: Boolean = true,
    calm: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val renderer = remember(bundle) { DotworkBrushworkGlesRenderer(bundle) }

    val resolvedSceneId = sceneId ?: (params["scene"] as? String) ?: (params["sceneId"] as? String)
    val resolvedStoryboard = storyboard ?: (params["storyboard"] as? Number)?.toFloat()
    val resolvedCalm = calm || (params["calm"] as? Boolean == true)

    DisposableEffect(renderer) {
        onDispose {
            renderer.release()
        }
    }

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
            renderer.sceneId = resolvedSceneId
            renderer.storyboard = resolvedStoryboard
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
    )
}
