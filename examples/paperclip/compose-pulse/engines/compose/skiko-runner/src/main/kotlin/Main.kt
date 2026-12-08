package dev.dotwork.compose

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.scene.ImageComposeScene
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.java_websocket.WebSocket
import org.java_websocket.handshake.ClientHandshake
import org.java_websocket.server.WebSocketServer
import org.jetbrains.skia.EncodedImageFormat
import org.json.JSONObject
import java.io.File
import java.net.InetSocketAddress
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger

/**
 * Headless Jetpack Compose Desktop (Skiko / Skia) SurfaceRunner speaking fourthplaces/shared's
 * universal 12-byte binary WebSocket wire protocol (`0x02` lossless PNG + `rects` + input).
 */
@OptIn(InternalComposeUiApi::class)
fun main(args: Array<String>) {
    val requestedPort = args.firstOrNull()?.toIntOrNull() ?: 0
    val compiledPath = System.getenv("DOTWORK_COMPILED_JSON").orEmpty()
    val compiledJson = if (compiledPath.isNotEmpty() && File(compiledPath).isFile) {
        JSONObject(File(compiledPath).readText())
    } else {
        JSONObject()
    }
    val kotlinSrc = compiledJson.optString("kotlin", "")
    val defaultComp = compiledJson.optString("defaultComponent", "PulseComposeScreen")

    val server = ComposeSkikoStreamServer(InetSocketAddress("127.0.0.1", requestedPort), defaultComp, kotlinSrc)
    server.isReuseAddr = true
    server.start()
}

private fun packLosslessPng(width: Int, height: Int, seq: Int, pngBytes: ByteArray): ByteArray {
    val buf = ByteBuffer.allocate(12 + pngBytes.size).order(ByteOrder.LITTLE_ENDIAN)
    buf.put(0x02.toByte())
    buf.put(0)
    buf.put(0)
    buf.put(0)
    buf.putShort(width.toShort())
    buf.putShort(height.toShort())
    buf.putInt(seq)
    buf.put(pngBytes)
    return buf.array()
}

