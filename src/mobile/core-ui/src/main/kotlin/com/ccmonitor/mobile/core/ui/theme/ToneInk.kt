@file:Suppress("MatchingDeclarationName") // 语气配色一处：三档 ToneLevel 与归档 · 取色的两支放一份

package com.ccmonitor.mobile.core.ui.theme

import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import com.ccmonitor.mobile.core.wire.gen.Tone

/** 那台给的语气在屏上落的三档：出错 · 琥珀 · 平。 */
enum class ToneLevel { FAIL, WARN, PLAIN }

/**
 * 语气归档只在这一处：出错 ＝ `fail`；琥珀 ＝ `warn` · `need`；其余与没给 ＝ 平。各屏照语气上色都经它，不各写一份 `when`。
 */
fun Tone?.level(): ToneLevel =
    when (this) {
        Tone.FAIL -> ToneLevel.FAIL
        Tone.WARN, Tone.NEED -> ToneLevel.WARN
        Tone.PLAIN, Tone.NOW, Tone.BUSY, Tone.OFFLINE, null -> ToneLevel.PLAIN
    }

/** 照档取字色：出错 `errorText` · 琥珀 `warn` · 平 ＝ 调用方给的那一色。不在组合里（拼带样式的字）用这一支。 */
fun Tone?.ink(
    tokens: AppTokens,
    plain: Color,
): Color =
    when (level()) {
        ToneLevel.FAIL -> tokens.errorText
        ToneLevel.WARN -> tokens.warn
        ToneLevel.PLAIN -> plain
    }

/** 组合里取字色：令牌照当前主题。 */
@Composable
fun Tone?.ink(plain: Color): Color = ink(LocalAppTokens.current, plain)
