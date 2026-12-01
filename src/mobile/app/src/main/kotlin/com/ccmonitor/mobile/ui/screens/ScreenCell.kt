package com.ccmonitor.mobile.ui.screens

import android.annotation.SuppressLint
import android.content.Context
import android.net.Uri
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebMessagePortCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.wire.gen.MachineDot
import com.ccmonitor.mobile.ui.common.StatusDot

/*
 * 屏幕一格（同桌面那一格）：头一行屏名 · 那台 · 尺寸，［接手］/［交回］·［截图给 agent］；中间画面（WebView 里的 noVNC，底色同桌面 `--bg-2`、按格缩放、
 * 不改屏的分辨率），接手中描一圈强调色；断了画面留最后一帧、盖一层那一句 ＋［重连］；底下一行此刻怎样。
 */

private val DOT =
    mapOf(
        CellState.CONNECTING to MachineDot.PENDING,
        CellState.VIEWING to MachineDot.UP,
        CellState.HOLDING to MachineDot.UP,
        CellState.ELSEWHERE to MachineDot.WARN,
        CellState.ENDED to MachineDot.FAILED,
    )

private fun words(s: CellState): String =
    when (s) {
        CellState.CONNECTING -> copyText("machineState.word.connecting")
        CellState.VIEWING -> copyText("screensView.state.viewing")
        CellState.HOLDING -> copyText("screensView.state.holding")
        CellState.ELSEWHERE -> copyText("screensView.state.elsewhere")
        CellState.ENDED -> copyText("detail.value.notConnected")
    }

@Composable
fun ScreenCell(
    face: CellFace,
    bridge: RfbBridge,
    onTake: () -> Unit,
    onHandBack: () -> Unit,
    onGive: () -> Unit,
    onReconnect: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val tokens = LocalAppTokens.current
    Column(modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(face.row.screen, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    face.machine + copyText("kit.text.sep") + face.row.size,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
            if (face.mine) {
                SecondaryButton(onClick = onHandBack) { Text(copyText("speaker.tag.handback")) }
            } else {
                Button(
                    onClick = onTake,
                    enabled = face.takeOff == null,
                    modifier = Modifier.semantics { face.takeOff?.let { stateDescription = it } },
                ) { Text(copyText("screensView.cell.take")) }
            }
            Spacer(Modifier.width(8.dp))
            SecondaryButton(onClick = onGive) { Text(copyText("screensView.cell.give")) }
        }
        val ring = if (face.mine) Modifier.background(MaterialTheme.colorScheme.primary).padding(2.dp) else Modifier
        Box(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .then(ring)
                .background(tokens.bg2),
        ) {
            Picture(bridge, Modifier.fillMaxSize())
            face.ended?.let { said ->
                Column(
                    Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface.copy(alpha = COVER_ALPHA)).padding(24.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(said, color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.bodyMedium)
                    Spacer(Modifier.padding(top = tokens.spacing.sm))
                    SecondaryButton(onClick = onReconnect) { Text(copyText("screensView.cell.reconnect")) }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            StatusDot(DOT[face.state], words(face.state))
            Spacer(Modifier.width(8.dp))
            Text(words(face.state), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

private const val COVER_ALPHA = 0.85f

/** 页与 noVNC 住的那个假源（只从 assets 答，不开网）。 */
private const val ORIGIN = "https://ccm.screen"

/**
 * 画面：一个 WebView 载 `screens/view.html`，载好之后交它一个口、接上 [bridge]；拆掉 ⇒ 桥上每一块都算断了。
 * 渲染进程没了（低内存被杀）⇒ 不拉崩 App：桥上每一块断了（盖层给［重连］），换一个新的 WebView。
 */
@Composable
private fun Picture(
    bridge: RfbBridge,
    modifier: Modifier,
) {
    var round by remember { mutableIntStateOf(0) }
    key(round) {
        AndroidView(
            factory = { pictureView(it, bridge) { round++ } },
            onRelease = {
                bridge.detach()
                it.destroy()
            },
            modifier = modifier,
        )
    }
}

@SuppressLint("SetJavaScriptEnabled")
private fun pictureView(
    context: Context,
    bridge: RfbBridge,
    gone: () -> Unit,
): WebView =
    WebView(context).apply {
        setBackgroundColor(0)
        settings.javaScriptEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        webViewClient = AssetsOnly(context, bridge, gone)
        loadUrl("$ORIGIN/screens/view.html")
    }

/** 只从 assets 答 [ORIGIN] 底下的（页 · noVNC），别的一律 404；页载好 ⇒ 交口、接桥（一个 WebView 只交一回）。 */
private class AssetsOnly(
    private val context: Context,
    private val bridge: RfbBridge,
    private val gone: () -> Unit,
) : WebViewClient() {
    /** 口交过了（`onPageFinished` 同一次载入可能叫不止一回）。 */
    private var given = false

    override fun onRenderProcessGone(
        view: WebView,
        detail: RenderProcessGoneDetail,
    ): Boolean {
        bridge.detach()
        gone()
        return true
    }

    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse {
        val url = request.url
        val path = url.path?.removePrefix("/").orEmpty()
        if ("${url.scheme}://${url.host}" != ORIGIN || path.isEmpty()) return missing()
        return runCatching { WebResourceResponse(mime(path), "utf-8", context.assets.open(path)) }.getOrElse { missing() }
    }

    override fun onPageFinished(
        view: WebView,
        url: String,
    ) {
        if (given) return
        given = true
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.CREATE_WEB_MESSAGE_CHANNEL) ||
            !WebViewFeature.isFeatureSupported(WebViewFeature.POST_WEB_MESSAGE)
        ) {
            return bridge.detach()
        }
        val (mine, theirs) = WebViewCompat.createWebMessageChannel(view)
        val buffers = WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_ARRAY_BUFFER)
        mine.setWebMessageCallback(
            object : WebMessagePortCompat.WebMessageCallbackCompat() {
                override fun onMessage(
                    port: WebMessagePortCompat,
                    message: WebMessageCompat?,
                ) {
                    when (message?.type) {
                        WebMessageCompat.TYPE_STRING -> message.data?.let(bridge::fromPage)
                        WebMessageCompat.TYPE_ARRAY_BUFFER -> bridge.fromPage(message.arrayBuffer)
                    }
                }
            },
        )
        WebViewCompat.postWebMessage(view, WebMessageCompat(PORT_WORD, arrayOf(theirs)), Uri.parse(ORIGIN))
        bridge.attach(
            object : PagePort {
                override val buffers = buffers

                override fun text(s: String) = view.post { mine.postMessage(WebMessageCompat(s)) }.let {}

                override fun bytes(b: ByteArray) = view.post { mine.postMessage(WebMessageCompat(b)) }.let {}
            },
        )
    }

    private fun missing() = WebResourceResponse("text/plain", "utf-8", 404, "Not Found", emptyMap(), null)

    private fun mime(path: String): String =
        when (path.substringAfterLast('.')) {
            "html" -> "text/html"
            "js", "mjs" -> "text/javascript"
            "css" -> "text/css"
            else -> "application/octet-stream"
        }

    private companion object {
        /** 交口那一条消息的字（页照它认）。 */
        const val PORT_WORD = "ccm-port"
    }
}
