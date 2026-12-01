package com.ccmonitor.mobile.core.copy

import com.ccmonitor.mobile.core.rs.Core

/**
 * 会走的钟：核心写好的 `{text, from, to?}` 钟按此刻填 `{dur}`，填法是核心那一份（`copy_core::clock`，经 [Core.clock]；
 * clock 段对金样 `tests/__fixtures__/short-duration.golden.json`）。出口只用 [clock]，自己不格式化后端的数。
 */
object DurationFormat {
    /** 毫秒 ⇒ `<1s` · `45s` · `12m` · `1h4m` · `3d`（`copy_core::short_duration`）。 */
    internal fun short(ms: Long): String = Core.shortDuration(ms)

    /** 会走的钟：[text] 里的 `{dur}` 按（[to] 或此刻 [now]）− [from] 填；[from] 比此刻还晚 ⇒ 按 0。 */
    fun clock(
        text: String,
        from: Long,
        to: Long?,
        now: Long,
    ): String = Core.clock(text, from, to, now)
}
