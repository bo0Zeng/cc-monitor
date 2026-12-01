package com.ccmonitor.mobile.ui.theme

import com.ccmonitor.mobile.core.ui.theme.ThemeTokens
import org.junit.Assert.assertEquals
import org.junit.Test

/** 终端配色：16 色逐个对上 ANSI 那一位的 `--term-*` 令牌（0–7 普通、8–15 高亮）；底 · 字 · 光标 · 选区各取那一个令牌。 */
class TerminalPaletteTest {
    @Test
    fun `ANSI 每一位对上它那个令牌`() {
        val want =
            listOf(
                "black" to ThemeTokens.TermBlack,
                "red" to ThemeTokens.TermRed,
                "green" to ThemeTokens.TermGreen,
                "yellow" to ThemeTokens.TermYellow,
                "blue" to ThemeTokens.TermBlue,
                "magenta" to ThemeTokens.TermMagenta,
                "cyan" to ThemeTokens.TermCyan,
                "white" to ThemeTokens.TermWhite,
                "bright-black" to ThemeTokens.TermBrightBlack,
                "bright-red" to ThemeTokens.TermBrightRed,
                "bright-green" to ThemeTokens.TermBrightGreen,
                "bright-yellow" to ThemeTokens.TermBrightYellow,
                "bright-blue" to ThemeTokens.TermBrightBlue,
                "bright-magenta" to ThemeTokens.TermBrightMagenta,
                "bright-cyan" to ThemeTokens.TermBrightCyan,
                "bright-white" to ThemeTokens.TermBrightWhite,
            )
        assertEquals(16, AppTerminalPalette.ansi.size)
        want.forEachIndexed { i, (name, color) -> assertEquals("ANSI $i 是 --term-$name", color, AppTerminalPalette.ansi[i]) }
    }

    @Test
    fun `底 · 字 · 光标 · 选区各取那一个令牌`() {
        assertEquals(ThemeTokens.TermBg, AppTerminalPalette.background)
        assertEquals(ThemeTokens.TermFg, AppTerminalPalette.foreground)
        assertEquals(ThemeTokens.Accent, AppTerminalPalette.cursor)
        assertEquals(ThemeTokens.SelectedBg, AppTerminalPalette.selection)
    }
}
