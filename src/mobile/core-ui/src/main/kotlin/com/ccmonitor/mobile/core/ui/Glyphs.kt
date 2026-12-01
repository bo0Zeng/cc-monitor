package com.ccmonitor.mobile.core.ui

/**
 * 当图标用的字形只登这一份：键帽的名字 · 返回与上一级那颗 · 勾 · 面包屑收起那一格都引它，各屏不另写。
 *
 * 这里只许登字形（单个、不是字母数字的字符）；给人看的句子 · 分隔 · 引号住文案表。`HardcodedSeparatorTest` 判两样：
 * 别处的字面就是这里登的一个字形 ⇒ 红；这里混进一句话 ⇒ 红。
 */
object Glyphs {
    const val UP = "↑"
    const val DOWN = "↓"
    const val LEFT = "←"
    const val RIGHT = "→"

    /** 返回那颗就是左箭头。 */
    const val BACK = LEFT

    /** 换一组键（键帽上那颗互换）。 */
    const val SWAP = "⇌"
    const val ENTER = "⏎"
    const val BACKSPACE = "⌫"

    /** 全角加（键帽名里当图标用；半角 `+` 是按键本身，不在这里）。 */
    const val PLUS = "＋"
    const val CHECK = "✓"

    /** 收起的那几段（面包屑最前那一格）。 */
    const val ELLIPSIS = "…"
}
