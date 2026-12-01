package com.ccmonitor.mobile.ui.common

import android.provider.Settings
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.ui.theme.AppTokens
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.ThemeTokens
import com.ccmonitor.mobile.core.wire.gen.DotForm
import com.ccmonitor.mobile.core.wire.gen.DotInk
import com.ccmonitor.mobile.core.wire.gen.DotLook
import com.ccmonitor.mobile.core.wire.gen.DotLooks
import com.ccmonitor.mobile.core.wire.gen.MachineDot
import com.ccmonitor.mobile.core.wire.gen.SessionDot

/** 环线宽（同桌面 1.5px）。 */
private val RING = 1.5.dp

/** 呼吸到最淡时的不透明度（同桌面 `@keyframes breathe`）。 */
private const val BREATHE_LOW = 0.6f

/**
 * 一颗会话状态点（与桌面 `kit/status-dot` 同一套）：8 dp、固定一列宽，状态变了不挤字。颜色 ＝ 在干什么，形状 ＝ 进程还在不在；
 * 每一颗画成什么只照 [DotLooks]（契约 `cmd_wire::dot_look` 生成），这里不逐档写。
 * [label] 是读屏念的那一句（人话状态）；系统关了动画 ⇒ 不呼吸、常亮。
 */
@Composable
fun StatusDot(
    dot: SessionDot,
    label: String,
    modifier: Modifier = Modifier,
) {
    Dot(DotLooks.SESSION.getValue(dot), label, modifier)
}

/**
 * 机器那一颗点：画哪一档是那台成品的 `dot`（`copy_core::machine::dot` 定，桌面同一份），样子照 [DotLooks]。
 * [dot] 为 `null`（核心还没交过那一行）⇒ 只占位不画。
 */
@Composable
fun StatusDot(
    dot: MachineDot?,
    label: String?,
    modifier: Modifier = Modifier,
) {
    Dot(dot?.let(DotLooks.MACHINE::getValue), label, modifier)
}

@Composable
private fun Dot(
    look: DotLook?,
    label: String?,
    modifier: Modifier,
) {
    val sem = if (label == null || look == null) Modifier.clearAndSetSemantics {} else Modifier.clearAndSetSemantics { contentDescription = label }
    val alpha = if (look?.breathe == true) breathe() else 1f
    val color = look?.let { inkColor(it.ink, LocalAppTokens.current, MaterialTheme.colorScheme.onSurfaceVariant, MaterialTheme.colorScheme.error) }
    Canvas(modifier.size(LocalAppTokens.current.dotSize).then(sem)) { if (look != null && color != null) drawFace(look.form, color, alpha) }
}

/** 色令牌 ⇒ 颜色：只取 core-ui 的令牌（`text-2` · `error` 两色照主题的 [text2] · [error]），不另定颜色。 */
internal fun inkColor(
    ink: DotInk,
    tokens: AppTokens,
    text2: Color,
    error: Color,
): Color =
    when (ink) {
        DotInk.SUCCESS -> tokens.success
        DotInk.WARN -> tokens.warn
        DotInk.BGWORK -> tokens.bgwork
        DotInk.TEXT_2 -> text2
        DotInk.TEXT_FAINT -> tokens.textFaint
        DotInk.ERROR -> error
    }

private fun DrawScope.drawFace(
    form: DotForm,
    color: Color,
    alpha: Float,
) {
    val r = size.minDimension / 2
    val w = RING.toPx()
    when (form) {
        DotForm.SOLID -> drawCircle(color, r, alpha = alpha)
        DotForm.RING -> drawCircle(color, r - w / 2, style = Stroke(w))
        DotForm.DASHED -> drawCircle(color, r - w / 2, style = Stroke(w, pathEffect = PathEffect.dashPathEffect(floatArrayOf(w * DASH_ON, w * DASH_OFF))))
        DotForm.DASH -> drawRoundRect(color, topLeft = Offset(0f, (size.height - w) / 2), size = Size(size.width, w), cornerRadius = CornerRadius(w / 2))
    }
}

/** 虚线环一段实 · 一段空（环线宽的倍数）。 */
private const val DASH_ON = 1.4f
private const val DASH_OFF = 1.2f

/** 运行中那颗点的呼吸（`--dur-breathe` 一来一回）；系统「移除动画」开着 ⇒ 常亮。 */
@Composable
private fun breathe(): Float {
    val context = LocalContext.current
    val still = remember(context) { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
    if (still) return 1f
    val t = rememberInfiniteTransition(label = "breathe")
    return t
        .animateFloat(1f, BREATHE_LOW, infiniteRepeatable(tween(ThemeTokens.DurBreathe / 2), RepeatMode.Reverse), label = "breathe")
        .value
}
