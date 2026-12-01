// 生成的文件（tests/frontend/shell/dot_looks_export.rs 的 export_bindings_dot_looks 出的）。不要手改：改 `cmd_wire::dot_look` 那一张；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")

package com.ccmonitor.mobile.core.wire.gen

/** 点画成什么形：实心 · 环 · 虚线环 · 短横。 */
enum class DotForm { SOLID, RING, DASHED, DASH }

/** 色令牌：主题里同名的那一色。 */
enum class DotInk { SUCCESS, WARN, BGWORK, TEXT_2, TEXT_FAINT, ERROR }

/** 一颗点的样子。 */
data class DotLook(val form: DotForm, val ink: DotInk, val breathe: Boolean)

/** 状态点画成什么 —— 契约住 `cmd_wire::dot_look`。 */
object DotLooks {
    /** 会话那几颗。 */
    val SESSION: Map<SessionDot, DotLook> = mapOf(
        SessionDot.RUNNING to DotLook(DotForm.SOLID, DotInk.SUCCESS, true),
        SessionDot.ASKS to DotLook(DotForm.SOLID, DotInk.WARN, false),
        SessionDot.NEEDS_YOU to DotLook(DotForm.SOLID, DotInk.WARN, false),
        SessionDot.BACKGROUND to DotLook(DotForm.SOLID, DotInk.BGWORK, false),
        SessionDot.IDLE to DotLook(DotForm.SOLID, DotInk.TEXT_2, false),
        SessionDot.EXITED to DotLook(DotForm.RING, DotInk.TEXT_2, false),
        SessionDot.ENDED to DotLook(DotForm.RING, DotInk.TEXT_FAINT, false),
        SessionDot.GONE to DotLook(DotForm.DASH, DotInk.TEXT_FAINT, false),
        SessionDot.UNKNOWN to DotLook(DotForm.DASHED, DotInk.TEXT_2, false),
    )

    /** 机器那几档。 */
    val MACHINE: Map<MachineDot, DotLook> = mapOf(
        MachineDot.UP to DotLook(DotForm.SOLID, DotInk.SUCCESS, false),
        MachineDot.PENDING to DotLook(DotForm.DASHED, DotInk.TEXT_2, false),
        MachineDot.WARN to DotLook(DotForm.SOLID, DotInk.WARN, false),
        MachineDot.FAILED to DotLook(DotForm.SOLID, DotInk.ERROR, false),
        MachineDot.OFF to DotLook(DotForm.RING, DotInk.TEXT_2, false),
    )
}
