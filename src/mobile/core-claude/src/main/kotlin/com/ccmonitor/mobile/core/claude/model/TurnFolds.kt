package com.ccmonitor.mobile.core.claude.model

import com.ccmonitor.mobile.core.wire.gen.FoldSegment
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.core.wire.gen.TurnPart
import com.ccmonitor.mobile.core.wire.gen.TurnRow

/** 流里的一项：一张卡，或一段过程的那一行，或一段主线外的框头。 */
sealed interface StreamItem {
    val key: String

    data class Card(
        val unit: RenderUnit,
        /** 它在哪一段过程里（那一段的 `after`；点开了才画出来）；露着的 ⇒ `null`。 */
        val fold: String? = null,
        /** 它在哪一段主线外的框里（那一段的段首条 id；点开了才画出来）；主线上的 ⇒ `null`。 */
        val branch: String? = null,
    ) : StreamItem {
        override val key: String get() = unit.key
    }

    /** 一段主线外的框头（[BranchFolds]）：[run] ＝ 段首条 id（开合认它）· [said] 后端写好的那一句 · [first] 框里第一张卡的 key（一段被断成几个框时各自的身份）。 */
    data class Branch(
        val run: String,
        val said: String,
        val open: Boolean,
        val first: String,
    ) : StreamItem {
        override val key: String get() = "branch#$first"
    }

    /** 一段过程（[open] ＝ 这一段点开了：段里的卡接在它后面）。 */
    data class Process(
        val fold: FoldSegment,
        val open: Boolean,
    ) : StreamItem {
        override val key: String get() = "proc#${fold.after}"
    }
}

/**
 * 过程照后端 `history-turns` 的分段折（大折叠，同桌面 `turn-fold.ts` 的查表）：哪张卡归哪段照每段的 `ids` 查（后端划段那一处写好的
 * 成员；不在任何一段的卡露着，主线外的记录不在任何一段里），过程行插在那一段 `after` 那一条的卡后面；`after` 不在流里（只拉了后半截）
 * ⇒ 插在那一段头一张在流里的卡前面；一张都不在 ⇒ 不画。没有记录 id 的单元（本机还没进记录的那一句）夹在同一段的两张卡之间 ⇒
 * 跟着那一段，否则露着。哪几条露着、怎么分段、行上的字全是后端给的，手机不按卡型判、不自己划段。
 * 开合是「在看什么」：按 `after` 记在调用方，这里只照它排（[open] 里有 ⇒ 段里的卡接在过程行后面）。
 */
object TurnFolds {
    fun fold(
        units: List<RenderUnit>,
        turns: List<TurnRow>,
        open: Set<String>,
    ): List<StreamItem> {
        val folds = turns.flatMap { it.folds }
        if (folds.isEmpty()) return units.map { StreamItem.Card(it) }
        val byMember = HashMap<String, FoldSegment>()
        for (f in folds) for (id in f.ids) byMember[id] = f
        val byAfter = folds.associateBy { it.after }
        val of = owners(units, byMember)
        val present = units.mapNotNullTo(HashSet()) { it.sourceUuid }
        val out = ArrayList<StreamItem>(units.size + folds.size)
        val drawn = HashSet<String>()
        for (i in units.indices) {
            val u = units[i]
            val seg = of[i]
            // `after` 不在流里：那一段的行插在它头一张卡前面。
            if (seg != null && seg.after !in present && drawn.add(seg.after)) out += StreamItem.Process(seg, seg.after in open)
            if (seg == null || seg.after in open) out += StreamItem.Card(u, seg?.after)
            // 这一条的最后一张卡之后：它是某一段的 `after` ⇒ 插那一行。
            val id = u.sourceUuid
            val next = id?.let(byAfter::get)?.takeIf { i == units.lastIndex || units[i + 1].sourceUuid != id }
            if (next != null && drawn.add(next.after)) out += StreamItem.Process(next, next.after in open)
        }
        return out
    }

    /** 每个单元归哪一段（查 `ids`）；没有记录 id 的跟着前后两张同一段的卡，否则露着。 */
    private fun owners(
        units: List<RenderUnit>,
        byMember: Map<String, FoldSegment>,
    ): Array<FoldSegment?> {
        val of = arrayOfNulls<FoldSegment>(units.size)
        var prev: FoldSegment? = null
        var pending = -1
        for (i in units.indices) {
            val id = units[i].sourceUuid
            if (id == null) {
                if (pending < 0) pending = i
                continue
            }
            val seg = byMember[id]
            if (pending >= 0 && seg != null && seg === prev) {
                for (j in pending until i) of[j] = seg
            }
            pending = -1
            of[i] = seg
            prev = seg
        }
        return of
    }

    /** 卡 [key] 收在哪一段过程里（那一段的 `after`）；露着 · 不在 ⇒ `null`。跳到一条之前先展开它（记成手动开）。 */
    fun owner(
        units: List<RenderUnit>,
        turns: List<TurnRow>,
        key: String,
    ): String? {
        val all = turns.flatMapTo(HashSet()) { t -> t.folds.map { it.after } }
        return fold(units, turns, all).firstNotNullOfOrNull { (it as? StreamItem.Card)?.takeIf { c -> c.unit.key == key }?.fold }
    }

    /** 过程行的两行：第一行 plain 那几截（过程 · 计数），第二行 now · need · fail 那几截（行首；右端那一截另画）。分行只看语气。 */
    fun lines(fold: FoldSegment): Pair<List<TurnPart>, List<TurnPart>> = fold.parts.partition { it.tone == Tone.PLAIN }
}
