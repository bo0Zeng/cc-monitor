package com.ccmonitor.mobile.ui.common

import androidx.compose.ui.graphics.Color
import com.ccmonitor.mobile.core.ui.theme.AppTokens
import com.ccmonitor.mobile.core.ui.theme.ThemeTokens
import com.ccmonitor.mobile.core.wire.gen.DotForm
import com.ccmonitor.mobile.core.wire.gen.DotInk
import com.ccmonitor.mobile.core.wire.gen.DotLooks
import com.ccmonitor.mobile.core.wire.gen.MachineDot
import com.ccmonitor.mobile.ui.Faces
import org.junit.Assert.assertEquals
import org.junit.Test

/** 会话那颗点照那台给的脸画（`face.dot`），手机不另折：整份脸金样每一形落到哪一颗、画成什么照形色表（`DotLooks`，与桌面同一张）。 */
class StatusDotTest {
    @Test
    fun `整份脸金样每一形的点落到它那一颗：在的实心 · 退了结束了是环 · 说不清虚线环 · 记录已不在短横`() {
        val want =
            mapOf(
                "running" to DotForm.SOLID,
                "asks" to DotForm.SOLID,
                "needs-you" to DotForm.SOLID,
                "background" to DotForm.SOLID,
                "idle" to DotForm.SOLID,
                "exited" to DotForm.RING,
                "ended" to DotForm.RING,
                "unknown" to DotForm.DASHED,
                "gone" to DotForm.DASH,
            )

        @Suppress("UNCHECKED_CAST")
        val got = Faces.raw.keys.associate { k -> ((Faces.raw[k] as Map<String, Any?>)["dot"] as String) to DotLooks.SESSION.getValue(Faces.of(k).dot).form }
        assertEquals("线上那九颗点都在金样里、各落到它那一形", want, got)
    }

    @Test
    fun `机器五档各落到它那一形，都不呼吸`() {
        assertEquals(
            mapOf(
                MachineDot.UP to DotForm.SOLID,
                MachineDot.PENDING to DotForm.DASHED,
                MachineDot.WARN to DotForm.SOLID,
                MachineDot.FAILED to DotForm.SOLID,
                MachineDot.OFF to DotForm.RING,
            ),
            MachineDot.entries.associateWith { DotLooks.MACHINE.getValue(it).form },
        )
        assertEquals(emptyList<MachineDot>(), MachineDot.entries.filter { DotLooks.MACHINE.getValue(it).breathe })
    }

    @Test
    fun `色令牌逐个落到 core-ui 的那一色，text-2 与 error 照主题给的`() {
        val text2 = Color(0xFF010203)
        val error = Color(0xFF040506)
        assertEquals(
            mapOf(
                DotInk.SUCCESS to ThemeTokens.Success,
                DotInk.WARN to ThemeTokens.Warn,
                DotInk.BGWORK to ThemeTokens.Bgwork,
                DotInk.TEXT_2 to text2,
                DotInk.TEXT_FAINT to ThemeTokens.TextFaint,
                DotInk.ERROR to error,
            ),
            DotInk.entries.associateWith { inkColor(it, AppTokens(), text2, error) },
        )
    }
}
