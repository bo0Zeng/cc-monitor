// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")

package com.ccmonitor.mobile.core.wire.gen

/** 登记处编进来的插件：线上名 · 档，次序照登记处（`generated/Plugins.ts`）。 */
enum class Plugin(val wire: String, val tier: Tier) {
    SESSIONS("sessions", Tier.CORE),
    ACCOUNTS("accounts", Tier.CORE),
    FILES("files", Tier.CORE),
    MACHINES("machines", Tier.CORE),
    BUS("bus", Tier.CORE),
    SCREENS("screens", Tier.CORE),
    PLAN("plan", Tier.OPTIONAL),
    ASSETS("assets", Tier.OPTIONAL),
    TRANSLATE("translate", Tier.OPTIONAL),
}

/** 标了可选（按台开关）的插件：手机入口带的插件名只许是它。 */
enum class OptionalPlugin(val wire: String) {
    PLAN("plan"),
    ASSETS("assets"),
    TRANSLATE("translate"),
}
