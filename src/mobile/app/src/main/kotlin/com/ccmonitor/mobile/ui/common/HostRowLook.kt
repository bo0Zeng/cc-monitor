package com.ccmonitor.mobile.ui.common

import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.MachineDot

/** 机器列表一行的点与第二层尾字（那台状态成品的 `word`；空 ⇒ 不写）。机器屏与设置里那一行都照它画。 */
data class HostRowLook(
    val dot: MachineDot?,
    val word: String?,
)

/**
 * 核心交的那一行 ⇒ 行首那颗点与尾字：点是成品的 `dot`（`copy_core::machine::dot`，桌面同一份），尾字是成品的 `word`；
 * 核心还没交过（这台没起常驻流）⇒ 不画。手机不照态另挑。
 */
internal fun hostRowLook(line: LinkLine?): HostRowLook {
    val m = line?.machine ?: return HostRowLook(null, null)
    return HostRowLook(m.dot, m.word.ifEmpty { null })
}
