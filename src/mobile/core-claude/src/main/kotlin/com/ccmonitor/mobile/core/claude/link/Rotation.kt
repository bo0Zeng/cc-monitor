package com.ccmonitor.mobile.core.claude.link

import com.ccmonitor.mobile.core.wire.gen.Commands
import com.ccmonitor.mobile.core.wire.gen.RotEdit
import com.ccmonitor.mobile.core.wire.gen.RotEditSetValue
import com.ccmonitor.mobile.core.wire.gen.RotJoin
import com.ccmonitor.mobile.core.wire.gen.RotTarget
import com.ccmonitor.mobile.core.wire.gen.RotationJoinReq
import com.ccmonitor.mobile.core.wire.gen.RotationPlanReq
import com.ccmonitor.mobile.core.wire.gen.RotationSettingsReq
import com.ccmonitor.mobile.core.wire.gen.RotationStrategyAddReq
import com.ccmonitor.mobile.core.wire.gen.RotationStrategyCopyReq
import com.ccmonitor.mobile.core.wire.gen.RotationStrategyDeleteReq
import com.ccmonitor.mobile.core.wire.gen.RotationStrategyRenameReq
import com.ccmonitor.mobile.core.wire.gen.RotationStrategyRewriteReq
import com.ccmonitor.mobile.core.wire.gen.RotationStrategyTzReq
import com.ccmonitor.mobile.core.wire.gen.RotationTempReq
import com.ccmonitor.mobile.core.wire.gen.RotationUseNowReq
import com.ccmonitor.mobile.core.wire.gen.RotationViewReply
import com.ccmonitor.mobile.core.wire.gen.RotationViewReq

/*
 * 轮换（第五版）那几条命令（`src/shared/ccm/accounts.md` 各节，桌面 `rot-mount.ts` 同一套）：手机只拼入参、解成品。
 * 判（能不能用 · 跳不跳 · 先后 · 停到几点）· 算时刻 · 写句子全在那台；这里一条判定都没有。
 */

/** 看的是哪一处：一个会话 · 一份策略（设置页：照文件此刻的）· 这台一家的池子。 */
sealed interface RotWhere {
    data class Session(
        val sid: String,
    ) : RotWhere

    data class Strategy(
        val id: String,
    ) : RotWhere

    /** 这台缺省那一家的池子（设置页那张池子卡；家由那台定，手机不写）。 */
    data object Pool : RotWhere

    /** 线上 `RotTarget`（`rotation-view` 的 `target`）。 */
    fun wire(): RotTarget =
        when (this) {
            is Session -> RotTarget.Sid(sid)
            is Strategy -> RotTarget.Strategy(id)
            Pool -> RotTarget.Pool(null)
        }
}

object Rotation {
    const val VIEW = Commands.RotationView.NAME
    const val STRATEGIES = Commands.RotationStrategies.NAME
    const val SETTINGS = Commands.RotationSettings.NAME
    const val PLAN = Commands.RotationPlan.NAME
    const val JOIN = Commands.RotationJoin.NAME
    const val TEMP = Commands.RotationTemp.NAME
    const val USE_NOW = Commands.RotationUseNow.NAME
    const val ADD = Commands.RotationStrategyAdd.NAME
    const val COPY = Commands.RotationStrategyCopy.NAME
    const val RENAME = Commands.RotationStrategyRename.NAME
    const val DELETE = Commands.RotationStrategyDelete.NAME
    const val TZ = Commands.RotationStrategyTz.NAME
    const val REWRITE = Commands.RotationStrategyRewrite.NAME

    /** 会话那一形不画推演 ⇒ 不带 [hours]；设置页那一形推 [hours] 小时。 */
    fun view(
        where: RotWhere,
        hours: Int,
    ): Map<String, Any?> = Commands.RotationView.args(RotationViewReq(target = where.wire(), hours = hours.takeIf { where is RotWhere.Strategy }))

    fun ofView(data: Any?): RotationViewReply? = Commands.RotationView.reply(data)

