package com.ccmonitor.mobile.link

import com.ccmonitor.mobile.core.claude.link.CoreLink
import com.ccmonitor.mobile.core.claude.link.Reply
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.wire.gen.Failed

/**
 * 屏上那一句 ＋ 复制详情。核心写好的失败（[Failed]）原样：`said` 上屏、`detail` 进详情；
 * 常驻流走不通 · 通着但那台后端旧了，那一句也是核心写好的（那台状态成品的 `said`，桌面同一套字），手机不另判、不另写。
 */
data class Problem(
    val text: String,
    val detail: String,
    /** 不知道那台做没做（[Reply.unsure]）：写口只摆 [text]、不拼「X 失败」，照那台重读。 */
    val unsure: Boolean = false,
)

private fun core(f: Failed) = Problem(f.said, f.detail)

/**
 * 一问一答没答成 ⇒ 那一句；答成了 ⇒ `null`。[command] 是问的那条命令（解不出时进详情）。
 * 期限到 · 撤了 · 写出去之后断了：核心照通道那一份写好的那一句与详情原样（桌面同一句），手机不另取字，带 [Problem.unsure]。
 * [offline] 是那条链上的离线那一句（[CoreLink.offline]，恒有）：断着就照摆它。
 */
fun Reply.problem(
    machine: String,
    command: String,
    offline: String,
): Problem? =
    when (this) {
        is Reply.Ok -> null
        is Reply.Failed -> core(failure)
        is Reply.TimedOut -> Problem(said, detail, unsure)
        is Reply.Cancelled -> Problem(said, detail, unsure)
        is Reply.Unsure -> Problem(said, detail, unsure)
        Reply.LinkDown -> Problem(offline, "")
        is Reply.Unreadable -> unreadableReply(machine, command, raw)
    }

/**
 * 回包解不出（帧上缺格 · 成品形状对不上，同一个说法）。握手过了 hello，那头就是 cc-monitor 后端，
 * 所以说「读取那台后端回复失败 · 内容无法解析」，不说「不是 cc-monitor 后端」；详情带命令名与原文（出［复制详情］，桌面同样带认不出的那一处）。
 * 手机取这一句只这一个口（界面那一侧是 `chan-caller.ts::unreadableSaid`，同一把键）。
 */
fun unreadableReply(
    machine: String,
    command: String,
    raw: String,
): Problem = Problem(copyText("peerVersion.said.unreadable", "machine" to machine), "command: $command\nreply: $raw")

/** 一问一答没成时带着的那一句（[message] 就是上屏那一句）。 */
class Said(
    said: String,
) : Exception(said)

/**
 * 问 [command]、要成品：答成了且解得出 ⇒ 成品；解不出 ⇒ [unreadableReply] 那一句；没答成 ⇒ [problem] 那一句（断着照 [CoreLink.offline]）。
 * 失败一律是 [Said]，message 是上屏那一句。[machine] 是这台在手机上的名字。
 */
suspend fun <T> CoreLink.ask(
    machine: String,
    command: String,
    args: Map<String, Any?>,
    decode: (Any?) -> T?,
): Result<T> =
    when (val r = call(command, args)) {
        is Reply.Ok -> decode(r.data)?.let { Result.success(it) } ?: Result.failure(Said(unreadableReply(machine, command, r.data.toString()).text))
        else -> Result.failure(Said(r.problem(machine, command, offline.value)?.text.orEmpty()))
    }