@OptIn(InternalComposeUiApi::class)
private class ComposeSkikoStreamServer(
    address: InetSocketAddress,
    private val defaultComponent: String,
    private val kotlinSrc: String,
) : WebSocketServer(address) {
    private val seq = AtomicInteger(0)
    private var widthPx = 412
    private var heightPx = 915
    private var darkMode = true
    private var steps by mutableStateOf(8420)
    private var activeTab by mutableStateOf(0)
    private val rects = ConcurrentHashMap<String, JSONObject>()
    private var scene: ImageComposeScene? = null

    override fun onStart() {
        rebuildScene()
        println("READY port=$port")
        System.out.flush()
    }

    override fun onOpen(conn: WebSocket, handshake: ClientHandshake) {
        pushFrame(conn)
    }

    override fun onClose(conn: WebSocket, code: Int, reason: String, remote: Boolean) {}

    override fun onError(conn: WebSocket?, ex: Exception) {
        System.err.println("ComposeSkikoStreamServer error: ${ex.message}")
    }

    override fun onMessage(conn: WebSocket, message: String) {
        val msg = runCatching { JSONObject(message) }.getOrNull() ?: return
        when (msg.optString("type")) {
            "resize" -> {
                widthPx = msg.optInt("width", widthPx).coerceIn(240, 1400)
                heightPx = msg.optInt("height", heightPx).coerceIn(320, 1400)
                rebuildScene()
                pushFrame(conn)
            }
            "colorScheme" -> {
                darkMode = msg.optString("value", "dark") != "light"
                rebuildScene()
                pushFrame(conn)
            }
            "pointer" -> {
                val action = msg.optString("action", "click")
                val x = msg.optDouble("x", 0.0).toFloat()
                val y = msg.optDouble("y", 0.0).toFloat()
                val type = when (action) {
                    "down" -> PointerEventType.Press
                    "up" -> PointerEventType.Release
                    else -> PointerEventType.Move
                }
                scene?.sendPointerEvent(type, Offset(x, y))
                if (action == "click") {
                    scene?.sendPointerEvent(PointerEventType.Press, Offset(x, y))
                    scene?.sendPointerEvent(PointerEventType.Release, Offset(x, y))
                }
                pushFrame(conn)
            }
            "restoreState" -> {
                val st = msg.optJSONObject("state")
                if (st != null) {
                    activeTab = st.optString("activeTab", "0").toIntOrNull() ?: 0
                    steps = st.optString("steps", "8420").toIntOrNull() ?: 8420
                    pushFrame(conn)
                }
            }
        }
    }

    @Synchronized
    private fun rebuildScene() {
        scene?.close()
        rects.clear()
        val s = ImageComposeScene(width = widthPx, height = heightPx, density = Density(1f))
        s.setContent {
            val scheme = if (darkMode) darkColorScheme() else lightColorScheme()
            MaterialTheme(colorScheme = scheme) {
                PulseComposeSurface(
                    title = defaultComponent,
                    kotlinLines = kotlinSrc.lines().size,
                    steps = steps,
                    activeTab = activeTab,
                    onBoost = { steps += 500 },
                    onToggleTab = { activeTab = if (activeTab == 0) 1 else 0 },
                    onRect = { id, x, y, w, h ->
                        rects[id] = JSONObject()
                            .put("x", x.toDouble())
                            .put("y", y.toDouble())
                            .put("width", w.toDouble())
                            .put("height", h.toDouble())
                            .put("sourceId", id)
                    },
                )
            }
        }
        scene = s
    }

    @Synchronized
    private fun pushFrame(conn: WebSocket) {
        val t0 = System.nanoTime()
        val img = scene?.render() ?: return
        val pngData = img.encodeToData(EncodedImageFormat.PNG)?.bytes ?: return
        val frameSeq = seq.incrementAndGet()
        val ms = (System.nanoTime() - t0) / 1_000_000.0

        val hello = JSONObject()
            .put("type", "hello")
            .put("target", "compose")
            .put("renderer", "skiko-jvm")
            .put("capabilities", JSONObject().put("h264", false).put("losslessSettle", true).put("input", true).put("rects", true))
            .put("components", listOf(defaultComponent))
            .put("component", defaultComponent)
            .put("width", widthPx)
            .put("height", heightPx)
            .put("pixelWidth", widthPx)
            .put("pixelHeight", heightPx)
            .put("scale", 1)
            .put("colorScheme", if (darkMode) "dark" else "light")
        conn.send(hello.toString())
        conn.send(packLosslessPng(widthPx, heightPx, frameSeq, pngData))

        val rectsObj = JSONObject()
        rects.forEach { (k, v) -> rectsObj.put(k, v) }
        conn.send(
            JSONObject()
                .put("type", "rects")
                .put("width", widthPx)
                .put("height", heightPx)
                .put("scale", 1)
                .put("rects", rectsObj)
                .toString()
        )
        conn.send(
            JSONObject()
                .put("type", "stats")
                .put("idle", true)
                .put("framesEncoded", frameSeq)
                .put("avgCaptureMs", Math.round(ms * 100.0) / 100.0)
                .toString()
        )
    }
}

@Composable
private fun PulseComposeSurface(
    title: String,
    kotlinLines: Int,
    steps: Int,
    activeTab: Int,
    onBoost: () -> Unit,
    onToggleTab: () -> Unit,
    onRect: (String, Float, Float, Float, Float) -> Unit,
) {
    fun Modifier.track(id: String) = onGloballyPositioned { coords ->
        val b = coords.boundsInRoot()
        onRect(id, b.left, b.top, b.width, b.height)
    }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(
            modifier = Modifier.fillMaxSize().padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                text = "JETPACK COMPOSE · SKIKO LIVE",
                color = Color(0xFF52FFD8),
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = title,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.track("compose-title"),
            )
            Card(
                shape = RoundedCornerShape(18.dp),
                modifier = Modifier.fillMaxWidth().track("compose-hero").clickable { onBoost() },
            ) {
                Column(modifier = Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("DAILY STEPS", fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text("$steps", fontSize = 36.sp, fontWeight = FontWeight.ExtraBold)
                    Text(
                        "Compiled Kotlin: $kotlinLines lines · Tap to +500 steps",
                        fontSize = 12.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth()) {
                Button(
                    onClick = onBoost,
                    modifier = Modifier.weight(1f).track("compose-boost-btn"),
                ) {
                    Text("+500 Steps")
                }
                OutlinedButton(
                    onClick = onToggleTab,
                    modifier = Modifier.weight(1f).track("compose-mode-btn"),
                ) {
                    Text(if (activeTab == 0) "Tab: Today" else "Tab: Activity")
                }
            }
        }
    }
}