    /**
     * 设置页改一格：一个意图（生成的 [RotEdit]）＋ 读到的那一版；那台当场存成新版。
     * 形参暂收 `Any`（界面 `RotationBoard.edit` 还是 `Any`），不是 [RotEdit] 即抛；那一处收窄时这里一起收窄。
     */
    fun settings(
        strategy: String,
        edit: Any,
        ifRev: String,
    ): Map<String, Any?> {
        require(edit is RotEdit) { "rotation-settings 的意图只收生成的 RotEdit：$edit" }
        return Commands.RotationSettings.args(RotationSettingsReq(strategy = strategy, edit = edit, ifRev = ifRev))
    }

    /** 「设一格」：值是那一格声明的任意型（线上 `Raw`），照原样写；[row] ＝ 号列表第几行（缺 ⇒ 总体那一格）。 */
    fun set(
        key: String,
        row: Int?,
        v: Any?,
    ): RotEdit = RotEdit.Set(RotEditSetValue(key = key, row = row?.toLong(), v = Json.raw(v)))

    /** 这台用哪一份（`null` ＝ 不轮换；同一份再设 ＝ 载入新版）。 */
    fun plan(strategy: String?): Map<String, Any?> = Commands.RotationPlan.args(RotationPlanReq(strategy))

    /** 这条会话进哪个池子（会话那一块的「轮换」那一格；`null` ＝ 不轮换）。 */
    fun join(
        sid: String,
        pool: RotJoin?,
    ): Map<String, Any?> = Commands.RotationJoin.args(RotationJoinReq(sid = sid, pool = pool))

    /** 会话顺序里把 [account] 那一行拖到第 [to] 格（第一格 ⇒ 现在用它；拖完那一串由那台认）。 */
    fun move(
        sid: String,
        account: String,
        to: Int,
    ): Map<String, Any?> = temp(sid, mapOf("move" to mapOf("account" to account, "to" to to)))

    fun clearTemp(sid: String): Map<String, Any?> = temp(sid, "clear")

    /** 这个会话先不用（[off]）/ 再用 [account]。 */
    fun off(
        sid: String,
        account: String,
        off: Boolean,
    ): Map<String, Any?> = temp(sid, mapOf("off" to mapOf("account" to account, "off" to off)))

    /** `rotation-temp`：`op` 那一格生成的是 `Raw`（单元形与对象形并存的那一种枚举），照线上那一形写。 */
    private fun temp(
        sid: String,
        op: Any,
    ): Map<String, Any?> = Commands.RotationTemp.args(RotationTempReq(sid = sid, op = Json.raw(op)))

    fun useNow(
        sid: String,
        account: String,
    ): Map<String, Any?> = Commands.RotationUseNow.args(RotationUseNowReq(sid = sid, account = account))

    /** 从文件添加（[source] ＝ 那份原文）；[source] 缺 ⇒ 新建（照编辑器那一份）。 */
    fun add(
        source: String?,
        name: String,
    ): Map<String, Any?> = Commands.RotationStrategyAdd.args(RotationStrategyAddReq(source = source, name = name))

    /** 加 · 复制 · 改名回的那一份的名字（三条回包同一形）。 */
    fun ofId(data: Any?): String? = Commands.RotationStrategyAdd.reply(data)?.id

    fun copy(
        id: String,
        name: String,
    ): Map<String, Any?> = Commands.RotationStrategyCopy.args(RotationStrategyCopyReq(id = id, name = name))

    fun rename(
        id: String,
        name: String,
        ifRev: String,
    ): Map<String, Any?> = Commands.RotationStrategyRename.args(RotationStrategyRenameReq(id = id, name = name, ifRev = ifRev))

    fun delete(id: String): Map<String, Any?> = Commands.RotationStrategyDelete.args(RotationStrategyDeleteReq(id))

    fun tz(
        id: String,
        tz: String,
        ifRev: String,
    ): Map<String, Any?> = Commands.RotationStrategyTz.args(RotationStrategyTzReq(id = id, tz = tz, ifRev = ifRev))

    /** 照编辑器此刻那一份重写（设置值 · 时区那台原样留）。 */
    fun rewrite(
        id: String,
        ifRev: String,
    ): Map<String, Any?> = Commands.RotationStrategyRewrite.args(RotationStrategyRewriteReq(id = id, ifRev = ifRev))
}
