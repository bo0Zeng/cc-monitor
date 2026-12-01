// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedSessionsKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

sealed interface AccountAsk {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Follow : AccountAsk {
        override val kind: String get() = "follow"
    }
    data object Base : AccountAsk {
        override val kind: String get() = "base"
    }
    @Suppress("UNCHECKED_CAST")
    data class Named(
        val name: String,
    ) : AccountAsk, Ordered {
        override val kind: String get() = "named"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<AccountAsk> =
            tagged<AccountAsk>(
                "kind",
                listOf(
                Variant("follow", AccountAsk.Follow::class.java, obj(
                        listOf(
                        Field("kind", { tag("follow") }, optional = false, nullable = false),
                        ),
                        { AccountAsk.Follow },
                        { arrayOf("follow") },
                    )),
                Variant("base", AccountAsk.Base::class.java, obj(
                        listOf(
                        Field("kind", { tag("base") }, optional = false, nullable = false),
                        ),
                        { AccountAsk.Base },
                        { arrayOf("base") },
                    )),
                Variant("named", AccountAsk.Named::class.java, obj(
                        listOf(
                        Field("kind", { tag("named") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> AccountAsk.Named(a[1] as String) },
                        { v -> arrayOf("named", v.name) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountUnavailable(
    val requested: String,
    val pinned: Boolean,
    val listKnown: Boolean,
    val alternative: String?,
    val login: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountUnavailable> = obj(
            listOf(
            Field("requested", { Str }, optional = false, nullable = false),
            Field("pinned", { Bool }, optional = false, nullable = false),
            Field("listKnown", { Bool }, optional = false, nullable = false),
            Field("alternative", { opt(Str) }, optional = false, nullable = true),
            Field("login", { Bool }, optional = false, nullable = false),
            ),
            { a -> AccountUnavailable(a[0] as String, a[1] as Boolean, a[2] as Boolean, a[3] as String?, a[4] as Boolean) },
            { v -> arrayOf(v.requested, v.pinned, v.listKnown, v.alternative, v.login) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AckReq(
    val ticket: String,
    val seq: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AckReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            ),
            { a -> AckReq(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.ticket, v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AgentFacts(
    val kind: String,
    val text: String,
    val models: List<AgentPick>,
    val modelDefault: AgentPick?,
    val modelNote: String?,
    val permissionModes: List<AgentPick>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AgentFacts> = obj(
            listOf(
            Field("kind", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("models", { arr(AgentPick.ADAPTER) }, optional = false, nullable = false),
            Field("modelDefault", { opt(AgentPick.ADAPTER) }, optional = false, nullable = true),
            Field("modelNote", { opt(Str) }, optional = false, nullable = true),
            Field("permissionModes", { arr(AgentPick.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AgentFacts(a[0] as String, a[1] as String, a[2] as List<AgentPick>, a[3] as AgentPick?, a[4] as String?, a[5] as List<AgentPick>) },
            { v -> arrayOf(v.kind, v.text, v.models, v.modelDefault, v.modelNote, v.permissionModes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AgentPick(
    val value: String,
    val text: String,
    val efforts: List<AgentPick>? = null,
    val defaultEffort: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AgentPick> = obj(
            listOf(
            Field("value", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("efforts", { opt(arr(AgentPick.ADAPTER)) }, optional = true, nullable = true),
            Field("defaultEffort", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AgentPick(a[0] as String, a[1] as String, a[2] as List<AgentPick>?, a[3] as String?) },
            { v -> arrayOf(v.value, v.text, v.efforts, v.defaultEffort) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasBlockState(
    val present: Boolean,
    val conflictingFunctions: List<AliasNameClash>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasBlockState> = obj(
            listOf(
            Field("present", { Bool }, optional = false, nullable = false),
            Field("conflictingFunctions", { arr(AliasNameClash.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AliasBlockState(a[0] as Boolean, a[1] as List<AliasNameClash>) },
            { v -> arrayOf(v.present, v.conflictingFunctions) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasClash(
    val title: String,
    val copyLines: String,
    val useListHint: String,
    val renameHint: String,
    val rename: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasClash> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("copyLines", { Str }, optional = false, nullable = false),
            Field("useListHint", { Str }, optional = false, nullable = false),
            Field("renameHint", { Str }, optional = false, nullable = false),
            Field("rename", { Str }, optional = false, nullable = false),
            ),
            { a -> AliasClash(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.title, v.copyLines, v.useListHint, v.renameHint, v.rename) },
        )
    }
}

enum class AliasDot(val wire: String) {
    OK("ok"),
    WARN("warn"),
    OFF("off"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AliasDot> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasListing(
    val shell: ShellKind,
    val rcCandidates: List<AliasStartupFile>,
    val otherRc: String?,
    val status: AliasStatus,
    val clash: AliasClash?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasListing> = obj(
            listOf(
            Field("shell", { ShellKind.ADAPTER }, optional = false, nullable = false),
            Field("rcCandidates", { arr(AliasStartupFile.ADAPTER) }, optional = false, nullable = false),
            Field("otherRc", { opt(Str) }, optional = false, nullable = true),
            Field("status", { AliasStatus.ADAPTER }, optional = false, nullable = false),
            Field("clash", { opt(AliasClash.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> AliasListing(a[0] as ShellKind, a[1] as List<AliasStartupFile>, a[2] as String?, a[3] as AliasStatus, a[4] as AliasClash?) },
            { v -> arrayOf(v.shell, v.rcCandidates, v.otherRc, v.status, v.clash) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasNameClash(
    val name: String,
    val line: Long,
    val wins: AliasWins,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasNameClash> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("line", { Lng }, optional = false, nullable = false),
            Field("wins", { AliasWins.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> AliasNameClash(a[0] as String, a[1] as Long, a[2] as AliasWins) },
            { v -> arrayOf(v.name, v.line, v.wins) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasStartupFile(
    val path: String,
    val shown: String,
    val sourced: Boolean,
    val exists: Boolean,
    val block: AliasBlockState,
    val unreadable: String?,
    val policy: PsExecPolicy?,
    val blockLines: Long,
    val onSaid: String,
    val afterInstall: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasStartupFile> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("shown", { Str }, optional = false, nullable = false),
            Field("sourced", { Bool }, optional = false, nullable = false),
            Field("exists", { Bool }, optional = false, nullable = false),
            Field("block", { AliasBlockState.ADAPTER }, optional = false, nullable = false),
            Field("unreadable", { opt(Str) }, optional = false, nullable = true),
            Field("policy", { opt(PsExecPolicy.ADAPTER) }, optional = false, nullable = true),
            Field("blockLines", { Lng }, optional = false, nullable = false),
            Field("onSaid", { Str }, optional = false, nullable = false),
            Field("afterInstall", { Str }, optional = false, nullable = false),
            ),
            { a -> AliasStartupFile(a[0] as String, a[1] as String, a[2] as Boolean, a[3] as Boolean, a[4] as AliasBlockState, a[5] as String?, a[6] as PsExecPolicy?, a[7] as Long, a[8] as String, a[9] as String) },
            { v -> arrayOf(v.path, v.shown, v.sourced, v.exists, v.block, v.unreadable, v.policy, v.blockLines, v.onSaid, v.afterInstall) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasStatus(
    val dot: AliasDot,
    val tail: String,
    val off: String,
    val installHint: String,
    val uninstallSub: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasStatus> = obj(
            listOf(
            Field("dot", { AliasDot.ADAPTER }, optional = false, nullable = false),
            Field("tail", { Str }, optional = false, nullable = false),
            Field("off", { Str }, optional = false, nullable = false),
            Field("installHint", { Str }, optional = false, nullable = false),
            Field("uninstallSub", { Str }, optional = false, nullable = false),
            ),
            { a -> AliasStatus(a[0] as AliasDot, a[1] as String, a[2] as String, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.dot, v.tail, v.off, v.installHint, v.uninstallSub) },
        )
    }
}

enum class AliasWins(val wire: String) {
    YOURS("yours"),
    LIST("list"),
    UNCLEAR("unclear"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AliasWins> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AliasesReadReq(
    val rcPath: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AliasesReadReq> = obj(
            listOf(
            Field("rcPath", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AliasesReadReq(a[0] as String?) },
            { v -> arrayOf(v.rcPath) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AnnotateReq(
    val sid: String,
    val patch: Patch,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AnnotateReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("patch", { Patch.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> AnnotateReq(a[0] as String, a[1] as Patch) },
            { v -> arrayOf(v.sid, v.patch) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Annotated(
    val entry: Entry,
    val prevTitle: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Annotated> = obj(
            listOf(
            Field("entry", { Entry.ADAPTER }, optional = false, nullable = false),
            Field("prev_title", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> Annotated(a[0] as Entry, a[1] as String?) },
            { v -> arrayOf(v.entry, v.prevTitle) },
        )
    }
}

sealed interface Answer {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Approved : Answer {
        override val kind: String get() = "approved"
    }
    @Suppress("UNCHECKED_CAST")
    data class Picked(
        val options: List<String>,
    ) : Answer, Ordered {
        override val kind: String get() = "picked"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<Answer> =
            tagged<Answer>(
                "kind",
                listOf(
                Variant("approved", Answer.Approved::class.java, obj(
                        listOf(
                        Field("kind", { tag("approved") }, optional = false, nullable = false),
                        ),
                        { Answer.Approved },
                        { arrayOf("approved") },
                    )),
                Variant("picked", Answer.Picked::class.java, obj(
                        listOf(
                        Field("kind", { tag("picked") }, optional = false, nullable = false),
                        Field("options", { arr(Str) }, optional = false, nullable = false),
                        ),
                        { a -> Answer.Picked(a[1] as List<String>) },
                        { v -> arrayOf("picked", v.options) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class AnswerReq(
    val sid: String,
    val ask: String,
    val choice: String,
    val note: String? = null,
    val picks: Map<String, AskPick>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AnswerReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("ask", { Str }, optional = false, nullable = false),
            Field("choice", { Str }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = true, nullable = true),
            Field("picks", { opt(dict(AskPick.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> AnswerReq(a[0] as String, a[1] as String, a[2] as String, a[3] as String?, a[4] as Map<String, AskPick>?) },
            { v -> arrayOf(v.sid, v.ask, v.choice, v.note, v.picks) },
        )
    }
}

enum class AnswerResult(val wire: String) {
    ANSWERED("answered"),
    GONE("gone"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AnswerResult> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Answered(
    val result: AnswerResult,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Answered> = obj(
            listOf(
            Field("result", { AnswerResult.ADAPTER }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Answered(a[0] as AnswerResult, a[1] as String?) },
            { v -> arrayOf(v.result, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ArriveAsk(
    val by: ArriveBy,
    val since: Long,
    val session: String?,
    val host: TerminalHost?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ArriveAsk> = obj(
            listOf(
            Field("by", { ArriveBy.ADAPTER }, optional = false, nullable = false),
            Field("since", { U64 }, optional = false, nullable = false),
            Field("session", { opt(Str) }, optional = false, nullable = true),
            Field("host", { opt(TerminalHost.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> ArriveAsk(a[0] as ArriveBy, a[1] as Long, a[2] as String?, a[3] as TerminalHost?) },
            { v -> arrayOf(v.by, v.since, v.session, v.host) },
        )
    }
}

sealed interface ArriveBy {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Sid(
        val sid: String,
    ) : ArriveBy, Ordered {
        override val kind: String get() = "sid"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Cwd(
        val cwd: String,
    ) : ArriveBy, Ordered {
        override val kind: String get() = "cwd"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ArriveBy> =
            tagged<ArriveBy>(
                "kind",
                listOf(
                Variant("sid", ArriveBy.Sid::class.java, obj(
                        listOf(
                        Field("kind", { tag("sid") }, optional = false, nullable = false),
                        Field("sid", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ArriveBy.Sid(a[1] as String) },
                        { v -> arrayOf("sid", v.sid) },
                    )),
                Variant("cwd", ArriveBy.Cwd::class.java, obj(
                        listOf(
                        Field("kind", { tag("cwd") }, optional = false, nullable = false),
                        Field("cwd", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ArriveBy.Cwd(a[1] as String) },
                        { v -> arrayOf("cwd", v.cwd) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ArriveCan(
    val attach: Allow,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ArriveCan> = obj(
            listOf(
            Field("attach", { Allow.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ArriveCan(a[0] as Allow) },
            { v -> arrayOf(v.attach) },
        )
    }
}

sealed interface ArriveEnd {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Arrived(
        val sid: String,
    ) : ArriveEnd, Ordered {
        override val kind: String get() = "arrived"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Missed(
        val title: String,
        val said: String,
        val words: String?,
        val terminal: String?,
        val can: ArriveCan,
        val machine: String? = null,
    ) : ArriveEnd, Ordered {
        override val kind: String get() = "missed"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ArriveEnd> =
            tagged<ArriveEnd>(
                "kind",
                listOf(
                Variant("arrived", ArriveEnd.Arrived::class.java, obj(
                        listOf(
                        Field("kind", { tag("arrived") }, optional = false, nullable = false),
                        Field("sid", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ArriveEnd.Arrived(a[1] as String) },
                        { v -> arrayOf("arrived", v.sid) },
                    )),
                Variant("missed", ArriveEnd.Missed::class.java, obj(
                        listOf(
                        Field("kind", { tag("missed") }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("words", { opt(Str) }, optional = false, nullable = true),
                        Field("terminal", { opt(Str) }, optional = false, nullable = true),
                        Field("can", { ArriveCan.ADAPTER }, optional = false, nullable = false),
                        Field("machine", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> ArriveEnd.Missed(a[1] as String, a[2] as String, a[3] as String?, a[4] as String?, a[5] as ArriveCan, a[6] as String?) },
                        { v -> arrayOf("missed", v.title, v.said, v.words, v.terminal, v.can, v.machine) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskEndRow(
    val sid: String,
    val end: AskEnd,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskEndRow> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("end", { AskEnd.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> AskEndRow(a[0] as String, a[1] as AskEnd) },
            { v -> arrayOf(v.sid, v.end) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskOption(
    val label: String,
    val description: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskOption> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("description", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AskOption(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.label, v.description) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskPick(
    val options: List<String>? = null,
    val text: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskPick> = obj(
            listOf(
            Field("options", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("text", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AskPick(a[0] as List<String>?, a[1] as String?) },
            { v -> arrayOf(v.options, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskQuestion(
    val header: String? = null,
    val question: String,
    val multi: Boolean,
    val options: List<AskOption>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskQuestion> = obj(
            listOf(
            Field("header", { opt(Str) }, optional = true, nullable = true),
            Field("question", { Str }, optional = false, nullable = false),
            Field("multi", { Bool }, optional = false, nullable = false),
            Field("options", { arr(AskOption.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AskQuestion(a[0] as String?, a[1] as String, a[2] as Boolean, a[3] as List<AskOption>) },
            { v -> arrayOf(v.header, v.question, v.multi, v.options) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskReply(
    val decision: Raw,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskReply> = obj(
            listOf(
            Field("decision", { RawJson }, optional = false, nullable = false),
            ),
            { a -> AskReply(a[0] as Raw) },
            { v -> arrayOf(v.decision) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskReq(
    val agent: String,
    val hook: Raw,
    val asker: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskReq> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("hook", { RawJson }, optional = false, nullable = false),
            Field("asker", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> AskReq(a[0] as String, a[1] as Raw, a[2] as Int?) },
            { v -> arrayOf(v.agent, v.hook, v.asker) },
        )
    }
}

enum class AttachAct(val wire: String) {
    RETRY("retry"),
    REPICK("repick"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AttachAct> = enumOf(entries) { it.wire }
    }
}

sealed interface AttachCardPhase {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Queued : AttachCardPhase {
        override val kind: String get() = "queued"
    }
    data object Moving : AttachCardPhase {
        override val kind: String get() = "moving"
    }
    data object Landed : AttachCardPhase {
        override val kind: String get() = "landed"
    }
    @Suppress("UNCHECKED_CAST")
    data class Refused(
        val said: String,
    ) : AttachCardPhase, Ordered {
        override val kind: String get() = "refused"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val said: String,
    ) : AttachCardPhase, Ordered {
        override val kind: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    data object Lost : AttachCardPhase {
        override val kind: String get() = "lost"
    }

    companion object {
        val ADAPTER: JsonAdapter<AttachCardPhase> =
            tagged<AttachCardPhase>(
                "kind",
                listOf(
                Variant("queued", AttachCardPhase.Queued::class.java, obj(
                        listOf(
                        Field("kind", { tag("queued") }, optional = false, nullable = false),
                        ),
                        { AttachCardPhase.Queued },
                        { arrayOf("queued") },
                    )),
                Variant("moving", AttachCardPhase.Moving::class.java, obj(
                        listOf(
                        Field("kind", { tag("moving") }, optional = false, nullable = false),
                        ),
                        { AttachCardPhase.Moving },
                        { arrayOf("moving") },
                    )),
                Variant("landed", AttachCardPhase.Landed::class.java, obj(
                        listOf(
                        Field("kind", { tag("landed") }, optional = false, nullable = false),
                        ),
                        { AttachCardPhase.Landed },
                        { arrayOf("landed") },
                    )),
                Variant("refused", AttachCardPhase.Refused::class.java, obj(
                        listOf(
                        Field("kind", { tag("refused") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> AttachCardPhase.Refused(a[1] as String) },
                        { v -> arrayOf("refused", v.said) },
                    )),
                Variant("failed", AttachCardPhase.Failed::class.java, obj(
                        listOf(
                        Field("kind", { tag("failed") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> AttachCardPhase.Failed(a[1] as String) },
                        { v -> arrayOf("failed", v.said) },
                    )),
                Variant("lost", AttachCardPhase.Lost::class.java, obj(
                        listOf(
                        Field("kind", { tag("lost") }, optional = false, nullable = false),
                        ),
                        { AttachCardPhase.Lost },
                        { arrayOf("lost") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftCard(
    val key: String,
    val name: String,
    val path: String,
    val bytes: Long,
    val dir: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftCard> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("dir", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AttachDraftCard(a[0] as String, a[1] as String, a[2] as String, a[3] as Long, a[4] as Boolean?) },
            { v -> arrayOf(v.key, v.name, v.path, v.bytes, v.dir) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftDropReq(
    val draft: String,
    val key: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftDropReq> = obj(
            listOf(
            Field("draft", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachDraftDropReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.draft, v.key) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftPutReq(
    val draft: String,
    val machine: String,
    val sid: String,
    val cards: List<AttachDraftCard>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftPutReq> = obj(
            listOf(
            Field("draft", { Str }, optional = false, nullable = false),
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("cards", { arr(AttachDraftCard.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AttachDraftPutReq(a[0] as String, a[1] as String, a[2] as String, a[3] as List<AttachDraftCard>) },
            { v -> arrayOf(v.draft, v.machine, v.sid, v.cards) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftRetryReq(
    val draft: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftRetryReq> = obj(
            listOf(
            Field("draft", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachDraftRetryReq(a[0] as String) },
            { v -> arrayOf(v.draft) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftShown(
    val draft: String,
    val cards: List<AttachDraftShownCard>,
    val note: AttachFaceNote?,
    val offline: Boolean,
    val ready: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftShown> = obj(
            listOf(
            Field("draft", { Str }, optional = false, nullable = false),
            Field("cards", { arr(AttachDraftShownCard.ADAPTER) }, optional = false, nullable = false),
            Field("note", { opt(AttachFaceNote.ADAPTER) }, optional = false, nullable = true),
            Field("offline", { Bool }, optional = false, nullable = false),
            Field("ready", { Bool }, optional = false, nullable = false),
            ),
            { a -> AttachDraftShown(a[0] as String, a[1] as List<AttachDraftShownCard>, a[2] as AttachFaceNote?, a[3] as Boolean, a[4] as Boolean) },
            { v -> arrayOf(v.draft, v.cards, v.note, v.offline, v.ready) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftShownCard(
    val key: String,
    val name: String,
    val phase: AttachCardPhase,
    val done: Long,
    val bytes: Long,
    val id: String?,
    val line: String?,
    val remove: String,
    val `class`: FileClass,
    val classText: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftShownCard> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("phase", { AttachCardPhase.ADAPTER }, optional = false, nullable = false),
            Field("done", { U64 }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("id", { opt(Str) }, optional = false, nullable = true),
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("remove", { Str }, optional = false, nullable = false),
            Field("class", { FileClass.ADAPTER }, optional = false, nullable = false),
            Field("class_text", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachDraftShownCard(a[0] as String, a[1] as String, a[2] as AttachCardPhase, a[3] as Long, a[4] as Long, a[5] as String?, a[6] as String?, a[7] as String, a[8] as FileClass, a[9] as String) },
            { v -> arrayOf(v.key, v.name, v.phase, v.done, v.bytes, v.id, v.line, v.remove, v.`class`, v.classText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftTakeReq(
    val draft: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftTakeReq> = obj(
            listOf(
            Field("draft", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachDraftTakeReq(a[0] as String) },
            { v -> arrayOf(v.draft) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftTaken(
    val ids: List<String>?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftTaken> = obj(
            listOf(
            Field("ids", { opt(arr(Str)) }, optional = false, nullable = true),
            ),
            { a -> AttachDraftTaken(a[0] as List<String>?) },
            { v -> arrayOf(v.ids) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDraftViewReq(
    val draft: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDraftViewReq> = obj(
            listOf(
            Field("draft", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachDraftViewReq(a[0] as String) },
            { v -> arrayOf(v.draft) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachFaceNote(
    val text: String,
    val act: AttachAct?,
    val dashed: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachFaceNote> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("act", { opt(AttachAct.ADAPTER) }, optional = false, nullable = true),
            Field("dashed", { Bool }, optional = false, nullable = false),
            ),
            { a -> AttachFaceNote(a[0] as String, a[1] as AttachAct?, a[2] as Boolean) },
            { v -> arrayOf(v.text, v.act, v.dashed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Attached(
    val kind: AttachedKind,
    val since: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Attached> = obj(
            listOf(
            Field("kind", { AttachedKind.ADAPTER }, optional = false, nullable = false),
            Field("since", { U64 }, optional = false, nullable = false),
            ),
            { a -> Attached(a[0] as AttachedKind, a[1] as Long) },
            { v -> arrayOf(v.kind, v.since) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Attachment(
    val name: String,
    val rel: String,
    val `class`: FileClass,
    val classText: String,
    val bytes: Long? = null,
    val sizeText: String? = null,
    val gone: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Attachment> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("rel", { Str }, optional = false, nullable = false),
            Field("class", { FileClass.ADAPTER }, optional = false, nullable = false),
            Field("classText", { Str }, optional = false, nullable = false),
            Field("bytes", { opt(U64) }, optional = true, nullable = true),
            Field("sizeText", { opt(Str) }, optional = true, nullable = true),
            Field("gone", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> Attachment(a[0] as String, a[1] as String, a[2] as FileClass, a[3] as String, a[4] as Long?, a[5] as String?, a[6] as Boolean?) },
            { v -> arrayOf(v.name, v.rel, v.`class`, v.classText, v.bytes, v.sizeText, v.gone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AutoAnswer(
    val afterMin: Int,
    val say: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AutoAnswer> = obj(
            listOf(
            Field("afterMin", { Int32 }, optional = false, nullable = false),
            Field("say", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AutoAnswer(a[0] as Int, a[1] as String?) },
            { v -> arrayOf(v.afterMin, v.say) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AutoChoice(
    val min: Int,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AutoChoice> = obj(
            listOf(
            Field("min", { Int32 }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> AutoChoice(a[0] as Int, a[1] as String) },
            { v -> arrayOf(v.min, v.text) },
        )
    }
}

sealed interface BarRow {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    val indent: Int

    @Suppress("UNCHECKED_CAST")
    data class Group(
        val id: String,
        override val indent: Int,
        val folded: Boolean,
    ) : BarRow, Ordered {
        override val `is`: String get() = "group"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Tab(
        val origin: String,
        val sid: String,
        override val indent: Int,
        val group: String? = null,
        val machine: String? = null,
        val pinned: Boolean,
        val rank: String? = null,
        val started: Long? = null,
        val face: SessionFace,
        val facts: MemberFacts,
    ) : BarRow, Ordered {
        override val `is`: String get() = "tab"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<BarRow> =
            tagged<BarRow>(
                "is",
                listOf(
                Variant("group", BarRow.Group::class.java, obj(
                        listOf(
                        Field("is", { tag("group") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("indent", { Int32 }, optional = false, nullable = false),
                        Field("folded", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> BarRow.Group(a[1] as String, a[2] as Int, a[3] as Boolean) },
                        { v -> arrayOf("group", v.id, v.indent, v.folded) },
                    )),
                Variant("tab", BarRow.Tab::class.java, obj(
                        listOf(
                        Field("is", { tag("tab") }, optional = false, nullable = false),
                        Field("origin", { Str }, optional = false, nullable = false),
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("indent", { Int32 }, optional = false, nullable = false),
                        Field("group", { opt(Str) }, optional = true, nullable = true),
                        Field("machine", { opt(Str) }, optional = true, nullable = true),
                        Field("pinned", { Bool }, optional = false, nullable = false),
                        Field("rank", { opt(Str) }, optional = true, nullable = true),
                        Field("started", { opt(Lng) }, optional = true, nullable = true),
                        Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
                        Field("facts", { MemberFacts.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BarRow.Tab(a[1] as String, a[2] as String, a[3] as Int, a[4] as String?, a[5] as String?, a[6] as Boolean, a[7] as String?, a[8] as Long?, a[9] as SessionFace, a[10] as MemberFacts) },
                        { v -> arrayOf("tab", v.origin, v.sid, v.indent, v.group, v.machine, v.pinned, v.rank, v.started, v.face, v.facts) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class BarTab(
    val origin: String,
    val sid: String,
    val indent: Int,
    val group: String? = null,
    val machine: String? = null,
    val pinned: Boolean,
    val rank: String? = null,
    val started: Long? = null,
    val face: SessionFace,
    val facts: MemberFacts,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BarTab> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("indent", { Int32 }, optional = false, nullable = false),
            Field("group", { opt(Str) }, optional = true, nullable = true),
            Field("machine", { opt(Str) }, optional = true, nullable = true),
            Field("pinned", { Bool }, optional = false, nullable = false),
            Field("rank", { opt(Str) }, optional = true, nullable = true),
            Field("started", { opt(Lng) }, optional = true, nullable = true),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("facts", { MemberFacts.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> BarTab(a[0] as String, a[1] as String, a[2] as Int, a[3] as String?, a[4] as String?, a[5] as Boolean, a[6] as String?, a[7] as Long?, a[8] as SessionFace, a[9] as MemberFacts) },
            { v -> arrayOf(v.origin, v.sid, v.indent, v.group, v.machine, v.pinned, v.rank, v.started, v.face, v.facts) },
        )
    }
}

sealed interface BarTo {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    @Suppress("UNCHECKED_CAST")
    data class Before(
        val item: SessionItem,
    ) : BarTo, Ordered {
        override val `is`: String get() = "before"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class After(
        val item: SessionItem,
    ) : BarTo, Ordered {
        override val `is`: String get() = "after"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Into(
        val group: String,
    ) : BarTo, Ordered {
        override val `is`: String get() = "into"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Onto(
        val item: SessionItem,
    ) : BarTo, Ordered {
        override val `is`: String get() = "onto"
        override var wireOrder: IntArray? = null
    }
    data object Top : BarTo {
        override val `is`: String get() = "top"
    }

    companion object {
        val ADAPTER: JsonAdapter<BarTo> =
            tagged<BarTo>(
                "is",
                listOf(
                Variant("before", BarTo.Before::class.java, obj(
                        listOf(
                        Field("is", { tag("before") }, optional = false, nullable = false),
                        Field("item", { SessionItem.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BarTo.Before(a[1] as SessionItem) },
                        { v -> arrayOf("before", v.item) },
                    )),
                Variant("after", BarTo.After::class.java, obj(
                        listOf(
                        Field("is", { tag("after") }, optional = false, nullable = false),
                        Field("item", { SessionItem.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BarTo.After(a[1] as SessionItem) },
                        { v -> arrayOf("after", v.item) },
                    )),
                Variant("into", BarTo.Into::class.java, obj(
                        listOf(
                        Field("is", { tag("into") }, optional = false, nullable = false),
                        Field("group", { Str }, optional = false, nullable = false),
                        ),
                        { a -> BarTo.Into(a[1] as String) },
                        { v -> arrayOf("into", v.group) },
                    )),
                Variant("onto", BarTo.Onto::class.java, obj(
                        listOf(
                        Field("is", { tag("onto") }, optional = false, nullable = false),
                        Field("item", { SessionItem.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BarTo.Onto(a[1] as SessionItem) },
                        { v -> arrayOf("onto", v.item) },
                    )),
                Variant("top", BarTo.Top::class.java, obj(
                        listOf(
                        Field("is", { tag("top") }, optional = false, nullable = false),
                        ),
                        { BarTo.Top },
                        { arrayOf("top") },
                    )),
                ),
            )
    }
}

sealed interface BarWhat {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    @Suppress("UNCHECKED_CAST")
    data class Tabs(
        val items: List<SessionItem>,
    ) : BarWhat, Ordered {
        override val `is`: String get() = "tabs"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Group(
        val id: String,
    ) : BarWhat, Ordered {
        override val `is`: String get() = "group"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<BarWhat> =
            tagged<BarWhat>(
                "is",
                listOf(
                Variant("tabs", BarWhat.Tabs::class.java, obj(
                        listOf(
                        Field("is", { tag("tabs") }, optional = false, nullable = false),
                        Field("items", { arr(SessionItem.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> BarWhat.Tabs(a[1] as List<SessionItem>) },
                        { v -> arrayOf("tabs", v.items) },
                    )),
                Variant("group", BarWhat.Group::class.java, obj(
                        listOf(
                        Field("is", { tag("group") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        ),
                        { a -> BarWhat.Group(a[1] as String) },
                        { v -> arrayOf("group", v.id) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class Batched(
    val results: List<SessionOutcome>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Batched> = obj(
            listOf(
            Field("results", { arr(SessionOutcome.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Batched(a[0] as List<SessionOutcome>) },
            { v -> arrayOf(v.results) },
        )
    }
}

sealed interface Block {
    /** 判别格（`type`）那个词。 */
    val `type`: String

    @Suppress("UNCHECKED_CAST")
    data class Prose(
        val doc: Doc,
        val more: String,
    ) : Block, Ordered {
        override val `type`: String get() = "prose"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Text(
        val text: String,
        val bytes: Long,
    ) : Block, Ordered {
        override val `type`: String get() = "text"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Thinking(
        val text: String,
        val preview: String,
    ) : Block, Ordered {
        override val `type`: String get() = "thinking"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class ToolUse(
        val id: String,
        val name: String,
        val input: Raw,
    ) : Block, Ordered {
        override val `type`: String get() = "tool_use"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class ToolResult(
        val `for`: String,
        val content: List<Block>,
        val isError: Boolean,
        val bytes: Long,
        val sizeText: String,
    ) : Block, Ordered {
        override val `type`: String get() = "tool_result"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Image(
        val mediaType: String,
        val bytes: Long,
        val at: Long,
        val n: Int,
    ) : Block, Ordered {
        override val `type`: String get() = "image"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<Block> =
            tagged<Block>(
                "type",
                listOf(
                Variant("prose", Block.Prose::class.java, obj(
                        listOf(
                        Field("type", { tag("prose") }, optional = false, nullable = false),
                        Field("doc", { Doc.ADAPTER }, optional = false, nullable = false),
                        Field("more", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Block.Prose(a[1] as Doc, a[2] as String) },
                        { v -> arrayOf("prose", v.doc, v.more) },
                    )),
                Variant("text", Block.Text::class.java, obj(
                        listOf(
                        Field("type", { tag("text") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        Field("bytes", { U64 }, optional = false, nullable = false),
                        ),
                        { a -> Block.Text(a[1] as String, a[2] as Long) },
                        { v -> arrayOf("text", v.text, v.bytes) },
                    )),
                Variant("thinking", Block.Thinking::class.java, obj(
                        listOf(
                        Field("type", { tag("thinking") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        Field("preview", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Block.Thinking(a[1] as String, a[2] as String) },
                        { v -> arrayOf("thinking", v.text, v.preview) },
                    )),
                Variant("tool_use", Block.ToolUse::class.java, obj(
                        listOf(
                        Field("type", { tag("tool_use") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("input", { RawJson }, optional = false, nullable = false),
                        ),
                        { a -> Block.ToolUse(a[1] as String, a[2] as String, a[3] as Raw) },
                        { v -> arrayOf("tool_use", v.id, v.name, v.input) },
                    )),
                Variant("tool_result", Block.ToolResult::class.java, obj(
                        listOf(
                        Field("type", { tag("tool_result") }, optional = false, nullable = false),
                        Field("for", { Str }, optional = false, nullable = false),
                        Field("content", { arr(Block.ADAPTER) }, optional = false, nullable = false),
                        Field("isError", { Bool }, optional = false, nullable = false),
                        Field("bytes", { U64 }, optional = false, nullable = false),
                        Field("sizeText", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Block.ToolResult(a[1] as String, a[2] as List<Block>, a[3] as Boolean, a[4] as Long, a[5] as String) },
                        { v -> arrayOf("tool_result", v.`for`, v.content, v.isError, v.bytes, v.sizeText) },
                    )),
                Variant("image", Block.Image::class.java, obj(
                        listOf(
                        Field("type", { tag("image") }, optional = false, nullable = false),
                        Field("mediaType", { Str }, optional = false, nullable = false),
                        Field("bytes", { U64 }, optional = false, nullable = false),
                        Field("at", { U64 }, optional = false, nullable = false),
                        Field("n", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> Block.Image(a[1] as String, a[2] as Long, a[3] as Long, a[4] as Int) },
                        { v -> arrayOf("image", v.mediaType, v.bytes, v.at, v.n) },
                    )),
                ),
            )
    }
}

data object BlockDone {
    val ADAPTER: JsonAdapter<BlockDone> = obj(emptyList(), { BlockDone }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class BlockReq(
    val rcPath: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BlockReq> = obj(
            listOf(
            Field("rcPath", { Str }, optional = false, nullable = false),
            ),
            { a -> BlockReq(a[0] as String) },
            { v -> arrayOf(v.rcPath) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BlockText(
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BlockText> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> BlockText(a[0] as String) },
            { v -> arrayOf(v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardDown(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardDown> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> BoardDown(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardFilter(
    val tag: BoardTag,
    val label: String,
    val count: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardFilter> = obj(
            listOf(
            Field("tag", { BoardTag.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("count", { Int32 }, optional = false, nullable = false),
            ),
            { a -> BoardFilter(a[0] as BoardTag, a[1] as String, a[2] as Int) },
            { v -> arrayOf(v.tag, v.label, v.count) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardGroup(
    val machine: String,
    val name: String,
    val sub: String,
    val down: BoardDown? = null,
    val complete: Boolean,
    val rows: List<BoardRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardGroup> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("sub", { Str }, optional = false, nullable = false),
            Field("down", { opt(BoardDown.ADAPTER) }, optional = true, nullable = true),
            Field("complete", { Bool }, optional = false, nullable = false),
            Field("rows", { arr(BoardRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> BoardGroup(a[0] as String, a[1] as String, a[2] as String, a[3] as BoardDown?, a[4] as Boolean, a[5] as List<BoardRow>) },
            { v -> arrayOf(v.machine, v.name, v.sub, v.down, v.complete, v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardHere(
    val rows: List<BoardRow>,
    val complete: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardHere> = obj(
            listOf(
            Field("rows", { arr(BoardRow.ADAPTER) }, optional = false, nullable = false),
            Field("complete", { Bool }, optional = false, nullable = false),
            ),
            { a -> BoardHere(a[0] as List<BoardRow>, a[1] as Boolean) },
            { v -> arrayOf(v.rows, v.complete) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardHereReq(
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardHereReq> = obj(
            listOf(
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> BoardHereReq(a[0] as String?) },
            { v -> arrayOf(v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardReq(
    val machines: List<String>,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardReq> = obj(
            listOf(
            Field("machines", { arr(Str) }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> BoardReq(a[0] as List<String>, a[1] as String?) },
            { v -> arrayOf(v.machines, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardRow(
    val key: String,
    val terminal: String,
    val name: String,
    val sid: String? = null,
    val dot: SessionDot,
    val dotName: String,
    val title: String,
    val windowTitle: String,
    val mono: Boolean,
    val badge: String? = null,
    val meta: String,
    val chips: List<String>,
    val atText: String,
    val tags: List<BoardTag>,
    val find: String,
    val canEnd: BoardRowCanEnd,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardRow> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("terminal", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            Field("dot", { SessionDot.ADAPTER }, optional = false, nullable = false),
            Field("dot_name", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("window_title", { Str }, optional = false, nullable = false),
            Field("mono", { Bool }, optional = false, nullable = false),
            Field("badge", { opt(Str) }, optional = true, nullable = true),
            Field("meta", { Str }, optional = false, nullable = false),
            Field("chips", { arr(Str) }, optional = false, nullable = false),
            Field("at_text", { Str }, optional = false, nullable = false),
            Field("tags", { arr(BoardTag.ADAPTER) }, optional = false, nullable = false),
            Field("find", { Str }, optional = false, nullable = false),
            Field("can_end", { BoardRowCanEnd.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> BoardRow(a[0] as String, a[1] as String, a[2] as String, a[3] as String?, a[4] as SessionDot, a[5] as String, a[6] as String, a[7] as String, a[8] as Boolean, a[9] as String?, a[10] as String, a[11] as List<String>, a[12] as String, a[13] as List<BoardTag>, a[14] as String, a[15] as BoardRowCanEnd) },
            { v -> arrayOf(v.key, v.terminal, v.name, v.sid, v.dot, v.dotName, v.title, v.windowTitle, v.mono, v.badge, v.meta, v.chips, v.atText, v.tags, v.find, v.canEnd) },
        )
    }
}

enum class BoardTag(val wire: String) {
    ALL("all"),
    SESSION("session"),
    BARE("bare"),
    BACKGROUND("background"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<BoardTag> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Branch(
    val off: List<String>,
    val runs: List<BranchRun>,
    val sum: String,
    val end: Long,
    val next: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Branch> = obj(
            listOf(
            Field("off", { arr(Str) }, optional = false, nullable = false),
            Field("runs", { arr(BranchRun.ADAPTER) }, optional = false, nullable = false),
            Field("sum", { Str }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            Field("next", { opt(U64) }, optional = false, nullable = true),
            ),
            { a -> Branch(a[0] as List<String>, a[1] as List<BranchRun>, a[2] as String, a[3] as Long, a[4] as Long?) },
            { v -> arrayOf(v.off, v.runs, v.sum, v.end, v.next) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BranchHeld(
    val sid: String,
    val path: String? = null,
    val at: Long? = null,
    val sum: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BranchHeld> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("path", { opt(Str) }, optional = true, nullable = true),
            Field("at", { opt(U64) }, optional = true, nullable = true),
            Field("sum", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> BranchHeld(a[0] as String, a[1] as String?, a[2] as Long?, a[3] as String?) },
            { v -> arrayOf(v.sid, v.path, v.at, v.sum) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BranchReq(
    val path: String,
    val from: Long? = null,
    val limit: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BranchReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("from", { opt(U64) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> BranchReq(a[0] as String, a[1] as Long?, a[2] as Long?) },
            { v -> arrayOf(v.path, v.from, v.limit) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BranchRun(
    val at: Long,
    val n: Long,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BranchRun> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("n", { U64 }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> BranchRun(a[0] as Long, a[1] as Long, a[2] as String) },
            { v -> arrayOf(v.at, v.n, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Can(
    val resume: CanResume,
    val resumeWhy: String? = null,
    val accounts: Boolean,
    val fork: Boolean,
    val delete: CanDelete,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Can> = obj(
            listOf(
            Field("resume", { CanResume.ADAPTER }, optional = false, nullable = false),
            Field("resumeWhy", { opt(Str) }, optional = true, nullable = true),
            Field("accounts", { Bool }, optional = false, nullable = false),
            Field("fork", { Bool }, optional = false, nullable = false),
            Field("delete", { CanDelete.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Can(a[0] as CanResume, a[1] as String?, a[2] as Boolean, a[3] as Boolean, a[4] as CanDelete) },
            { v -> arrayOf(v.resume, v.resumeWhy, v.accounts, v.fork, v.delete) },
        )
    }
}

enum class CanDelete(val wire: String) {
    YES("yes"),
    LIVE("live"),
    UNSURE("unsure"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<CanDelete> = enumOf(entries) { it.wire }
    }
}

enum class CanResume(val wire: String) {
    YES("yes"),
    SWITCH("switch"),
    BG("bg"),
    NO("no"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<CanResume> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class CancelReq(
    val target: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CancelReq> = obj(
            listOf(
            Field("target", { Str }, optional = false, nullable = false),
            ),
            { a -> CancelReq(a[0] as String) },
            { v -> arrayOf(v.target) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChainLink(
    val pid: Int,
    val name: String,
    val start: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChainLink> = obj(
            listOf(
            Field("pid", { Int32 }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("start", { U64 }, optional = false, nullable = false),
            ),
            { a -> ChainLink(a[0] as Int, a[1] as String, a[2] as Long) },
            { v -> arrayOf(v.pid, v.name, v.start) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChildRunTag(
    val label: String,
    val kind: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChildRunTag> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("kind", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ChildRunTag(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.label, v.kind) },
        )
    }
}

enum class CommandScope(val wire: String) {
    BUILTIN("builtin"),
    PROJECT("project"),
    USER("user"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<CommandScope> = enumOf(entries) { it.wire }
    }
}

enum class ComposeEnter(val wire: String) {
    FILL("fill"),
    SEND("send"),
    CONFIRM("confirm"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ComposeEnter> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ComposeHint(
    val open: Boolean,
    val rows: List<ComposeRow>,
    val said: String?,
    val shell: ShellMode? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ComposeHint> = obj(
            listOf(
            Field("open", { Bool }, optional = false, nullable = false),
            Field("rows", { arr(ComposeRow.ADAPTER) }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("shell", { opt(ShellMode.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> ComposeHint(a[0] as Boolean, a[1] as List<ComposeRow>, a[2] as String?, a[3] as ShellMode?) },
            { v -> arrayOf(v.open, v.rows, v.said, v.shell) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ComposeHintReq(
    val machine: String,
    val sid: String,
    val text: String,
    val cursor: Int,
    val fresh: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ComposeHintReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("cursor", { Int32 }, optional = false, nullable = false),
            Field("fresh", { Bool }, optional = false, nullable = false),
            ),
            { a -> ComposeHintReq(a[0] as String, a[1] as String, a[2] as String, a[3] as Int, a[4] as Boolean) },
            { v -> arrayOf(v.machine, v.sid, v.text, v.cursor, v.fresh) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ComposeRow(
    val name: String,
    val text: String?,
    val marks: List<String>,
    val hit: ComposeRowHit?,
    val fill: String,
    val enter: ComposeEnter,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ComposeRow> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("marks", { arr(Str) }, optional = false, nullable = false),
            Field("hit", { opt(ComposeRowHit.ADAPTER) }, optional = false, nullable = true),
            Field("fill", { Str }, optional = false, nullable = false),
            Field("enter", { ComposeEnter.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ComposeRow(a[0] as String, a[1] as String?, a[2] as List<String>, a[3] as ComposeRowHit?, a[4] as String, a[5] as ComposeEnter) },
            { v -> arrayOf(v.name, v.text, v.marks, v.hit, v.fill, v.enter) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Cursor(
    val x: Int,
    val y: Int,
    val visible: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Cursor> = obj(
            listOf(
            Field("x", { Int32 }, optional = false, nullable = false),
            Field("y", { Int32 }, optional = false, nullable = false),
            Field("visible", { Bool }, optional = false, nullable = false),
            ),
            { a -> Cursor(a[0] as Int, a[1] as Int, a[2] as Boolean) },
            { v -> arrayOf(v.x, v.y, v.visible) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DirChecked(
    val said: String?,
    val shown: String,
    val tmuxName: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DirChecked> = obj(
            listOf(
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("shown", { Str }, optional = false, nullable = false),
            Field("tmuxName", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> DirChecked(a[0] as String?, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.said, v.shown, v.tmuxName) },
        )
    }
}

enum class Draw(val wire: String) {
    CARD("card"),
    STEPS("steps"),
    STRIP("strip"),
    NONE("none"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Draw> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Entry(
    val starred: Boolean,
    val customTitle: String?,
    val hide: Hide? = null,
    val autoAnswer: AutoAnswer? = null,
    val resumeWith: ResumeWith? = null,
    val groups: List<String>? = null,
    val pinned: Boolean? = null,
    val rank: String? = null,
    val dismissed: Long? = null,
    val updatedAt: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Entry> = obj(
            listOf(
            Field("starred", { Bool }, optional = false, nullable = false),
            Field("customTitle", { opt(Str) }, optional = false, nullable = true),
            Field("hide", { opt(Hide.ADAPTER) }, optional = true, nullable = true),
            Field("autoAnswer", { opt(AutoAnswer.ADAPTER) }, optional = true, nullable = true),
            Field("resumeWith", { opt(ResumeWith.ADAPTER) }, optional = true, nullable = true),
            Field("groups", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("pinned", { opt(Bool) }, optional = true, nullable = true),
            Field("rank", { opt(Str) }, optional = true, nullable = true),
            Field("dismissed", { opt(Lng) }, optional = true, nullable = true),
            Field("updatedAt", { Lng }, optional = false, nullable = false),
            ),
            { a -> Entry(a[0] as Boolean, a[1] as String?, a[2] as Hide?, a[3] as AutoAnswer?, a[4] as ResumeWith?, a[5] as List<String>?, a[6] as Boolean?, a[7] as String?, a[8] as Long?, a[9] as Long) },
            { v -> arrayOf(v.starred, v.customTitle, v.hide, v.autoAnswer, v.resumeWith, v.groups, v.pinned, v.rank, v.dismissed, v.updatedAt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsAfter(
    val children: Long? = null,
    val notices: Long? = null,
    val touchedFiles: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsAfter> = obj(
            listOf(
            Field("children", { opt(U64) }, optional = true, nullable = true),
            Field("notices", { opt(U64) }, optional = true, nullable = true),
            Field("touchedFiles", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> FactsAfter(a[0] as Long?, a[1] as Long?, a[2] as Long?) },
            { v -> arrayOf(v.children, v.notices, v.touchedFiles) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsBackground(
    val text: String,
    val clock: FactsClock?,
    val what: String?,
    val count: Int,
    val tone: Tone,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsBackground> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("clock", { opt(FactsClock.ADAPTER) }, optional = false, nullable = true),
            Field("what", { opt(Str) }, optional = false, nullable = true),
            Field("count", { Int32 }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FactsBackground(a[0] as String, a[1] as FactsClock?, a[2] as String?, a[3] as Int, a[4] as Tone) },
            { v -> arrayOf(v.text, v.clock, v.what, v.count, v.tone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsByPath(
    val path: String,
    val limit: Long? = null,
    val after: FactsAfter? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsByPath> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("after", { opt(FactsAfter.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> FactsByPath(a[0] as String, a[1] as Long?, a[2] as FactsAfter?) },
            { v -> arrayOf(v.path, v.limit, v.after) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsBySid(
    val sid: String,
    val limit: Long? = null,
    val after: FactsAfter? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsBySid> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("after", { opt(FactsAfter.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> FactsBySid(a[0] as String, a[1] as Long?, a[2] as FactsAfter?) },
            { v -> arrayOf(v.sid, v.limit, v.after) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsPages(
    val children: ListPage,
    val notices: ListPage,
    val touchedFiles: ListPage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsPages> = obj(
            listOf(
            Field("children", { ListPage.ADAPTER }, optional = false, nullable = false),
            Field("notices", { ListPage.ADAPTER }, optional = false, nullable = false),
            Field("touchedFiles", { ListPage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FactsPages(a[0] as ListPage, a[1] as ListPage, a[2] as ListPage) },
            { v -> arrayOf(v.children, v.notices, v.touchedFiles) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsReply(
    val path: String? = null,
    val pages: FactsPages? = null,
    val touchedFiles: List<String>,
    val touchedText: String? = null,
    val usage: UsageFact?,
    val modelText: String?,
    val modelPick: String?,
    val projectDir: String?,
    val cwdShown: String? = null,
    val projectName: String? = null,
    val agent: String?,
    val writers: List<Int>,
    val writersLine: String? = null,
    val forkedLine: String? = null,
    val whereLine: String? = null,
    val pending: List<PendingCall>,
    val lastSay: LastSay?,
    val retries: List<RetryRun>,
    val notices: List<NoticeRun>,
    val permissionMode: String?,
    val permissionModeText: String?,
    val tokens: TokenUse?,
    val background: FactsBackground?,
    val autoAnswer: Int?,
    val autoAnswerChoices: List<AutoChoice>,
    val askEnd: AskEnd?,
    val mcp: List<McpTrouble>,
    val startedBy: Kin?,
    val children: List<Kin>,
    val startedByText: String?,
    val childrenText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsReply> = obj(
            listOf(
            Field("path", { opt(Str) }, optional = true, nullable = true),
            Field("pages", { opt(FactsPages.ADAPTER) }, optional = true, nullable = true),
            Field("touchedFiles", { arr(Str) }, optional = false, nullable = false),
            Field("touchedText", { opt(Str) }, optional = true, nullable = true),
            Field("usage", { opt(UsageFact.ADAPTER) }, optional = false, nullable = true),
            Field("modelText", { opt(Str) }, optional = false, nullable = true),
            Field("modelPick", { opt(Str) }, optional = false, nullable = true),
            Field("projectDir", { opt(Str) }, optional = false, nullable = true),
            Field("cwdShown", { opt(Str) }, optional = true, nullable = true),
            Field("projectName", { opt(Str) }, optional = true, nullable = true),
            Field("agent", { opt(Str) }, optional = false, nullable = true),
            Field("writers", { arr(Int32) }, optional = false, nullable = false),
            Field("writersLine", { opt(Str) }, optional = true, nullable = true),
            Field("forkedLine", { opt(Str) }, optional = true, nullable = true),
            Field("whereLine", { opt(Str) }, optional = true, nullable = true),
            Field("pending", { arr(PendingCall.ADAPTER) }, optional = false, nullable = false),
            Field("lastSay", { opt(LastSay.ADAPTER) }, optional = false, nullable = true),
            Field("retries", { arr(RetryRun.ADAPTER) }, optional = false, nullable = false),
            Field("notices", { arr(NoticeRun.ADAPTER) }, optional = false, nullable = false),
            Field("permissionMode", { opt(Str) }, optional = false, nullable = true),
            Field("permissionModeText", { opt(Str) }, optional = false, nullable = true),
            Field("tokens", { opt(TokenUse.ADAPTER) }, optional = false, nullable = true),
            Field("background", { opt(FactsBackground.ADAPTER) }, optional = false, nullable = true),
            Field("autoAnswer", { opt(Int32) }, optional = false, nullable = true),
            Field("autoAnswerChoices", { arr(AutoChoice.ADAPTER) }, optional = false, nullable = false),
            Field("askEnd", { opt(AskEnd.ADAPTER) }, optional = false, nullable = true),
            Field("mcp", { arr(McpTrouble.ADAPTER) }, optional = false, nullable = false),
            Field("startedBy", { opt(Kin.ADAPTER) }, optional = false, nullable = true),
            Field("children", { arr(Kin.ADAPTER) }, optional = false, nullable = false),
            Field("startedByText", { opt(Str) }, optional = false, nullable = true),
            Field("childrenText", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> FactsReply(a[0] as String?, a[1] as FactsPages?, a[2] as List<String>, a[3] as String?, a[4] as UsageFact?, a[5] as String?, a[6] as String?, a[7] as String?, a[8] as String?, a[9] as String?, a[10] as String?, a[11] as List<Int>, a[12] as String?, a[13] as String?, a[14] as String?, a[15] as List<PendingCall>, a[16] as LastSay?, a[17] as List<RetryRun>, a[18] as List<NoticeRun>, a[19] as String?, a[20] as String?, a[21] as TokenUse?, a[22] as FactsBackground?, a[23] as Int?, a[24] as List<AutoChoice>, a[25] as AskEnd?, a[26] as List<McpTrouble>, a[27] as Kin?, a[28] as List<Kin>, a[29] as String?, a[30] as String?) },
            { v -> arrayOf(v.path, v.pages, v.touchedFiles, v.touchedText, v.usage, v.modelText, v.modelPick, v.projectDir, v.cwdShown, v.projectName, v.agent, v.writers, v.writersLine, v.forkedLine, v.whereLine, v.pending, v.lastSay, v.retries, v.notices, v.permissionMode, v.permissionModeText, v.tokens, v.background, v.autoAnswer, v.autoAnswerChoices, v.askEnd, v.mcp, v.startedBy, v.children, v.startedByText, v.childrenText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FindHit(
    val uuid: String,
    val line: Long,
    val before: String,
    val matched: String,
    val after: String,
    val turn: Long,
    val meta: String,
    val tool: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FindHit> = obj(
            listOf(
            Field("uuid", { Str }, optional = false, nullable = false),
            Field("line", { U64 }, optional = false, nullable = false),
            Field("before", { Str }, optional = false, nullable = false),
            Field("matched", { Str }, optional = false, nullable = false),
            Field("after", { Str }, optional = false, nullable = false),
            Field("turn", { U64 }, optional = false, nullable = false),
            Field("meta", { Str }, optional = false, nullable = false),
            Field("tool", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> FindHit(a[0] as String, a[1] as Long, a[2] as String, a[3] as String, a[4] as String, a[5] as Long, a[6] as String, a[7] as String?) },
            { v -> arrayOf(v.uuid, v.line, v.before, v.matched, v.after, v.turn, v.meta, v.tool) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FoldFail(
    val uuid: String,
    val tool: String?,
    val line: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FoldFail> = obj(
            listOf(
            Field("uuid", { Str }, optional = false, nullable = false),
            Field("tool", { opt(Str) }, optional = false, nullable = true),
            Field("line", { U64 }, optional = false, nullable = false),
            ),
            { a -> FoldFail(a[0] as String, a[1] as String?, a[2] as Long) },
            { v -> arrayOf(v.uuid, v.tool, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FoldSegment(
    val after: String,
    val afterLine: Long,
    val parts: List<TurnPart>,
    val span: TurnSpan,
    val until: String?,
    val untilLine: Long?,
    val phase: TurnPhase,
    val firstFail: FoldFail?,
    val ids: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FoldSegment> = obj(
            listOf(
            Field("after", { Str }, optional = false, nullable = false),
            Field("afterLine", { U64 }, optional = false, nullable = false),
            Field("parts", { arr(TurnPart.ADAPTER) }, optional = false, nullable = false),
            Field("span", { TurnSpan.ADAPTER }, optional = false, nullable = false),
            Field("until", { opt(Str) }, optional = false, nullable = true),
            Field("untilLine", { opt(U64) }, optional = false, nullable = true),
            Field("phase", { TurnPhase.ADAPTER }, optional = false, nullable = false),
            Field("firstFail", { opt(FoldFail.ADAPTER) }, optional = false, nullable = true),
            Field("ids", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> FoldSegment(a[0] as String, a[1] as Long, a[2] as List<TurnPart>, a[3] as TurnSpan, a[4] as String?, a[5] as Long?, a[6] as TurnPhase, a[7] as FoldFail?, a[8] as List<String>) },
            { v -> arrayOf(v.after, v.afterLine, v.parts, v.span, v.until, v.untilLine, v.phase, v.firstFail, v.ids) },
        )
    }
}

enum class FollowLive(val wire: String) {
    SNAPSHOT_ONLY("snapshot_only"),
    STOPPED("stopped"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FollowLive> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FollowRefused(
    val live: FollowLive,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FollowRefused> = obj(
            listOf(
            Field("live", { FollowLive.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FollowRefused(a[0] as FollowLive) },
            { v -> arrayOf(v.live) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FollowReq(
    val ticket: String,
    val terminal: String? = null,
    val sid: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FollowReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("terminal", { opt(Str) }, optional = true, nullable = true),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> FollowReq(a[0] as String, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.ticket, v.terminal, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForkFacts(
    val agent: String,
    val launch: ForkLaunch,
    val turn: Long?,
    val startText: String?,
    val fromText: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForkFacts> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("launch", { ForkLaunch.ADAPTER }, optional = false, nullable = false),
            Field("turn", { opt(U64) }, optional = false, nullable = true),
            Field("startText", { opt(Str) }, optional = false, nullable = true),
            Field("fromText", { Str }, optional = false, nullable = false),
            ),
            { a -> ForkFacts(a[0] as String, a[1] as ForkLaunch, a[2] as Long?, a[3] as String?, a[4] as String) },
            { v -> arrayOf(v.agent, v.launch, v.turn, v.startText, v.fromText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForkFrom(
    val sid: String,
    val uuid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForkFrom> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("uuid", { Str }, optional = false, nullable = false),
            ),
            { a -> ForkFrom(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.sid, v.uuid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForkLaunch(
    val cwd: ForkSlot<String>,
    val account: ForkSlot<String?>,
    val terminal: ForkSlot<ForkTerminal>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForkLaunch> = obj(
            listOf(
            Field("cwd", { ForkSlot.adapter(Str) }, optional = false, nullable = false),
            Field("account", { ForkSlot.adapter(opt(Str)) }, optional = false, nullable = false),
            Field("terminal", { ForkSlot.adapter(ForkTerminal.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ForkLaunch(a[0] as ForkSlot<String>, a[1] as ForkSlot<String?>, a[2] as ForkSlot<ForkTerminal>) },
            { v -> arrayOf(v.cwd, v.account, v.terminal) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForkReq(
    val sid: String,
    val uuid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForkReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("uuid", { Str }, optional = false, nullable = false),
            ),
            { a -> ForkReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.sid, v.uuid) },
        )
    }
}

sealed interface ForkSlot<T> {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Known<T>(
        val value: T,
        val from: ForkWhence,
    ) : ForkSlot<T>, Ordered {
        override val kind: String get() = "known"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unknown<T>(
        val why: ForkWhy,
    ) : ForkSlot<T>, Ordered {
        override val kind: String get() = "unknown"
        override var wireOrder: IntArray? = null
    }

    companion object {
        fun <T> adapter(adT: JsonAdapter<T>): JsonAdapter<ForkSlot<T>> =
            tagged<ForkSlot<T>>(
                "kind",
                listOf(
                Variant("known", ForkSlot.Known::class.java as Class<out ForkSlot<T>>, obj(
                        listOf(
                        Field("kind", { tag("known") }, optional = false, nullable = false),
                        Field("value", { adT }, optional = false, nullable = false),
                        Field("from", { ForkWhence.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> ForkSlot.Known<T>(a[1] as T, a[2] as ForkWhence) },
                        { v -> arrayOf("known", v.value, v.from) },
                    )),
                Variant("unknown", ForkSlot.Unknown::class.java as Class<out ForkSlot<T>>, obj(
                        listOf(
                        Field("kind", { tag("unknown") }, optional = false, nullable = false),
                        Field("why", { ForkWhy.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> ForkSlot.Unknown<T>(a[1] as ForkWhy) },
                        { v -> arrayOf("unknown", v.why) },
                    )),
                ),
            )
    }
}

sealed interface ForkTerminal {
    /** 判别格（`host`）那个词。 */
    val host: String

    @Suppress("UNCHECKED_CAST")
    data class Tmux(
        val terminal: String,
    ) : ForkTerminal, Ordered {
        override val host: String get() = "tmux"
        override var wireOrder: IntArray? = null
    }
    data object None : ForkTerminal {
        override val host: String get() = "none"
    }

    companion object {
        val ADAPTER: JsonAdapter<ForkTerminal> =
            tagged<ForkTerminal>(
                "host",
                listOf(
                Variant("tmux", ForkTerminal.Tmux::class.java, obj(
                        listOf(
                        Field("host", { tag("tmux") }, optional = false, nullable = false),
                        Field("terminal", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ForkTerminal.Tmux(a[1] as String) },
                        { v -> arrayOf("tmux", v.terminal) },
                    )),
                Variant("none", ForkTerminal.None::class.java, obj(
                        listOf(
                        Field("host", { tag("none") }, optional = false, nullable = false),
                        ),
                        { ForkTerminal.None },
                        { arrayOf("none") },
                    )),
                ),
            )
    }
}

enum class ForkWhence(val wire: String) {
    RECORD("record"),
    PROCESS("process"),
    TERMINAL_LIST("terminal_list"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ForkWhence> = enumOf(entries) { it.wire }
    }
}

enum class ForkWhy(val wire: String) {
    EXITED("exited"),
    NO_CWD("no_cwd"),
    LIVE_NO_ACCOUNT("live_no_account"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ForkWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Forked(
    val sessionId: String,
    val jsonlPath: String,
    val launch: ForkLaunch,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Forked> = obj(
            listOf(
            Field("sessionId", { Str }, optional = false, nullable = false),
            Field("jsonlPath", { Str }, optional = false, nullable = false),
            Field("launch", { ForkLaunch.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Forked(a[0] as String, a[1] as String, a[2] as ForkLaunch) },
            { v -> arrayOf(v.sessionId, v.jsonlPath, v.launch) },
        )
    }
}

sealed interface FrontAct {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Connect : FrontAct {
        override val kind: String get() = "connect"
    }
    data object OpenInTerminal : FrontAct {
        override val kind: String get() = "open-in-terminal"
    }
    data object OpenHere : FrontAct {
        override val kind: String get() = "open-here"
    }
    @Suppress("UNCHECKED_CAST")
    data class Copy(
        val detail: String,
    ) : FrontAct, Ordered {
        override val kind: String get() = "copy"
        override var wireOrder: IntArray? = null
    }
    data object Update : FrontAct {
        override val kind: String get() = "update"
    }
    data object Retry : FrontAct {
        override val kind: String get() = "retry"
    }
    data object Reconnect : FrontAct {
        override val kind: String get() = "reconnect"
    }

    companion object {
        val ADAPTER: JsonAdapter<FrontAct> =
            tagged<FrontAct>(
                "kind",
                listOf(
                Variant("connect", FrontAct.Connect::class.java, obj(
                        listOf(
                        Field("kind", { tag("connect") }, optional = false, nullable = false),
                        ),
                        { FrontAct.Connect },
                        { arrayOf("connect") },
                    )),
                Variant("open-in-terminal", FrontAct.OpenInTerminal::class.java, obj(
                        listOf(
                        Field("kind", { tag("open-in-terminal") }, optional = false, nullable = false),
                        ),
                        { FrontAct.OpenInTerminal },
                        { arrayOf("open-in-terminal") },
                    )),
                Variant("open-here", FrontAct.OpenHere::class.java, obj(
                        listOf(
                        Field("kind", { tag("open-here") }, optional = false, nullable = false),
                        ),
                        { FrontAct.OpenHere },
                        { arrayOf("open-here") },
                    )),
                Variant("copy", FrontAct.Copy::class.java, obj(
                        listOf(
                        Field("kind", { tag("copy") }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> FrontAct.Copy(a[1] as String) },
                        { v -> arrayOf("copy", v.detail) },
                    )),
                Variant("update", FrontAct.Update::class.java, obj(
                        listOf(
                        Field("kind", { tag("update") }, optional = false, nullable = false),
                        ),
                        { FrontAct.Update },
                        { arrayOf("update") },
                    )),
                Variant("retry", FrontAct.Retry::class.java, obj(
                        listOf(
                        Field("kind", { tag("retry") }, optional = false, nullable = false),
                        ),
                        { FrontAct.Retry },
                        { arrayOf("retry") },
                    )),
                Variant("reconnect", FrontAct.Reconnect::class.java, obj(
                        listOf(
                        Field("kind", { tag("reconnect") }, optional = false, nullable = false),
                        ),
                        { FrontAct.Reconnect },
                        { arrayOf("reconnect") },
                    )),
                ),
            )
    }
}

enum class FrontCode(val wire: String) {
    GONE("gone"),
    UNCLEAR("unclear"),
    REFUSED("refused"),
    NO_WINDOW("no-window"),
    DESKTOP_WONT_SWITCH("desktop-wont-switch"),
    UNSUPPORTED("unsupported"),
    SEVERAL_UNREGISTERED("several-unregistered"),
    SEVERAL_CONSOLE("several-console"),
    SEVERAL_ELEVATED("several-elevated"),
    SEVERAL_FOREIGN("several-foreign"),
    TAB_TITLE_IGNORED("tab-title-ignored"),
    TAB_NO_UIA("tab-no-uia"),
    TAB_ELEVATED("tab-elevated"),
    TAB_NO_CONSOLE("tab-no-console"),
    TIMED_OUT("timed-out"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FrontCode> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FrontFace(
    val title: String,
    val body: String,
    val hint: String? = null,
    val tone: Tone,
    val acts: List<FrontAct>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FrontFace> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("body", { Str }, optional = false, nullable = false),
            Field("hint", { opt(Str) }, optional = true, nullable = true),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("acts", { arr(FrontAct.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> FrontFace(a[0] as String, a[1] as String, a[2] as String?, a[3] as Tone, a[4] as List<FrontAct>) },
            { v -> arrayOf(v.title, v.body, v.hint, v.tone, v.acts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupCan(
    val rename: Allow,
    val dissolve: Allow,
    val nest: Allow,
    val top: Allow? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupCan> = obj(
            listOf(
            Field("rename", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("dissolve", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("nest", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("top", { opt(Allow.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> GroupCan(a[0] as Allow, a[1] as Allow, a[2] as Allow, a[3] as Allow?) },
            { v -> arrayOf(v.rename, v.dissolve, v.nest, v.top) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupCount(
    val dot: SessionDot,
    val n: Int,
    val word: String,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupCount> = obj(
            listOf(
            Field("dot", { SessionDot.ADAPTER }, optional = false, nullable = false),
            Field("n", { Int32 }, optional = false, nullable = false),
            Field("word", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> GroupCount(a[0] as SessionDot, a[1] as Int, a[2] as String, a[3] as String) },
            { v -> arrayOf(v.dot, v.n, v.word, v.text) },
        )
    }
}

enum class GroupKind(val wire: String) {
    USER("user"),
    HIDDEN("hidden"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<GroupKind> = enumOf(entries) { it.wire }
    }
}

sealed interface GroupKnown {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    data object Now : GroupKnown {
        override val `is`: String get() = "now"
    }
    @Suppress("UNCHECKED_CAST")
    data class Before(
        val at: String,
    ) : GroupKnown, Ordered {
        override val `is`: String get() = "before"
        override var wireOrder: IntArray? = null
    }
    data object Unknown : GroupKnown {
        override val `is`: String get() = "unknown"
    }

    companion object {
        val ADAPTER: JsonAdapter<GroupKnown> =
            tagged<GroupKnown>(
                "is",
                listOf(
                Variant("now", GroupKnown.Now::class.java, obj(
                        listOf(
                        Field("is", { tag("now") }, optional = false, nullable = false),
                        ),
                        { GroupKnown.Now },
                        { arrayOf("now") },
                    )),
                Variant("before", GroupKnown.Before::class.java, obj(
                        listOf(
                        Field("is", { tag("before") }, optional = false, nullable = false),
                        Field("at", { Str }, optional = false, nullable = false),
                        ),
                        { a -> GroupKnown.Before(a[1] as String) },
                        { v -> arrayOf("before", v.at) },
                    )),
                Variant("unknown", GroupKnown.Unknown::class.java, obj(
                        listOf(
                        Field("is", { tag("unknown") }, optional = false, nullable = false),
                        ),
                        { GroupKnown.Unknown },
                        { arrayOf("unknown") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupMember(
    val origin: String,
    val sid: String,
    val pinned: Boolean,
    val face: SessionFace,
    val facts: MemberFacts,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupMember> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("pinned", { Bool }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("facts", { MemberFacts.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> GroupMember(a[0] as String, a[1] as String, a[2] as Boolean, a[3] as SessionFace, a[4] as MemberFacts) },
            { v -> arrayOf(v.origin, v.sid, v.pinned, v.face, v.facts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupMissed(
    val origin: String,
    val unsure: Boolean,
    val why: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupMissed> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("unsure", { Bool }, optional = false, nullable = false),
            Field("why", { Str }, optional = false, nullable = false),
            ),
            { a -> GroupMissed(a[0] as String, a[1] as Boolean, a[2] as String) },
            { v -> arrayOf(v.origin, v.unsure, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupRead(
    val id: String,
    val kind: GroupKind,
    val can: GroupCan,
    val name: String?,
    val title: String,
    val made: Long?,
    val named: Long?,
    val known: GroupKnown,
    val parent: String? = null,
    val depth: Int,
    val into: List<String>,
    val members: List<GroupMember>,
    val counts: List<GroupCount>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupRead> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("kind", { GroupKind.ADAPTER }, optional = false, nullable = false),
            Field("can", { GroupCan.ADAPTER }, optional = false, nullable = false),
            Field("name", { opt(Str) }, optional = false, nullable = true),
            Field("title", { Str }, optional = false, nullable = false),
            Field("made", { opt(Lng) }, optional = false, nullable = true),
            Field("named", { opt(Lng) }, optional = false, nullable = true),
            Field("known", { GroupKnown.ADAPTER }, optional = false, nullable = false),
            Field("parent", { opt(Str) }, optional = true, nullable = true),
            Field("depth", { Int32 }, optional = false, nullable = false),
            Field("into", { arr(Str) }, optional = false, nullable = false),
            Field("members", { arr(GroupMember.ADAPTER) }, optional = false, nullable = false),
            Field("counts", { arr(GroupCount.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> GroupRead(a[0] as String, a[1] as GroupKind, a[2] as GroupCan, a[3] as String?, a[4] as String, a[5] as Long?, a[6] as Long?, a[7] as GroupKnown, a[8] as String?, a[9] as Int, a[10] as List<String>, a[11] as List<GroupMember>, a[12] as List<GroupCount>) },
            { v -> arrayOf(v.id, v.kind, v.can, v.name, v.title, v.made, v.named, v.known, v.parent, v.depth, v.into, v.members, v.counts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupRef(
    val id: String,
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupRef> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> GroupRef(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupsHere(
    val groups: List<HereGroup>,
    val members: List<HereMember>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupsHere> = obj(
            listOf(
            Field("groups", { arr(HereGroup.ADAPTER) }, optional = false, nullable = false),
            Field("members", { arr(HereMember.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> GroupsHere(a[0] as List<HereGroup>, a[1] as List<HereMember>) },
            { v -> arrayOf(v.groups, v.members) },
        )
    }
}

sealed interface GroupsHereWriteReq {
    /** 判别格（`op`）那个词。 */
    val op: String

    @Suppress("UNCHECKED_CAST")
    data class Rename(
        val id: String,
        val name: String,
    ) : GroupsHereWriteReq, Ordered {
        override val op: String get() = "rename"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Dissolve(
        val id: String,
    ) : GroupsHereWriteReq, Ordered {
        override val op: String get() = "dissolve"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Nest(
        val id: String,
        val chain: List<HereGroup>,
    ) : GroupsHereWriteReq, Ordered {
        override val op: String get() = "nest"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Place(
        val items: List<Placed>,
        val chain: List<HereGroup>,
    ) : GroupsHereWriteReq, Ordered {
        override val op: String get() = "place"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Dismiss(
        val sids: List<String>,
    ) : GroupsHereWriteReq, Ordered {
        override val op: String get() = "dismiss"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<GroupsHereWriteReq> =
            tagged<GroupsHereWriteReq>(
                "op",
                listOf(
                Variant("rename", GroupsHereWriteReq.Rename::class.java, obj(
                        listOf(
                        Field("op", { tag("rename") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> GroupsHereWriteReq.Rename(a[1] as String, a[2] as String) },
                        { v -> arrayOf("rename", v.id, v.name) },
                    )),
                Variant("dissolve", GroupsHereWriteReq.Dissolve::class.java, obj(
                        listOf(
                        Field("op", { tag("dissolve") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        ),
                        { a -> GroupsHereWriteReq.Dissolve(a[1] as String) },
                        { v -> arrayOf("dissolve", v.id) },
                    )),
                Variant("nest", GroupsHereWriteReq.Nest::class.java, obj(
                        listOf(
                        Field("op", { tag("nest") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("chain", { arr(HereGroup.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> GroupsHereWriteReq.Nest(a[1] as String, a[2] as List<HereGroup>) },
                        { v -> arrayOf("nest", v.id, v.chain) },
                    )),
                Variant("place", GroupsHereWriteReq.Place::class.java, obj(
                        listOf(
                        Field("op", { tag("place") }, optional = false, nullable = false),
                        Field("items", { arr(Placed.ADAPTER) }, optional = false, nullable = false),
                        Field("chain", { arr(HereGroup.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> GroupsHereWriteReq.Place(a[1] as List<Placed>, a[2] as List<HereGroup>) },
                        { v -> arrayOf("place", v.items, v.chain) },
                    )),
                Variant("dismiss", GroupsHereWriteReq.Dismiss::class.java, obj(
                        listOf(
                        Field("op", { tag("dismiss") }, optional = false, nullable = false),
                        Field("sids", { arr(Str) }, optional = false, nullable = false),
                        ),
                        { a -> GroupsHereWriteReq.Dismiss(a[1] as List<String>) },
                        { v -> arrayOf("dismiss", v.sids) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupsHereWritten(
    val undo: List<SessionsBatchReq>,
    val named: Long? = null,
    val parentRev: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupsHereWritten> = obj(
            listOf(
            Field("undo", { arr(SessionsBatchReq.ADAPTER) }, optional = false, nullable = false),
            Field("named", { opt(Lng) }, optional = true, nullable = true),
            Field("parentRev", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> GroupsHereWritten(a[0] as List<SessionsBatchReq>, a[1] as Long?, a[2] as Int?) },
            { v -> arrayOf(v.undo, v.named, v.parentRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupsMachine(
    val origin: String,
    val read: HistoryMachineRead,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupsMachine> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("read", { HistoryMachineRead.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> GroupsMachine(a[0] as String, a[1] as HistoryMachineRead) },
            { v -> arrayOf(v.origin, v.read) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GroupsRead(
    val groups: List<GroupRead>,
    val pinned: List<GroupMember>,
    val machines: List<GroupsMachine>,
    val bar: List<BarRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GroupsRead> = obj(
            listOf(
            Field("groups", { arr(GroupRead.ADAPTER) }, optional = false, nullable = false),
            Field("pinned", { arr(GroupMember.ADAPTER) }, optional = false, nullable = false),
            Field("machines", { arr(GroupsMachine.ADAPTER) }, optional = false, nullable = false),
            Field("bar", { arr(BarRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> GroupsRead(a[0] as List<GroupRead>, a[1] as List<GroupMember>, a[2] as List<GroupsMachine>, a[3] as List<BarRow>) },
            { v -> arrayOf(v.groups, v.pinned, v.machines, v.bar) },
        )
    }
}

data object GroupsReadReq {
    val ADAPTER: JsonAdapter<GroupsReadReq> = obj(emptyList(), { GroupsReadReq }, { emptyArray() })
}

sealed interface GroupsWriteReq {
    /** 判别格（`op`）那个词。 */
    val op: String

    @Suppress("UNCHECKED_CAST")
    data class Make(
        val name: String,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "make"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class MakeFor(
        val items: List<SessionItem>,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "make_for"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Rename(
        val id: String,
        val name: String,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "rename"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Dissolve(
        val id: String,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "dissolve"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Nest(
        val id: String,
        val into: String? = null,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "nest"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class BarMove(
        val what: BarWhat,
        val to: BarTo,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "bar_move"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Dismiss(
        val items: List<SessionItem>,
    ) : GroupsWriteReq, Ordered {
        override val op: String get() = "dismiss"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<GroupsWriteReq> =
            tagged<GroupsWriteReq>(
                "op",
                listOf(
                Variant("make", GroupsWriteReq.Make::class.java, obj(
                        listOf(
                        Field("op", { tag("make") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> GroupsWriteReq.Make(a[1] as String) },
                        { v -> arrayOf("make", v.name) },
                    )),
                Variant("make_for", GroupsWriteReq.MakeFor::class.java, obj(
                        listOf(
                        Field("op", { tag("make_for") }, optional = false, nullable = false),
                        Field("items", { arr(SessionItem.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> GroupsWriteReq.MakeFor(a[1] as List<SessionItem>) },
                        { v -> arrayOf("make_for", v.items) },
                    )),
                Variant("rename", GroupsWriteReq.Rename::class.java, obj(
                        listOf(
                        Field("op", { tag("rename") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> GroupsWriteReq.Rename(a[1] as String, a[2] as String) },
                        { v -> arrayOf("rename", v.id, v.name) },
                    )),
                Variant("dissolve", GroupsWriteReq.Dissolve::class.java, obj(
                        listOf(
                        Field("op", { tag("dissolve") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        ),
                        { a -> GroupsWriteReq.Dissolve(a[1] as String) },
                        { v -> arrayOf("dissolve", v.id) },
                    )),
                Variant("nest", GroupsWriteReq.Nest::class.java, obj(
                        listOf(
                        Field("op", { tag("nest") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("into", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> GroupsWriteReq.Nest(a[1] as String, a[2] as String?) },
                        { v -> arrayOf("nest", v.id, v.into) },
                    )),
                Variant("bar_move", GroupsWriteReq.BarMove::class.java, obj(
                        listOf(
                        Field("op", { tag("bar_move") }, optional = false, nullable = false),
                        Field("what", { BarWhat.ADAPTER }, optional = false, nullable = false),
                        Field("to", { BarTo.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> GroupsWriteReq.BarMove(a[1] as BarWhat, a[2] as BarTo) },
                        { v -> arrayOf("bar_move", v.what, v.to) },
                    )),
                Variant("dismiss", GroupsWriteReq.Dismiss::class.java, obj(
                        listOf(
                        Field("op", { tag("dismiss") }, optional = false, nullable = false),
                        Field("items", { arr(SessionItem.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> GroupsWriteReq.Dismiss(a[1] as List<SessionItem>) },
                        { v -> arrayOf("dismiss", v.items) },
                    )),
                ),
            )
    }
}

sealed interface GroupsWritten {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    @Suppress("UNCHECKED_CAST")
    data class Made(
        val id: String,
        val name: String,
        val made: Long,
        val named: Long,
        val nameRev: Long? = null,
        val parent: String? = null,
        val parented: Long? = null,
        val parentRev: Long? = null,
    ) : GroupsWritten, Ordered {
        override val `is`: String get() = "made"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Sent(
        val id: String,
        val missed: List<GroupMissed>,
        val undo: List<SessionsBatchReq>,
        val regroup: List<GroupsWriteReq>? = null,
    ) : GroupsWritten, Ordered {
        override val `is`: String get() = "sent"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Placed(
        val missed: List<GroupMissed>,
        val made: HereGroup? = null,
    ) : GroupsWritten, Ordered {
        override val `is`: String get() = "placed"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<GroupsWritten> =
            tagged<GroupsWritten>(
                "is",
                listOf(
                Variant("made", GroupsWritten.Made::class.java, obj(
                        listOf(
                        Field("is", { tag("made") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("made", { Lng }, optional = false, nullable = false),
                        Field("named", { Lng }, optional = false, nullable = false),
                        Field("nameRev", { opt(Lng) }, optional = true, nullable = true),
                        Field("parent", { opt(Str) }, optional = true, nullable = true),
                        Field("parented", { opt(Lng) }, optional = true, nullable = true),
                        Field("parentRev", { opt(Lng) }, optional = true, nullable = true),
                        ),
                        { a -> GroupsWritten.Made(a[1] as String, a[2] as String, a[3] as Long, a[4] as Long, a[5] as Long?, a[6] as String?, a[7] as Long?, a[8] as Long?) },
                        { v -> arrayOf("made", v.id, v.name, v.made, v.named, v.nameRev, v.parent, v.parented, v.parentRev) },
                    )),
                Variant("sent", GroupsWritten.Sent::class.java, obj(
                        listOf(
                        Field("is", { tag("sent") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("missed", { arr(GroupMissed.ADAPTER) }, optional = false, nullable = false),
                        Field("undo", { arr(SessionsBatchReq.ADAPTER) }, optional = false, nullable = false),
                        Field("regroup", { opt(arr(GroupsWriteReq.ADAPTER)) }, optional = true, nullable = true),
                        ),
                        { a -> GroupsWritten.Sent(a[1] as String, a[2] as List<GroupMissed>, a[3] as List<SessionsBatchReq>, a[4] as List<GroupsWriteReq>?) },
                        { v -> arrayOf("sent", v.id, v.missed, v.undo, v.regroup) },
                    )),
                Variant("placed", GroupsWritten.Placed::class.java, obj(
                        listOf(
                        Field("is", { tag("placed") }, optional = false, nullable = false),
                        Field("missed", { arr(GroupMissed.ADAPTER) }, optional = false, nullable = false),
                        Field("made", { opt(HereGroup.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> GroupsWritten.Placed(a[1] as List<GroupMissed>, a[2] as HereGroup?) },
                        { v -> arrayOf("placed", v.missed, v.made) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class Held(
    val path: String,
    val next: Long,
    val nextByte: Long,
    val mark: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Held> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("next", { U64 }, optional = false, nullable = false),
            Field("next_byte", { U64 }, optional = false, nullable = false),
            Field("mark", { Str }, optional = false, nullable = false),
            ),
            { a -> Held(a[0] as String, a[1] as Long, a[2] as Long, a[3] as String) },
            { v -> arrayOf(v.path, v.next, v.nextByte, v.mark) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HereGroup(
    val id: String,
    val name: String,
    val made: Long,
    val named: Long,
    val nameRev: Int? = null,
    val parent: String? = null,
    val parented: Long? = null,
    val parentRev: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HereGroup> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("made", { Lng }, optional = false, nullable = false),
            Field("named", { Lng }, optional = false, nullable = false),
            Field("nameRev", { opt(Int32) }, optional = true, nullable = true),
            Field("parent", { opt(Str) }, optional = true, nullable = true),
            Field("parented", { opt(Lng) }, optional = true, nullable = true),
            Field("parentRev", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> HereGroup(a[0] as String, a[1] as String, a[2] as Long, a[3] as Long, a[4] as Int?, a[5] as String?, a[6] as Long?, a[7] as Int?) },
            { v -> arrayOf(v.id, v.name, v.made, v.named, v.nameRev, v.parent, v.parented, v.parentRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HereMember(
    val sid: String,
    val groups: List<String>,
    val pinned: Boolean,
    val face: SessionFace,
    val facts: MemberFacts,
    val rank: String? = null,
    val started: Long? = null,
    val bar: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HereMember> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("groups", { arr(Str) }, optional = false, nullable = false),
            Field("pinned", { Bool }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("facts", { MemberFacts.ADAPTER }, optional = false, nullable = false),
            Field("rank", { opt(Str) }, optional = true, nullable = true),
            Field("started", { opt(Lng) }, optional = true, nullable = true),
            Field("bar", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> HereMember(a[0] as String, a[1] as List<String>, a[2] as Boolean, a[3] as SessionFace, a[4] as MemberFacts, a[5] as String?, a[6] as Long?, a[7] as Boolean?) },
            { v -> arrayOf(v.sid, v.groups, v.pinned, v.face, v.facts, v.rank, v.started, v.bar) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Hidden(
    val by: HiddenBy,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Hidden> = obj(
            listOf(
            Field("by", { HiddenBy.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> Hidden(a[0] as HiddenBy, a[1] as String) },
            { v -> arrayOf(v.by, v.said) },
        )
    }
}

enum class HiddenBy(val wire: String) {
    SELF("self"),
    ALIAS("alias"),
    LAUNCH("launch"),
    ONCE("once"),
    CHILD("child"),
    BG("bg"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<HiddenBy> = enumOf(entries) { it.wire }
    }
}

enum class Hide(val wire: String) {
    ON("on"),
    OFF("off"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Hide> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryBrowseHead(
    val machines: List<HistoryMachine>,
    val grouped: Long,
    val sections: List<HistorySection>,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryBrowseHead> = obj(
            listOf(
            Field("machines", { arr(HistoryMachine.ADAPTER) }, optional = false, nullable = false),
            Field("grouped", { U64 }, optional = false, nullable = false),
            Field("sections", { arr(HistorySection.ADAPTER) }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryBrowseHead(a[0] as List<HistoryMachine>, a[1] as Long, a[2] as List<HistorySection>, a[3] as String) },
            { v -> arrayOf(v.machines, v.grouped, v.sections, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryBrowseReq(
    val here: Boolean,
    val remotes: List<String>,
    val fresh: List<String>,
    val query: String? = null,
    val sort: HistorySort? = null,
    val withinDays: Long? = null,
    val hidden: Boolean? = null,
    val by: HistoryBy,
    val groups: HistoryFold,
    val forks: List<HistoryRowId>,
    val range: SyncRange,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryBrowseReq> = obj(
            listOf(
            Field("here", { Bool }, optional = false, nullable = false),
            Field("remotes", { arr(Str) }, optional = false, nullable = false),
            Field("fresh", { arr(Str) }, optional = false, nullable = false),
            Field("query", { opt(Str) }, optional = true, nullable = true),
            Field("sort", { opt(HistorySort.ADAPTER) }, optional = true, nullable = true),
            Field("within_days", { opt(U64) }, optional = true, nullable = true),
            Field("hidden", { opt(Bool) }, optional = true, nullable = true),
            Field("by", { HistoryBy.ADAPTER }, optional = false, nullable = false),
            Field("groups", { HistoryFold.ADAPTER }, optional = false, nullable = false),
            Field("forks", { arr(HistoryRowId.ADAPTER) }, optional = false, nullable = false),
            Field("range", { SyncRange.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> HistoryBrowseReq(a[0] as Boolean, a[1] as List<String>, a[2] as List<String>, a[3] as String?, a[4] as HistorySort?, a[5] as Long?, a[6] as Boolean?, a[7] as HistoryBy, a[8] as HistoryFold, a[9] as List<HistoryRowId>, a[10] as SyncRange) },
            { v -> arrayOf(v.here, v.remotes, v.fresh, v.query, v.sort, v.withinDays, v.hidden, v.by, v.groups, v.forks, v.range) },
        )
    }
}

enum class HistoryBy(val wire: String) {
    TIME("time"),
    PROJECT("project"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<HistoryBy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryFailedDir(
    val agent: String,
    val projectDir: String,
    val error: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryFailedDir> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("projectDir", { Str }, optional = false, nullable = false),
            Field("error", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryFailedDir(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.agent, v.projectDir, v.error) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryFind(
    val total: Long,
    val hits: List<FindHit>,
    val head: String,
    val widen: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryFind> = obj(
            listOf(
            Field("total", { U64 }, optional = false, nullable = false),
            Field("hits", { arr(FindHit.ADAPTER) }, optional = false, nullable = false),
            Field("head", { Str }, optional = false, nullable = false),
            Field("widen", { Bool }, optional = false, nullable = false),
            ),
            { a -> HistoryFind(a[0] as Long, a[1] as List<FindHit>, a[2] as String, a[3] as Boolean) },
            { v -> arrayOf(v.total, v.hits, v.head, v.widen) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryFindReq(
    val path: String,
    val query: String,
    val includeTools: Boolean? = null,
    val scope: SearchScope? = null,
    val limit: Long? = null,
    val skip: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryFindReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("query", { Str }, optional = false, nullable = false),
            Field("include_tools", { opt(Bool) }, optional = true, nullable = true),
            Field("scope", { opt(SearchScope.ADAPTER) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("skip", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryFindReq(a[0] as String, a[1] as String, a[2] as Boolean?, a[3] as SearchScope?, a[4] as Long?, a[5] as Long?) },
            { v -> arrayOf(v.path, v.query, v.includeTools, v.scope, v.limit, v.skip) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryFold(
    val open: Boolean,
    val except: List<HistoryGroupId>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryFold> = obj(
            listOf(
            Field("open", { Bool }, optional = false, nullable = false),
            Field("except", { arr(HistoryGroupId.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> HistoryFold(a[0] as Boolean, a[1] as List<HistoryGroupId>) },
            { v -> arrayOf(v.open, v.except) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryGroup(
    val key: String,
    val agent: String? = null,
    val projectName: String,
    val projectPath: String,
    val projectDir: String,
    val count: Long,
    val countText: String,
    val hasLive: Boolean?,
    val starred: Boolean,
    val atText: String?,
    val order: Long,
    val failed: String?,
    val origin: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryGroup> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("projectName", { Str }, optional = false, nullable = false),
            Field("projectPath", { Str }, optional = false, nullable = false),
            Field("projectDir", { Str }, optional = false, nullable = false),
            Field("count", { U64 }, optional = false, nullable = false),
            Field("countText", { Str }, optional = false, nullable = false),
            Field("hasLive", { opt(Bool) }, optional = false, nullable = true),
            Field("starred", { Bool }, optional = false, nullable = false),
            Field("atText", { opt(Str) }, optional = false, nullable = true),
            Field("order", { Lng }, optional = false, nullable = false),
            Field("failed", { opt(Str) }, optional = false, nullable = true),
            Field("origin", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryGroup(a[0] as String, a[1] as String?, a[2] as String, a[3] as String, a[4] as String, a[5] as Long, a[6] as String, a[7] as Boolean?, a[8] as Boolean, a[9] as String?, a[10] as Long, a[11] as String?, a[12] as String) },
            { v -> arrayOf(v.key, v.agent, v.projectName, v.projectPath, v.projectDir, v.count, v.countText, v.hasLive, v.starred, v.atText, v.order, v.failed, v.origin) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryGroupId(
    val origin: String,
    val key: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryGroupId> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryGroupId(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.origin, v.key) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryHead(
    val groups: List<HistoryGroup>,
    val notice: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryHead> = obj(
            listOf(
            Field("groups", { arr(HistoryGroup.ADAPTER) }, optional = false, nullable = false),
            Field("notice", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> HistoryHead(a[0] as List<HistoryGroup>, a[1] as String?) },
            { v -> arrayOf(v.groups, v.notice) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryImage(
    val mediaType: String,
    val data: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryImage> = obj(
            listOf(
            Field("mediaType", { Str }, optional = false, nullable = false),
            Field("data", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryImage(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.mediaType, v.data) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryImageReq(
    val path: String,
    val at: Long,
    val n: Int,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryImageReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("at", { U64 }, optional = false, nullable = false),
            Field("n", { Int32 }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryImageReq(a[0] as String, a[1] as Long, a[2] as Int, a[3] as String) },
            { v -> arrayOf(v.path, v.at, v.n, v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryIndex(
    val from: Long,
    val end: Long,
    val next: Long?,
    val count: Long,
    val classes: List<RecordClass>,
    val draws: List<Draw>,
    val o: List<Long>,
    val n: List<Long>,
    val t: List<Long>,
    val dr: List<Long>,
    val fd: List<Int>,
    val body: IndexBody,
    val hu: List<Long>,
    val inputs: IndexInputs,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryIndex> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            Field("next", { opt(U64) }, optional = false, nullable = true),
            Field("count", { Lng }, optional = false, nullable = false),
            Field("classes", { arr(RecordClass.ADAPTER) }, optional = false, nullable = false),
            Field("draws", { arr(Draw.ADAPTER) }, optional = false, nullable = false),
            Field("o", { arr(U64) }, optional = false, nullable = false),
            Field("n", { arr(U64) }, optional = false, nullable = false),
            Field("t", { arr(Lng) }, optional = false, nullable = false),
            Field("dr", { arr(Lng) }, optional = false, nullable = false),
            Field("fd", { arr(Int32) }, optional = false, nullable = false),
            Field("body", { IndexBody.ADAPTER }, optional = false, nullable = false),
            Field("hu", { arr(U64) }, optional = false, nullable = false),
            Field("inputs", { IndexInputs.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> HistoryIndex(a[0] as Long, a[1] as Long, a[2] as Long?, a[3] as Long, a[4] as List<RecordClass>, a[5] as List<Draw>, a[6] as List<Long>, a[7] as List<Long>, a[8] as List<Long>, a[9] as List<Long>, a[10] as List<Int>, a[11] as IndexBody, a[12] as List<Long>, a[13] as IndexInputs) },
            { v -> arrayOf(v.from, v.end, v.next, v.count, v.classes, v.draws, v.o, v.n, v.t, v.dr, v.fd, v.body, v.hu, v.inputs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryIndexReq(
    val path: String,
    val offset: Long? = null,
    val until: Long? = null,
    val limit: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryIndexReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("offset", { opt(U64) }, optional = true, nullable = true),
            Field("until", { opt(U64) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryIndexReq(a[0] as String, a[1] as Long?, a[2] as Long?, a[3] as Long?) },
            { v -> arrayOf(v.path, v.offset, v.until, v.limit) },
        )
    }
}

sealed interface HistoryLine {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Group(
        val group: HistoryGroup,
        val open: Boolean,
    ) : HistoryLine, Ordered {
        override val kind: String get() = "group"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Row(
        val row: HistoryRow,
        val child: Boolean,
        val forks: Int,
        val forksOpen: Boolean,
        val orphan: Boolean,
        val forksText: String?,
    ) : HistoryLine, Ordered {
        override val kind: String get() = "row"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<HistoryLine> =
            tagged<HistoryLine>(
                "kind",
                listOf(
                Variant("group", HistoryLine.Group::class.java, obj(
                        listOf(
                        Field("kind", { tag("group") }, optional = false, nullable = false),
                        Field("group", { HistoryGroup.ADAPTER }, optional = false, nullable = false),
                        Field("open", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> HistoryLine.Group(a[1] as HistoryGroup, a[2] as Boolean) },
                        { v -> arrayOf("group", v.group, v.open) },
                    )),
                Variant("row", HistoryLine.Row::class.java, obj(
                        listOf(
                        Field("kind", { tag("row") }, optional = false, nullable = false),
                        Field("row", { HistoryRow.ADAPTER }, optional = false, nullable = false),
                        Field("child", { Bool }, optional = false, nullable = false),
                        Field("forks", { Int32 }, optional = false, nullable = false),
                        Field("forksOpen", { Bool }, optional = false, nullable = false),
                        Field("orphan", { Bool }, optional = false, nullable = false),
                        Field("forksText", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> HistoryLine.Row(a[1] as HistoryRow, a[2] as Boolean, a[3] as Int, a[4] as Boolean, a[5] as Boolean, a[6] as String?) },
                        { v -> arrayOf("row", v.row, v.child, v.forks, v.forksOpen, v.orphan, v.forksText) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryLines(
    val from: Long,
    val next: Long,
    val eof: Boolean,
    val end: Long,
    val lines: List<RecordLine>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryLines> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("next", { U64 }, optional = false, nullable = false),
            Field("eof", { Bool }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            Field("lines", { arr(RecordLine.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> HistoryLines(a[0] as Long, a[1] as Long, a[2] as Boolean, a[3] as Long, a[4] as List<RecordLine>) },
            { v -> arrayOf(v.from, v.next, v.eof, v.end, v.lines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryLinesReq(
    val path: String,
    val from: Long? = null,
    val until: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryLinesReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("from", { opt(U64) }, optional = true, nullable = true),
            Field("until", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryLinesReq(a[0] as String, a[1] as Long?, a[2] as Long?) },
            { v -> arrayOf(v.path, v.from, v.until) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryListReq(
    val origin: String,
    val sid: String? = null,
    val query: String? = null,
    val sort: HistorySort? = null,
    val withinDays: Long? = null,
    val hidden: Boolean? = null,
    val held: String? = null,
    val range: SyncRange? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryListReq> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            Field("query", { opt(Str) }, optional = true, nullable = true),
            Field("sort", { opt(HistorySort.ADAPTER) }, optional = true, nullable = true),
            Field("within_days", { opt(U64) }, optional = true, nullable = true),
            Field("hidden", { opt(Bool) }, optional = true, nullable = true),
            Field("held", { opt(Str) }, optional = true, nullable = true),
            Field("range", { opt(SyncRange.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> HistoryListReq(a[0] as String, a[1] as String?, a[2] as String?, a[3] as HistorySort?, a[4] as Long?, a[5] as Boolean?, a[6] as String?, a[7] as SyncRange?) },
            { v -> arrayOf(v.origin, v.sid, v.query, v.sort, v.withinDays, v.hidden, v.held, v.range) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryListingHead(
    val failed: List<HistoryFailedDir>,
    val annotations: Map<String, Entry>?,
    val annotationsNotice: String?,
    val rules: Rules,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryListingHead> = obj(
            listOf(
            Field("failed", { arr(HistoryFailedDir.ADAPTER) }, optional = false, nullable = false),
            Field("annotations", { opt(dict(Entry.ADAPTER)) }, optional = false, nullable = true),
            Field("annotationsNotice", { opt(Str) }, optional = false, nullable = true),
            Field("rules", { Rules.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> HistoryListingHead(a[0] as List<HistoryFailedDir>, a[1] as Map<String, Entry>?, a[2] as String?, a[3] as Rules) },
            { v -> arrayOf(v.failed, v.annotations, v.annotationsNotice, v.rules) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryListingReq(
    val held: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryListingReq> = obj(
            listOf(
            Field("held", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> HistoryListingReq(a[0] as String?) },
            { v -> arrayOf(v.held) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryMachine(
    val origin: String,
    val total: Int,
    val read: HistoryMachineRead,
    val seen: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryMachine> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("total", { Int32 }, optional = false, nullable = false),
            Field("read", { HistoryMachineRead.ADAPTER }, optional = false, nullable = false),
            Field("seen", { opt(Lng) }, optional = true, nullable = true),
            ),
            { a -> HistoryMachine(a[0] as String, a[1] as Int, a[2] as HistoryMachineRead, a[3] as Long?) },
            { v -> arrayOf(v.origin, v.total, v.read, v.seen) },
        )
    }
}

sealed interface HistoryMachineRead {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    @Suppress("UNCHECKED_CAST")
    data class Ok(
        val notice: String?,
    ) : HistoryMachineRead, Ordered {
        override val `is`: String get() = "ok"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Stale(
        val why: String,
        val at: String,
    ) : HistoryMachineRead, Ordered {
        override val `is`: String get() = "stale"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val why: String,
    ) : HistoryMachineRead, Ordered {
        override val `is`: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    data object Unread : HistoryMachineRead {
        override val `is`: String get() = "unread"
    }

    companion object {
        val ADAPTER: JsonAdapter<HistoryMachineRead> =
            tagged<HistoryMachineRead>(
                "is",
                listOf(
                Variant("ok", HistoryMachineRead.Ok::class.java, obj(
                        listOf(
                        Field("is", { tag("ok") }, optional = false, nullable = false),
                        Field("notice", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> HistoryMachineRead.Ok(a[1] as String?) },
                        { v -> arrayOf("ok", v.notice) },
                    )),
                Variant("stale", HistoryMachineRead.Stale::class.java, obj(
                        listOf(
                        Field("is", { tag("stale") }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        Field("at", { Str }, optional = false, nullable = false),
                        ),
                        { a -> HistoryMachineRead.Stale(a[1] as String, a[2] as String) },
                        { v -> arrayOf("stale", v.why, v.at) },
                    )),
                Variant("failed", HistoryMachineRead.Failed::class.java, obj(
                        listOf(
                        Field("is", { tag("failed") }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        ),
                        { a -> HistoryMachineRead.Failed(a[1] as String) },
                        { v -> arrayOf("failed", v.why) },
                    )),
                Variant("unread", HistoryMachineRead.Unread::class.java, obj(
                        listOf(
                        Field("is", { tag("unread") }, optional = false, nullable = false),
                        ),
                        { HistoryMachineRead.Unread },
                        { arrayOf("unread") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryPage(
    val lines: List<RecordLine>,
    val next: Long,
    val nextSeq: Long,
    val eof: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryPage> = obj(
            listOf(
            Field("lines", { arr(RecordLine.ADAPTER) }, optional = false, nullable = false),
            Field("next", { U64 }, optional = false, nullable = false),
            Field("nextSeq", { U64 }, optional = false, nullable = false),
            Field("eof", { Bool }, optional = false, nullable = false),
            ),
            { a -> HistoryPage(a[0] as List<RecordLine>, a[1] as Long, a[2] as Long, a[3] as Boolean) },
            { v -> arrayOf(v.lines, v.next, v.nextSeq, v.eof) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryPageReq(
    val path: String,
    val offset: Long? = null,
    val until: Long? = null,
    val seq: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryPageReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("offset", { opt(U64) }, optional = true, nullable = true),
            Field("until", { opt(U64) }, optional = true, nullable = true),
            Field("seq", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryPageReq(a[0] as String, a[1] as Long?, a[2] as Long?, a[3] as Long?) },
            { v -> arrayOf(v.path, v.offset, v.until, v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRawRow(
    val agent: String? = null,
    val sessionId: String,
    val projectPath: String,
    val projectName: String,
    val aiTitle: String?,
    val firstUserExcerpt: String,
    val title: String,
    val startedAt: Long,
    val updatedAt: Long,
    val jsonlPath: String,
    val life: Life,
    val housed: SessionContainer? = null,
    val asks: Boolean,
    val messageCountApprox: Int,
    val isBg: Boolean,
    val once: Boolean,
    val starred: Boolean,
    val customTitle: String?,
    val launchTab: LaunchTab? = null,
    val parent: String? = null,
    val forkedFromSessionId: String? = null,
    val projectDir: String,
    val group: String,
    val lastAccount: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRawRow> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("sessionId", { Str }, optional = false, nullable = false),
            Field("projectPath", { Str }, optional = false, nullable = false),
            Field("projectName", { Str }, optional = false, nullable = false),
            Field("aiTitle", { opt(Str) }, optional = false, nullable = true),
            Field("firstUserExcerpt", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("startedAt", { Lng }, optional = false, nullable = false),
            Field("updatedAt", { Lng }, optional = false, nullable = false),
            Field("jsonlPath", { Str }, optional = false, nullable = false),
            Field("life", { Life.ADAPTER }, optional = false, nullable = false),
            Field("housed", { opt(SessionContainer.ADAPTER) }, optional = true, nullable = true),
            Field("asks", { Bool }, optional = false, nullable = false),
            Field("messageCountApprox", { Int32 }, optional = false, nullable = false),
            Field("isBg", { Bool }, optional = false, nullable = false),
            Field("once", { Bool }, optional = false, nullable = false),
            Field("starred", { Bool }, optional = false, nullable = false),
            Field("customTitle", { opt(Str) }, optional = false, nullable = true),
            Field("launchTab", { opt(LaunchTab.ADAPTER) }, optional = true, nullable = true),
            Field("parent", { opt(Str) }, optional = true, nullable = true),
            Field("forkedFromSessionId", { opt(Str) }, optional = true, nullable = true),
            Field("projectDir", { Str }, optional = false, nullable = false),
            Field("group", { Str }, optional = false, nullable = false),
            Field("lastAccount", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> HistoryRawRow(a[0] as String?, a[1] as String, a[2] as String, a[3] as String, a[4] as String?, a[5] as String, a[6] as String, a[7] as Long, a[8] as Long, a[9] as String, a[10] as Life, a[11] as SessionContainer?, a[12] as Boolean, a[13] as Int, a[14] as Boolean, a[15] as Boolean, a[16] as Boolean, a[17] as String?, a[18] as LaunchTab?, a[19] as String?, a[20] as String?, a[21] as String, a[22] as String, a[23] as String?) },
            { v -> arrayOf(v.agent, v.sessionId, v.projectPath, v.projectName, v.aiTitle, v.firstUserExcerpt, v.title, v.startedAt, v.updatedAt, v.jsonlPath, v.life, v.housed, v.asks, v.messageCountApprox, v.isBg, v.once, v.starred, v.customTitle, v.launchTab, v.parent, v.forkedFromSessionId, v.projectDir, v.group, v.lastAccount) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRead(
    val rows: List<ReadRow>,
    val next: Long,
    val eof: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRead> = obj(
            listOf(
            Field("rows", { arr(ReadRow.ADAPTER) }, optional = false, nullable = false),
            Field("next", { U64 }, optional = false, nullable = false),
            Field("eof", { Bool }, optional = false, nullable = false),
            ),
            { a -> HistoryRead(a[0] as List<ReadRow>, a[1] as Long, a[2] as Boolean) },
            { v -> arrayOf(v.rows, v.next, v.eof) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryReadReq(
    val path: String,
    val offset: Long? = null,
    val until: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryReadReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("offset", { opt(U64) }, optional = true, nullable = true),
            Field("until", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryReadReq(a[0] as String, a[1] as Long?, a[2] as Long?) },
            { v -> arrayOf(v.path, v.offset, v.until) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRecordReq(
    val sid: String,
    val configDir: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRecordReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("configDir", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> HistoryRecordReq(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.sid, v.configDir) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRow(
    val agent: String? = null,
    val sessionId: String,
    val projectPath: String,
    val projectName: String,
    val aiTitle: String?,
    val firstUserExcerpt: String,
    val title: String,
    val startedAt: Long,
    val updatedAt: Long,
    val jsonlPath: String,
    val messageCountApprox: Int,
    val isBg: Boolean,
    val starred: Boolean,
    val customTitle: String?,
    val hidden: Hidden?,
    val forkedFromSessionId: String? = null,
    val projectDir: String,
    val group: String,
    val lastAccount: String? = null,
    val label: String,
    val untitled: Boolean,
    val face: SessionFace,
    val can: Can,
    val archive: RowArchive?,
    val agentTag: String?,
    val context: Boolean? = null,
    val at: Long,
    val atText: String,
    val sectionText: String,
    val spanText: String,
    val origin: String,
    val reveal: Boolean,
    val deleteAsk: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRow> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("sessionId", { Str }, optional = false, nullable = false),
            Field("projectPath", { Str }, optional = false, nullable = false),
            Field("projectName", { Str }, optional = false, nullable = false),
            Field("aiTitle", { opt(Str) }, optional = false, nullable = true),
            Field("firstUserExcerpt", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("startedAt", { Lng }, optional = false, nullable = false),
            Field("updatedAt", { Lng }, optional = false, nullable = false),
            Field("jsonlPath", { Str }, optional = false, nullable = false),
            Field("messageCountApprox", { Int32 }, optional = false, nullable = false),
            Field("isBg", { Bool }, optional = false, nullable = false),
            Field("starred", { Bool }, optional = false, nullable = false),
            Field("customTitle", { opt(Str) }, optional = false, nullable = true),
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = false, nullable = true),
            Field("forkedFromSessionId", { opt(Str) }, optional = true, nullable = true),
            Field("projectDir", { Str }, optional = false, nullable = false),
            Field("group", { Str }, optional = false, nullable = false),
            Field("lastAccount", { opt(Str) }, optional = true, nullable = true),
            Field("label", { Str }, optional = false, nullable = false),
            Field("untitled", { Bool }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("can", { Can.ADAPTER }, optional = false, nullable = false),
            Field("archive", { opt(RowArchive.ADAPTER) }, optional = false, nullable = true),
            Field("agentTag", { opt(Str) }, optional = false, nullable = true),
            Field("context", { opt(Bool) }, optional = true, nullable = true),
            Field("at", { Lng }, optional = false, nullable = false),
            Field("atText", { Str }, optional = false, nullable = false),
            Field("sectionText", { Str }, optional = false, nullable = false),
            Field("spanText", { Str }, optional = false, nullable = false),
            Field("origin", { Str }, optional = false, nullable = false),
            Field("reveal", { Bool }, optional = false, nullable = false),
            Field("deleteAsk", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryRow(a[0] as String?, a[1] as String, a[2] as String, a[3] as String, a[4] as String?, a[5] as String, a[6] as String, a[7] as Long, a[8] as Long, a[9] as String, a[10] as Int, a[11] as Boolean, a[12] as Boolean, a[13] as String?, a[14] as Hidden?, a[15] as String?, a[16] as String, a[17] as String, a[18] as String?, a[19] as String, a[20] as Boolean, a[21] as SessionFace, a[22] as Can, a[23] as RowArchive?, a[24] as String?, a[25] as Boolean?, a[26] as Long, a[27] as String, a[28] as String, a[29] as String, a[30] as String, a[31] as Boolean, a[32] as String) },
            { v -> arrayOf(v.agent, v.sessionId, v.projectPath, v.projectName, v.aiTitle, v.firstUserExcerpt, v.title, v.startedAt, v.updatedAt, v.jsonlPath, v.messageCountApprox, v.isBg, v.starred, v.customTitle, v.hidden, v.forkedFromSessionId, v.projectDir, v.group, v.lastAccount, v.label, v.untitled, v.face, v.can, v.archive, v.agentTag, v.context, v.at, v.atText, v.sectionText, v.spanText, v.origin, v.reveal, v.deleteAsk) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRowId(
    val origin: String,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRowId> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> HistoryRowId(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.origin, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRun(
    val run: String,
    val path: String,
    val rows: List<RunRow>,
    val from: Long,
    val end: Long,
    val more: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRun> = obj(
            listOf(
            Field("run", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("rows", { arr(RunRow.ADAPTER) }, optional = false, nullable = false),
            Field("from", { U64 }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            Field("more", { Bool }, optional = false, nullable = false),
            ),
            { a -> HistoryRun(a[0] as String, a[1] as String, a[2] as List<RunRow>, a[3] as Long, a[4] as Long, a[5] as Boolean) },
            { v -> arrayOf(v.run, v.path, v.rows, v.from, v.end, v.more) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryRunReq(
    val parent: String,
    val run: String? = null,
    val tool: String? = null,
    val from: Long? = null,
    val tail: Boolean? = null,
    val before: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryRunReq> = obj(
            listOf(
            Field("parent", { Str }, optional = false, nullable = false),
            Field("run", { opt(Str) }, optional = true, nullable = true),
            Field("tool", { opt(Str) }, optional = true, nullable = true),
            Field("from", { opt(U64) }, optional = true, nullable = true),
            Field("tail", { opt(Bool) }, optional = true, nullable = true),
            Field("before", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryRunReq(a[0] as String, a[1] as String?, a[2] as String?, a[3] as Long?, a[4] as Boolean?, a[5] as Long?) },
            { v -> arrayOf(v.parent, v.run, v.tool, v.from, v.tail, v.before) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistorySearchMergeReq(
    val search: HistorySearchReq,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistorySearchMergeReq> = obj(
            listOf(
            Field("search", { HistorySearchReq.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> HistorySearchMergeReq(a[0] as HistorySearchReq) },
            { v -> arrayOf(v.search) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistorySearchReply(
    val sessions: List<SearchRow>,
    val unreadable: Long,
    val skipped: List<String>,
    val page: ListPage? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistorySearchReply> = obj(
            listOf(
            Field("sessions", { arr(SearchRow.ADAPTER) }, optional = false, nullable = false),
            Field("unreadable", { Lng }, optional = false, nullable = false),
            Field("skipped", { arr(Str) }, optional = false, nullable = false),
            Field("page", { opt(ListPage.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> HistorySearchReply(a[0] as List<SearchRow>, a[1] as Long, a[2] as List<String>, a[3] as ListPage?) },
            { v -> arrayOf(v.sessions, v.unreadable, v.skipped, v.page) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistorySearchReq(
    val query: String,
    val includeTools: Boolean? = null,
    val scope: SearchScope? = null,
    val withinDays: Long? = null,
    val limit: Long? = null,
    val titles: Boolean? = null,
    val sessionLimit: Long? = null,
    val after: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistorySearchReq> = obj(
            listOf(
            Field("query", { Str }, optional = false, nullable = false),
            Field("include_tools", { opt(Bool) }, optional = true, nullable = true),
            Field("scope", { opt(SearchScope.ADAPTER) }, optional = true, nullable = true),
            Field("within_days", { opt(U64) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("titles", { opt(Bool) }, optional = true, nullable = true),
            Field("session_limit", { opt(U64) }, optional = true, nullable = true),
            Field("after", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistorySearchReq(a[0] as String, a[1] as Boolean?, a[2] as SearchScope?, a[3] as Long?, a[4] as Long?, a[5] as Boolean?, a[6] as Long?, a[7] as Long?) },
            { v -> arrayOf(v.query, v.includeTools, v.scope, v.withinDays, v.limit, v.titles, v.sessionLimit, v.after) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistorySection(
    val at: Int,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistorySection> = obj(
            listOf(
            Field("at", { Int32 }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> HistorySection(a[0] as Int, a[1] as String) },
            { v -> arrayOf(v.at, v.text) },
        )
    }
}

enum class HistorySort(val wire: String) {
    ACTIVITY("activity"),
    CREATED("created"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<HistorySort> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryTail(
    val how: TailHow,
    val said: String? = null,
    val from: Long,
    val rows: List<ReadRow>,
    val next: Long,
    val eof: Boolean,
    val held: Held,
    val total: Long,
    val tailFrom: Long,
    val splitAt: Long,
    val end: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryTail> = obj(
            listOf(
            Field("how", { TailHow.ADAPTER }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            Field("from", { U64 }, optional = false, nullable = false),
            Field("rows", { arr(ReadRow.ADAPTER) }, optional = false, nullable = false),
            Field("next", { U64 }, optional = false, nullable = false),
            Field("eof", { Bool }, optional = false, nullable = false),
            Field("held", { Held.ADAPTER }, optional = false, nullable = false),
            Field("total", { U64 }, optional = false, nullable = false),
            Field("tail_from", { U64 }, optional = false, nullable = false),
            Field("split_at", { U64 }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            ),
            { a -> HistoryTail(a[0] as TailHow, a[1] as String?, a[2] as Long, a[3] as List<ReadRow>, a[4] as Long, a[5] as Boolean, a[6] as Held, a[7] as Long, a[8] as Long, a[9] as Long, a[10] as Long) },
            { v -> arrayOf(v.how, v.said, v.from, v.rows, v.next, v.eof, v.held, v.total, v.tailFrom, v.splitAt, v.end) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryTailReq(
    val path: String,
    val n: Long,
    val held: Held? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryTailReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("n", { U64 }, optional = false, nullable = false),
            Field("held", { opt(Held.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> HistoryTailReq(a[0] as String, a[1] as Long, a[2] as Held?) },
            { v -> arrayOf(v.path, v.n, v.held) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryTurns(
    val from: Long,
    val end: Long,
    val next: Long?,
    val turns: List<TurnRow>,
    val sentAt: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryTurns> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            Field("next", { opt(U64) }, optional = false, nullable = true),
            Field("turns", { arr(TurnRow.ADAPTER) }, optional = false, nullable = false),
            Field("sentAt", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryTurns(a[0] as Long, a[1] as Long, a[2] as Long?, a[3] as List<TurnRow>, a[4] as Long?) },
            { v -> arrayOf(v.from, v.end, v.next, v.turns, v.sentAt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HistoryTurnsReq(
    val path: String,
    val from: Long? = null,
    val cover: Long? = null,
    val to: Long? = null,
    val limit: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HistoryTurnsReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("from", { opt(U64) }, optional = true, nullable = true),
            Field("cover", { opt(U64) }, optional = true, nullable = true),
            Field("to", { opt(U64) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> HistoryTurnsReq(a[0] as String, a[1] as Long?, a[2] as Long?, a[3] as Long?, a[4] as Long?) },
            { v -> arrayOf(v.path, v.from, v.cover, v.to, v.limit) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HlCode(
    val lang: String?,
    val x: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HlCode> = obj(
            listOf(
            Field("lang", { opt(Str) }, optional = false, nullable = true),
            Field("x", { Str }, optional = false, nullable = false),
            ),
            { a -> HlCode(a[0] as String?, a[1] as String) },
            { v -> arrayOf(v.lang, v.x) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class IndexBody(
    val at: List<Long>,
    val ch: List<Int>,
    val cj: List<Int>,
    val pl: List<Int>,
    val cb: List<Int>,
    val cl: List<Int>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<IndexBody> = obj(
            listOf(
            Field("at", { arr(U64) }, optional = false, nullable = false),
            Field("ch", { arr(Int32) }, optional = false, nullable = false),
            Field("cj", { arr(Int32) }, optional = false, nullable = false),
            Field("pl", { arr(Int32) }, optional = false, nullable = false),
            Field("cb", { arr(Int32) }, optional = false, nullable = false),
            Field("cl", { arr(Int32) }, optional = false, nullable = false),
            ),
            { a -> IndexBody(a[0] as List<Long>, a[1] as List<Int>, a[2] as List<Int>, a[3] as List<Int>, a[4] as List<Int>, a[5] as List<Int>) },
            { v -> arrayOf(v.at, v.ch, v.cj, v.pl, v.cb, v.cl) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class IndexInputs(
    val at: List<Long>,
    val u: List<String>,
    val x: List<String>,
    val ts: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<IndexInputs> = obj(
            listOf(
            Field("at", { arr(U64) }, optional = false, nullable = false),
            Field("u", { arr(Str) }, optional = false, nullable = false),
            Field("x", { arr(Str) }, optional = false, nullable = false),
            Field("ts", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> IndexInputs(a[0] as List<Long>, a[1] as List<String>, a[2] as List<String>, a[3] as List<String>) },
            { v -> arrayOf(v.at, v.u, v.x, v.ts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class InputHolder(
    val mine: Boolean,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<InputHolder> = obj(
            listOf(
            Field("mine", { Bool }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> InputHolder(a[0] as Boolean, a[1] as String) },
            { v -> arrayOf(v.mine, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class InputNow(
    val input: TermInput,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<InputNow> = obj(
            listOf(
            Field("input", { TermInput.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> InputNow(a[0] as TermInput) },
            { v -> arrayOf(v.input) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Kin(
    val sid: String,
    val title: String,
    val face: SessionFace,
    val hidden: Hidden?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Kin> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> Kin(a[0] as String, a[1] as String, a[2] as SessionFace, a[3] as Hidden?) },
            { v -> arrayOf(v.sid, v.title, v.face, v.hidden) },
        )
    }
}

enum class Landed(val wire: String) {
    STARTED("started"),
    IN_PLACE("in_place"),
    RUNNING("running"),
    IDLE("idle"),
    WINDOW("window"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Landed> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LastSay(
    val text: String,
    val at: String?,
    val atMs: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LastSay> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            Field("atMs", { opt(Lng) }, optional = false, nullable = true),
            ),
            { a -> LastSay(a[0] as String, a[1] as String?, a[2] as Long?) },
            { v -> arrayOf(v.text, v.at, v.atMs) },
        )
    }
}

enum class Launch(val wire: String) {
    MANAGED("managed"),
    TMUX("tmux"),
    DIRECT("direct"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Launch> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LaunchTab(
    val tab: Tab,
    val alias: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LaunchTab> = obj(
            listOf(
            Field("tab", { Tab.ADAPTER }, optional = false, nullable = false),
            Field("alias", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> LaunchTab(a[0] as Tab, a[1] as String?) },
            { v -> arrayOf(v.tab, v.alias) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LaunchedAccount(
    val name: String,
    val configDir: String,
    val model: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LaunchedAccount> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("configDir", { Str }, optional = false, nullable = false),
            Field("model", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> LaunchedAccount(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.name, v.configDir, v.model) },
        )
    }
}

sealed interface LineRecord {
    /** 判别格（`t`）那个词。 */
    val t: String

    val agent: String

    val id: String

    val at: String?

    val timeText: String?

    val atMs: Long?

    val draw: Draw

    val human: Boolean

    @Suppress("UNCHECKED_CAST")
    data class Said(
        override val agent: String,
        override val id: String,
        override val at: String? = null,
        override val timeText: String? = null,
        override val atMs: Long? = null,
        override val draw: Draw,
        override val human: Boolean,
        val who: UserText,
        val blocks: List<Block>,
        val results: Map<String, StepResult>? = null,
        val cwd: String? = null,
        val attachments: List<Attachment>? = null,
    ) : LineRecord, Ordered {
        override val t: String get() = "said"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Reply(
        override val agent: String,
        override val id: String,
        override val at: String? = null,
        override val timeText: String? = null,
        override val atMs: Long? = null,
        override val draw: Draw,
        override val human: Boolean,
        val blocks: List<Block>,
        val autoReply: Boolean,
        val cards: Map<String, ToolCard>? = null,
        val steps: Map<String, ToolStep>? = null,
        val runs: Map<String, ChildRunTag>? = null,
        val error: ReplyError? = null,
    ) : LineRecord, Ordered {
        override val t: String get() = "reply"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Retry(
        override val agent: String,
        override val id: String,
        override val at: String? = null,
        override val timeText: String? = null,
        override val atMs: Long? = null,
        override val draw: Draw,
        override val human: Boolean,
        val text: String? = null,
    ) : LineRecord, Ordered {
        override val t: String get() = "retry"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Title(
        override val agent: String,
        override val id: String,
        override val at: String? = null,
        override val timeText: String? = null,
        override val atMs: Long? = null,
        override val draw: Draw,
        override val human: Boolean,
        val text: String,
        val by: TitleBy,
    ) : LineRecord, Ordered {
        override val t: String get() = "title"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unread(
        override val agent: String,
        override val id: String,
        override val at: String? = null,
        override val timeText: String? = null,
        override val atMs: Long? = null,
        override val draw: Draw,
        override val human: Boolean,
        val why: UnreadWhy,
        val `type`: String?,
        val text: String,
        val tone: LineRecordUnreadTone,
        val excerpt: String,
        val count: Int,
    ) : LineRecord, Ordered {
        override val t: String get() = "unread"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LineRecord> =
            tagged<LineRecord>(
                "t",
                listOf(
                Variant("said", LineRecord.Said::class.java, obj(
                        listOf(
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("at", { opt(Str) }, optional = true, nullable = true),
                        Field("timeText", { opt(Str) }, optional = true, nullable = true),
                        Field("atMs", { opt(Lng) }, optional = true, nullable = true),
                        Field("draw", { Draw.ADAPTER }, optional = false, nullable = false),
                        Field("human", { Bool }, optional = false, nullable = false),
                        Field("t", { tag("said") }, optional = false, nullable = false),
                        Field("who", { UserText.ADAPTER }, optional = false, nullable = false),
                        Field("blocks", { arr(Block.ADAPTER) }, optional = false, nullable = false),
                        Field("results", { opt(dict(StepResult.ADAPTER)) }, optional = true, nullable = true),
                        Field("cwd", { opt(Str) }, optional = true, nullable = true),
                        Field("attachments", { opt(arr(Attachment.ADAPTER)) }, optional = true, nullable = true),
                        ),
                        { a -> LineRecord.Said(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Long?, a[5] as Draw, a[6] as Boolean, a[8] as UserText, a[9] as List<Block>, a[10] as Map<String, StepResult>?, a[11] as String?, a[12] as List<Attachment>?) },
                        { v -> arrayOf(v.agent, v.id, v.at, v.timeText, v.atMs, v.draw, v.human, "said", v.who, v.blocks, v.results, v.cwd, v.attachments) },
                    )),
                Variant("reply", LineRecord.Reply::class.java, obj(
                        listOf(
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("at", { opt(Str) }, optional = true, nullable = true),
                        Field("timeText", { opt(Str) }, optional = true, nullable = true),
                        Field("atMs", { opt(Lng) }, optional = true, nullable = true),
                        Field("draw", { Draw.ADAPTER }, optional = false, nullable = false),
                        Field("human", { Bool }, optional = false, nullable = false),
                        Field("t", { tag("reply") }, optional = false, nullable = false),
                        Field("blocks", { arr(Block.ADAPTER) }, optional = false, nullable = false),
                        Field("autoReply", { Bool }, optional = false, nullable = false),
                        Field("cards", { opt(dict(ToolCard.ADAPTER)) }, optional = true, nullable = true),
                        Field("steps", { opt(dict(ToolStep.ADAPTER)) }, optional = true, nullable = true),
                        Field("runs", { opt(dict(ChildRunTag.ADAPTER)) }, optional = true, nullable = true),
                        Field("error", { opt(ReplyError.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> LineRecord.Reply(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Long?, a[5] as Draw, a[6] as Boolean, a[8] as List<Block>, a[9] as Boolean, a[10] as Map<String, ToolCard>?, a[11] as Map<String, ToolStep>?, a[12] as Map<String, ChildRunTag>?, a[13] as ReplyError?) },
                        { v -> arrayOf(v.agent, v.id, v.at, v.timeText, v.atMs, v.draw, v.human, "reply", v.blocks, v.autoReply, v.cards, v.steps, v.runs, v.error) },
                    )),
                Variant("retry", LineRecord.Retry::class.java, obj(
                        listOf(
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("at", { opt(Str) }, optional = true, nullable = true),
                        Field("timeText", { opt(Str) }, optional = true, nullable = true),
                        Field("atMs", { opt(Lng) }, optional = true, nullable = true),
                        Field("draw", { Draw.ADAPTER }, optional = false, nullable = false),
                        Field("human", { Bool }, optional = false, nullable = false),
                        Field("t", { tag("retry") }, optional = false, nullable = false),
                        Field("text", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> LineRecord.Retry(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Long?, a[5] as Draw, a[6] as Boolean, a[8] as String?) },
                        { v -> arrayOf(v.agent, v.id, v.at, v.timeText, v.atMs, v.draw, v.human, "retry", v.text) },
                    )),
                Variant("title", LineRecord.Title::class.java, obj(
                        listOf(
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("at", { opt(Str) }, optional = true, nullable = true),
                        Field("timeText", { opt(Str) }, optional = true, nullable = true),
                        Field("atMs", { opt(Lng) }, optional = true, nullable = true),
                        Field("draw", { Draw.ADAPTER }, optional = false, nullable = false),
                        Field("human", { Bool }, optional = false, nullable = false),
                        Field("t", { tag("title") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        Field("by", { TitleBy.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LineRecord.Title(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Long?, a[5] as Draw, a[6] as Boolean, a[8] as String, a[9] as TitleBy) },
                        { v -> arrayOf(v.agent, v.id, v.at, v.timeText, v.atMs, v.draw, v.human, "title", v.text, v.by) },
                    )),
                Variant("unread", LineRecord.Unread::class.java, obj(
                        listOf(
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        Field("at", { opt(Str) }, optional = true, nullable = true),
                        Field("timeText", { opt(Str) }, optional = true, nullable = true),
                        Field("atMs", { opt(Lng) }, optional = true, nullable = true),
                        Field("draw", { Draw.ADAPTER }, optional = false, nullable = false),
                        Field("human", { Bool }, optional = false, nullable = false),
                        Field("t", { tag("unread") }, optional = false, nullable = false),
                        Field("why", { UnreadWhy.ADAPTER }, optional = false, nullable = false),
                        Field("type", { opt(Str) }, optional = false, nullable = true),
                        Field("text", { Str }, optional = false, nullable = false),
                        Field("tone", { LineRecordUnreadTone.ADAPTER }, optional = false, nullable = false),
                        Field("excerpt", { Str }, optional = false, nullable = false),
                        Field("count", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> LineRecord.Unread(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Long?, a[5] as Draw, a[6] as Boolean, a[8] as UnreadWhy, a[9] as String?, a[10] as String, a[11] as LineRecordUnreadTone, a[12] as String, a[13] as Int) },
                        { v -> arrayOf(v.agent, v.id, v.at, v.timeText, v.atMs, v.draw, v.human, "unread", v.why, v.`type`, v.text, v.tone, v.excerpt, v.count) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ListPage(
    val total: Long,
    val exact: Boolean,
    val next: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ListPage> = obj(
            listOf(
            Field("total", { U64 }, optional = false, nullable = false),
            Field("exact", { Bool }, optional = false, nullable = false),
            Field("next", { opt(U64) }, optional = false, nullable = true),
            ),
            { a -> ListPage(a[0] as Long, a[1] as Boolean, a[2] as Long?) },
            { v -> arrayOf(v.total, v.exact, v.next) },
        )
    }
}

enum class Looked(val wire: String) {
    EVERY("every"),
    THIS_MACHINE("this_machine"),
    NOTHING("nothing"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Looked> = enumOf(entries) { it.wire }
    }
}

sealed interface ManualItem {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    val said: String

    val fix: ManualFix?

    @Suppress("UNCHECKED_CAST")
    data class AccountLogin(
        val agent: String,
        val account: String,
        override val said: String,
        override val fix: ManualFix,
    ) : ManualItem, Ordered {
        override val kind: String get() = "accountLogin"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class McpLogin(
        val account: String?,
        val server: String,
        val scope: String,
        override val said: String,
        override val fix: ManualFix?,
        val why: String? = null,
    ) : ManualItem, Ordered {
        override val kind: String get() = "mcpLogin"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class AccountNoAgent(
        val agent: String,
        val account: String,
        override val said: String,
        val go: String,
        override val fix: ManualFix?,
    ) : ManualItem, Ordered {
        override val kind: String get() = "accountNoAgent"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class SecretFile(
        override val said: String,
        override val fix: ManualFix?,
        val why: String? = null,
    ) : ManualItem, Ordered {
        override val kind: String get() = "secretFile"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class OwnFile(
        override val said: String,
        override val fix: ManualFix?,
        val why: String? = null,
    ) : ManualItem, Ordered {
        override val kind: String get() = "ownFile"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ManualItem> =
            tagged<ManualItem>(
                "kind",
                listOf(
                Variant("accountLogin", ManualItem.AccountLogin::class.java, obj(
                        listOf(
                        Field("kind", { tag("accountLogin") }, optional = false, nullable = false),
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("account", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fix", { ManualFix.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> ManualItem.AccountLogin(a[1] as String, a[2] as String, a[3] as String, a[4] as ManualFix) },
                        { v -> arrayOf("accountLogin", v.agent, v.account, v.said, v.fix) },
                    )),
                Variant("mcpLogin", ManualItem.McpLogin::class.java, obj(
                        listOf(
                        Field("kind", { tag("mcpLogin") }, optional = false, nullable = false),
                        Field("account", { opt(Str) }, optional = false, nullable = true),
                        Field("server", { Str }, optional = false, nullable = false),
                        Field("scope", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fix", { opt(ManualFix.ADAPTER) }, optional = false, nullable = true),
                        Field("why", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> ManualItem.McpLogin(a[1] as String?, a[2] as String, a[3] as String, a[4] as String, a[5] as ManualFix?, a[6] as String?) },
                        { v -> arrayOf("mcpLogin", v.account, v.server, v.scope, v.said, v.fix, v.why) },
                    )),
                Variant("accountNoAgent", ManualItem.AccountNoAgent::class.java, obj(
                        listOf(
                        Field("kind", { tag("accountNoAgent") }, optional = false, nullable = false),
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("account", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("go", { Str }, optional = false, nullable = false),
                        Field("fix", { opt(ManualFix.ADAPTER) }, optional = false, nullable = true),
                        ),
                        { a -> ManualItem.AccountNoAgent(a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as ManualFix?) },
                        { v -> arrayOf("accountNoAgent", v.agent, v.account, v.said, v.go, v.fix) },
                    )),
                Variant("secretFile", ManualItem.SecretFile::class.java, obj(
                        listOf(
                        Field("kind", { tag("secretFile") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fix", { opt(ManualFix.ADAPTER) }, optional = false, nullable = true),
                        Field("why", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> ManualItem.SecretFile(a[1] as String, a[2] as ManualFix?, a[3] as String?) },
                        { v -> arrayOf("secretFile", v.said, v.fix, v.why) },
                    )),
                Variant("ownFile", ManualItem.OwnFile::class.java, obj(
                        listOf(
                        Field("kind", { tag("ownFile") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fix", { opt(ManualFix.ADAPTER) }, optional = false, nullable = true),
                        Field("why", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> ManualItem.OwnFile(a[1] as String, a[2] as ManualFix?, a[3] as String?) },
                        { v -> arrayOf("ownFile", v.said, v.fix, v.why) },
                    )),
                ),
            )
    }
}

enum class McpStatus(val wire: String) {
    NEEDS_LOGIN("needsLogin"),
    FAILED("failed"),
    PENDING("pending"),
    DISABLED("disabled"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<McpStatus> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class McpTrouble(
    val name: String,
    val status: McpStatus,
    val detail: String?,
    val at: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpTrouble> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("status", { McpStatus.ADAPTER }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> McpTrouble(a[0] as String, a[1] as McpStatus, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.name, v.status, v.detail, v.at) },
        )
    }
}

enum class MdAs(val wire: String) {
    PROSE("prose"),
    TOOL_RESULT("tool_result"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MdAs> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MdDocReq(
    val text: String,
    val `as`: MdAs,
    val refs: List<PlanRef>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MdDocReq> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("as", { MdAs.ADAPTER }, optional = false, nullable = false),
            Field("refs", { arr(PlanRef.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MdDocReq(a[0] as String, a[1] as MdAs, a[2] as List<PlanRef>) },
            { v -> arrayOf(v.text, v.`as`, v.refs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MemberFacts(
    val title: String,
    val cwd: String?,
    val record: String?,
    val account: String?,
    val bg: Boolean,
    val at: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MemberFacts> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("cwd", { opt(Str) }, optional = false, nullable = true),
            Field("record", { opt(Str) }, optional = false, nullable = true),
            Field("account", { opt(Str) }, optional = false, nullable = true),
            Field("bg", { Bool }, optional = false, nullable = false),
            Field("at", { opt(Lng) }, optional = false, nullable = true),
            ),
            { a -> MemberFacts(a[0] as String, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as Boolean, a[5] as Long?) },
            { v -> arrayOf(v.title, v.cwd, v.record, v.account, v.bg, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Merged(
    val totalHits: Long,
    val truncated: Boolean,
    val sessions: List<MergedRow>,
    val notes: List<String>,
    val down: List<SearchDown>,
    val summary: String? = null,
    val empty: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Merged> = obj(
            listOf(
            Field("totalHits", { U64 }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("sessions", { arr(MergedRow.ADAPTER) }, optional = false, nullable = false),
            Field("notes", { arr(Str) }, optional = false, nullable = false),
            Field("down", { arr(SearchDown.ADAPTER) }, optional = false, nullable = false),
            Field("summary", { opt(Str) }, optional = true, nullable = true),
            Field("empty", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Merged(a[0] as Long, a[1] as Boolean, a[2] as List<MergedRow>, a[3] as List<String>, a[4] as List<SearchDown>, a[5] as String?, a[6] as String?) },
            { v -> arrayOf(v.totalHits, v.truncated, v.sessions, v.notes, v.down, v.summary, v.empty) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MergedRow(
    val origin: String,
    val reveal: Boolean,
    val deleteAsk: String,
    val moreText: String? = null,
    val atText: String,
    val spanText: String,
    val label: String,
    val starred: Boolean,
    val hidden: Hidden?,
    val archive: RowArchive?,
    val agent: String,
    val sessionId: String,
    val projectPath: String,
    val projectName: String,
    val jsonlPath: String,
    val title: String,
    val updatedAt: Long,
    val hits: List<SearchHit>,
    val moreHits: Int,
    val hitsTruncated: Boolean,
    val isBg: Boolean,
    val can: Can,
    val face: SessionFace,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MergedRow> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("reveal", { Bool }, optional = false, nullable = false),
            Field("deleteAsk", { Str }, optional = false, nullable = false),
            Field("moreText", { opt(Str) }, optional = true, nullable = true),
            Field("atText", { Str }, optional = false, nullable = false),
            Field("spanText", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("starred", { Bool }, optional = false, nullable = false),
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = false, nullable = true),
            Field("archive", { opt(RowArchive.ADAPTER) }, optional = false, nullable = true),
            Field("agent", { Str }, optional = false, nullable = false),
            Field("sessionId", { Str }, optional = false, nullable = false),
            Field("projectPath", { Str }, optional = false, nullable = false),
            Field("projectName", { Str }, optional = false, nullable = false),
            Field("jsonlPath", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("updatedAt", { Lng }, optional = false, nullable = false),
            Field("hits", { arr(SearchHit.ADAPTER) }, optional = false, nullable = false),
            Field("moreHits", { Int32 }, optional = false, nullable = false),
            Field("hitsTruncated", { Bool }, optional = false, nullable = false),
            Field("isBg", { Bool }, optional = false, nullable = false),
            Field("can", { Can.ADAPTER }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> MergedRow(a[0] as String, a[1] as Boolean, a[2] as String, a[3] as String?, a[4] as String, a[5] as String, a[6] as String, a[7] as Boolean, a[8] as Hidden?, a[9] as RowArchive?, a[10] as String, a[11] as String, a[12] as String, a[13] as String, a[14] as String, a[15] as String, a[16] as Long, a[17] as List<SearchHit>, a[18] as Int, a[19] as Boolean, a[20] as Boolean, a[21] as Can, a[22] as SessionFace) },
            { v -> arrayOf(v.origin, v.reveal, v.deleteAsk, v.moreText, v.atText, v.spanText, v.label, v.starred, v.hidden, v.archive, v.agent, v.sessionId, v.projectPath, v.projectName, v.jsonlPath, v.title, v.updatedAt, v.hits, v.moreHits, v.hitsTruncated, v.isBg, v.can, v.face) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MissedFace(
    val code: FrontCode,
    val face: FrontFace,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MissedFace> = obj(
            listOf(
            Field("code", { FrontCode.ADAPTER }, optional = false, nullable = false),
            Field("face", { FrontFace.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> MissedFace(a[0] as FrontCode, a[1] as FrontFace) },
            { v -> arrayOf(v.code, v.face) },
        )
    }
}

enum class ModeSwitchResult(val wire: String) {
    DONE("done"),
    UNSURE("unsure"),
    REFUSED("refused"),
    SENT("sent"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ModeSwitchResult> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ModeSwitched(
    val result: ModeSwitchResult,
    val mode: String?,
    val modeText: String?,
    val why: Refused? = null,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ModeSwitched> = obj(
            listOf(
            Field("result", { ModeSwitchResult.ADAPTER }, optional = false, nullable = false),
            Field("mode", { opt(Str) }, optional = false, nullable = true),
            Field("modeText", { opt(Str) }, optional = false, nullable = true),
            Field("why", { opt(Refused.ADAPTER) }, optional = true, nullable = true),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ModeSwitched(a[0] as ModeSwitchResult, a[1] as String?, a[2] as String?, a[3] as Refused?, a[4] as String?) },
            { v -> arrayOf(v.result, v.mode, v.modeText, v.why, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ModelSwitched(
    val result: ModeSwitchResult,
    val model: String?,
    val why: Refused? = null,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ModelSwitched> = obj(
            listOf(
            Field("result", { ModeSwitchResult.ADAPTER }, optional = false, nullable = false),
            Field("model", { opt(Str) }, optional = false, nullable = true),
            Field("why", { opt(Refused.ADAPTER) }, optional = true, nullable = true),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ModelSwitched(a[0] as ModeSwitchResult, a[1] as String?, a[2] as Refused?, a[3] as String?) },
            { v -> arrayOf(v.result, v.model, v.why, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorAsk(
    val machine: String,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorAsk> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> MonitorAsk(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorBoard(
    val summary: String,
    val groups: List<MonitorGroup>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorBoard> = obj(
            listOf(
            Field("summary", { Str }, optional = false, nullable = false),
            Field("groups", { arr(MonitorGroup.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MonitorBoard(a[0] as String, a[1] as List<MonitorGroup>) },
            { v -> arrayOf(v.summary, v.groups) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorBoardReq(
    val sessions: List<MonitorAsk>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorBoardReq> = obj(
            listOf(
            Field("sessions", { arr(MonitorAsk.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MonitorBoardReq(a[0] as List<MonitorAsk>) },
            { v -> arrayOf(v.sessions) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorGroup(
    val machine: String,
    val title: String,
    val sids: List<String>,
    val down: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorGroup> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("sids", { arr(Str) }, optional = false, nullable = false),
            Field("down", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> MonitorGroup(a[0] as String, a[1] as String, a[2] as List<String>, a[3] as String?) },
            { v -> arrayOf(v.machine, v.title, v.sids, v.down) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorHere(
    val rows: List<MonitorHereRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorHere> = obj(
            listOf(
            Field("rows", { arr(MonitorHereRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MonitorHere(a[0] as List<MonitorHereRow>) },
            { v -> arrayOf(v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorHereReq(
    val sids: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorHereReq> = obj(
            listOf(
            Field("sids", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> MonitorHereReq(a[0] as List<String>) },
            { v -> arrayOf(v.sids) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MonitorHereRow(
    val sid: String,
    val order: Int,
    val live: Boolean,
    val running: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MonitorHereRow> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("order", { Int32 }, optional = false, nullable = false),
            Field("live", { Bool }, optional = false, nullable = false),
            Field("running", { Int32 }, optional = false, nullable = false),
            ),
            { a -> MonitorHereRow(a[0] as String, a[1] as Int, a[2] as Boolean, a[3] as Int) },
            { v -> arrayOf(v.sid, v.order, v.live, v.running) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsAt(
    val origin: String,
    val item: NeedsItem,
    val sentAt: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsAt> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("item", { NeedsItem.ADAPTER }, optional = false, nullable = false),
            Field("sentAt", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> NeedsAt(a[0] as String, a[1] as NeedsItem, a[2] as Long?) },
            { v -> arrayOf(v.origin, v.item, v.sentAt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsCell(
    val id: String,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsCell> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> NeedsCell(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.label) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsClock(
    val text: String,
    val head: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsClock> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("head", { Str }, optional = false, nullable = false),
            ),
            { a -> NeedsClock(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.text, v.head) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsColumn(
    val items: List<NeedsAt>,
    val total: Int,
    val head: String,
    val sure: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsColumn> = obj(
            listOf(
            Field("items", { arr(NeedsAt.ADAPTER) }, optional = false, nullable = false),
            Field("total", { Int32 }, optional = false, nullable = false),
            Field("head", { Str }, optional = false, nullable = false),
            Field("sure", { Bool }, optional = false, nullable = false),
            ),
            { a -> NeedsColumn(a[0] as List<NeedsAt>, a[1] as Int, a[2] as String, a[3] as Boolean) },
            { v -> arrayOf(v.items, v.total, v.head, v.sure) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsDown(
    val origin: String,
    val said: String,
    val detail: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsDown> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("detail", { Str }, optional = false, nullable = false),
            ),
            { a -> NeedsDown(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.origin, v.said, v.detail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsEnded(
    val origin: String,
    val sid: String,
    val end: AskEnd,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsEnded> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("end", { AskEnd.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> NeedsEnded(a[0] as String, a[1] as String, a[2] as AskEnd) },
            { v -> arrayOf(v.origin, v.sid, v.end) },
        )
    }
}

sealed interface NeedsItem {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    val rank: Long

    @Suppress("UNCHECKED_CAST")
    data class Session(
        override val rank: Long,
        val clock: NeedsClock? = null,
        val session: NeedsRow,
    ) : NeedsItem, Ordered {
        override val kind: String get() = "session"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Plan(
        override val rank: Long,
        val workspace: String,
        val slice: String,
        val cell: NeedsCell? = null,
    ) : NeedsItem, Ordered {
        override val kind: String get() = "plan"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Manual(
        override val rank: Long,
        val manual: ManualItem,
    ) : NeedsItem, Ordered {
        override val kind: String get() = "manual"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<NeedsItem> =
            tagged<NeedsItem>(
                "kind",
                listOf(
                Variant("session", NeedsItem.Session::class.java, obj(
                        listOf(
                        Field("kind", { tag("session") }, optional = false, nullable = false),
                        Field("rank", { U64 }, optional = false, nullable = false),
                        Field("clock", { opt(NeedsClock.ADAPTER) }, optional = true, nullable = true),
                        Field("session", { NeedsRow.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> NeedsItem.Session(a[1] as Long, a[2] as NeedsClock?, a[3] as NeedsRow) },
                        { v -> arrayOf("session", v.rank, v.clock, v.session) },
                    )),
                Variant("plan", NeedsItem.Plan::class.java, obj(
                        listOf(
                        Field("kind", { tag("plan") }, optional = false, nullable = false),
                        Field("rank", { U64 }, optional = false, nullable = false),
                        Field("workspace", { Str }, optional = false, nullable = false),
                        Field("slice", { Str }, optional = false, nullable = false),
                        Field("cell", { opt(NeedsCell.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> NeedsItem.Plan(a[1] as Long, a[2] as String, a[3] as String, a[4] as NeedsCell?) },
                        { v -> arrayOf("plan", v.rank, v.workspace, v.slice, v.cell) },
                    )),
                Variant("manual", NeedsItem.Manual::class.java, obj(
                        listOf(
                        Field("kind", { tag("manual") }, optional = false, nullable = false),
                        Field("rank", { U64 }, optional = false, nullable = false),
                        Field("manual", { ManualItem.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> NeedsItem.Manual(a[1] as Long, a[2] as ManualItem) },
                        { v -> arrayOf("manual", v.rank, v.manual) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsList(
    val items: List<NeedsItem>,
    val ended: List<AskEndRow>,
    val manualUnreadable: String? = null,
    val sentAt: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsList> = obj(
            listOf(
            Field("items", { arr(NeedsItem.ADAPTER) }, optional = false, nullable = false),
            Field("ended", { arr(AskEndRow.ADAPTER) }, optional = false, nullable = false),
            Field("manualUnreadable", { opt(Str) }, optional = true, nullable = true),
            Field("sentAt", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> NeedsList(a[0] as List<NeedsItem>, a[1] as List<AskEndRow>, a[2] as String?, a[3] as Long?) },
            { v -> arrayOf(v.items, v.ended, v.manualUnreadable, v.sentAt) },
        )
    }
}

data object NeedsMergeReq {
    val ADAPTER: JsonAdapter<NeedsMergeReq> = obj(emptyList(), { NeedsMergeReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class NeedsMerged(
    val asks: NeedsColumn,
    val manual: NeedsColumn,
    val unreadable: List<NeedsUnreadable>,
    val down: List<NeedsDown>,
    val ended: List<NeedsEnded>,
    val windowTitle: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsMerged> = obj(
            listOf(
            Field("asks", { NeedsColumn.ADAPTER }, optional = false, nullable = false),
            Field("manual", { NeedsColumn.ADAPTER }, optional = false, nullable = false),
            Field("unreadable", { arr(NeedsUnreadable.ADAPTER) }, optional = false, nullable = false),
            Field("down", { arr(NeedsDown.ADAPTER) }, optional = false, nullable = false),
            Field("ended", { arr(NeedsEnded.ADAPTER) }, optional = false, nullable = false),
            Field("windowTitle", { Str }, optional = false, nullable = false),
            ),
            { a -> NeedsMerged(a[0] as NeedsColumn, a[1] as NeedsColumn, a[2] as List<NeedsUnreadable>, a[3] as List<NeedsDown>, a[4] as List<NeedsEnded>, a[5] as String) },
            { v -> arrayOf(v.asks, v.manual, v.unreadable, v.down, v.ended, v.windowTitle) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsRow(
    val sid: String,
    val label: String,
    val needs: Needs,
    val hidden: Hidden?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsRow> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("needs", { Needs.ADAPTER }, optional = false, nullable = false),
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> NeedsRow(a[0] as String, a[1] as String, a[2] as Needs, a[3] as Hidden?) },
            { v -> arrayOf(v.sid, v.label, v.needs, v.hidden) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsUnreadable(
    val origin: String,
    val said: String,
    val line: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsUnreadable> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            ),
            { a -> NeedsUnreadable(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.origin, v.said, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NewOpen(
    val agent: String,
    val cwd: String,
    val tmuxName: String? = null,
    val command: String? = null,
    val fork: ForkFrom? = null,
    val prompt: String? = null,
    val model: String? = null,
    val effort: String? = null,
    val permissionMode: String? = null,
    val noRotation: Boolean? = null,
    val alias: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NewOpen> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("tmuxName", { opt(Str) }, optional = true, nullable = true),
            Field("command", { opt(Str) }, optional = true, nullable = true),
            Field("fork", { opt(ForkFrom.ADAPTER) }, optional = true, nullable = true),
            Field("prompt", { opt(Str) }, optional = true, nullable = true),
            Field("model", { opt(Str) }, optional = true, nullable = true),
            Field("effort", { opt(Str) }, optional = true, nullable = true),
            Field("permissionMode", { opt(Str) }, optional = true, nullable = true),
            Field("noRotation", { opt(Bool) }, optional = true, nullable = true),
            Field("alias", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> NewOpen(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as ForkFrom?, a[5] as String?, a[6] as String?, a[7] as String?, a[8] as String?, a[9] as Boolean?, a[10] as String?) },
            { v -> arrayOf(v.agent, v.cwd, v.tmuxName, v.command, v.fork, v.prompt, v.model, v.effort, v.permissionMode, v.noRotation, v.alias) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NoticeRun(
    val id: String,
    val members: List<String>,
    val hidden: List<String>,
    val head: String?,
    val failed: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NoticeRun> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("members", { arr(Str) }, optional = false, nullable = false),
            Field("hidden", { arr(Str) }, optional = false, nullable = false),
            Field("head", { opt(Str) }, optional = false, nullable = true),
            Field("failed", { Bool }, optional = false, nullable = false),
            ),
            { a -> NoticeRun(a[0] as String, a[1] as List<String>, a[2] as List<String>, a[3] as String?, a[4] as Boolean) },
            { v -> arrayOf(v.id, v.members, v.hidden, v.head, v.failed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OpenDirReq(
    val cwd: String,
    val forkOf: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OpenDirReq> = obj(
            listOf(
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("forkOf", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> OpenDirReq(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.cwd, v.forkOf) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OpenFacts(
    val recent: List<RecentDir>,
    val hosts: List<Launch>,
    val run: Launch,
    val agents: List<AgentFacts>,
    val fork: ForkFacts?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OpenFacts> = obj(
            listOf(
            Field("recent", { arr(RecentDir.ADAPTER) }, optional = false, nullable = false),
            Field("hosts", { arr(Launch.ADAPTER) }, optional = false, nullable = false),
            Field("run", { Launch.ADAPTER }, optional = false, nullable = false),
            Field("agents", { arr(AgentFacts.ADAPTER) }, optional = false, nullable = false),
            Field("fork", { opt(ForkFacts.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> OpenFacts(a[0] as List<RecentDir>, a[1] as List<Launch>, a[2] as Launch, a[3] as List<AgentFacts>, a[4] as ForkFacts?) },
            { v -> arrayOf(v.recent, v.hosts, v.run, v.agents, v.fork) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OpenFactsReq(
    val forkOf: String? = null,
    val at: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OpenFactsReq> = obj(
            listOf(
            Field("forkOf", { opt(Str) }, optional = true, nullable = true),
            Field("at", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> OpenFactsReq(a[0] as String?, a[1] as String?) },
            { v -> arrayOf(v.forkOf, v.at) },
        )
    }
}

enum class OpenField(val wire: String) {
    AGENT("agent"),
    COMMAND("command"),
    CWD("cwd"),
    ACCOUNT("account"),
    PLACE("place"),
    TMUX_NAME("tmuxName"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OpenField> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class OpenRefusal(
    val field: OpenField?,
    val unavailable: AccountUnavailable?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OpenRefusal> = obj(
            listOf(
            Field("field", { opt(OpenField.ADAPTER) }, optional = false, nullable = true),
            Field("unavailable", { opt(AccountUnavailable.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> OpenRefusal(a[0] as OpenField?, a[1] as AccountUnavailable?) },
            { v -> arrayOf(v.field, v.unavailable) },
        )
    }
}

sealed interface OpenWhat {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class New(
        val agent: String,
        val cwd: String,
        val tmuxName: String? = null,
        val command: String? = null,
        val fork: ForkFrom? = null,
        val prompt: String? = null,
        val model: String? = null,
        val effort: String? = null,
        val permissionMode: String? = null,
        val noRotation: Boolean? = null,
        val alias: String? = null,
    ) : OpenWhat, Ordered {
        override val kind: String get() = "new"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Resume(
        val sid: String,
    ) : OpenWhat, Ordered {
        override val kind: String get() = "resume"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Look(
        val sid: String? = null,
        val session: String? = null,
    ) : OpenWhat, Ordered {
        override val kind: String get() = "look"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Shell(
        val session: String? = null,
        val cwd: String? = null,
    ) : OpenWhat, Ordered {
        override val kind: String get() = "shell"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OpenWhat> =
            tagged<OpenWhat>(
                "kind",
                listOf(
                Variant("new", OpenWhat.New::class.java, obj(
                        listOf(
                        Field("kind", { tag("new") }, optional = false, nullable = false),
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("cwd", { Str }, optional = false, nullable = false),
                        Field("tmuxName", { opt(Str) }, optional = true, nullable = true),
                        Field("command", { opt(Str) }, optional = true, nullable = true),
                        Field("fork", { opt(ForkFrom.ADAPTER) }, optional = true, nullable = true),
                        Field("prompt", { opt(Str) }, optional = true, nullable = true),
                        Field("model", { opt(Str) }, optional = true, nullable = true),
                        Field("effort", { opt(Str) }, optional = true, nullable = true),
                        Field("permissionMode", { opt(Str) }, optional = true, nullable = true),
                        Field("noRotation", { opt(Bool) }, optional = true, nullable = true),
                        Field("alias", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> OpenWhat.New(a[1] as String, a[2] as String, a[3] as String?, a[4] as String?, a[5] as ForkFrom?, a[6] as String?, a[7] as String?, a[8] as String?, a[9] as String?, a[10] as Boolean?, a[11] as String?) },
                        { v -> arrayOf("new", v.agent, v.cwd, v.tmuxName, v.command, v.fork, v.prompt, v.model, v.effort, v.permissionMode, v.noRotation, v.alias) },
                    )),
                Variant("resume", OpenWhat.Resume::class.java, obj(
                        listOf(
                        Field("kind", { tag("resume") }, optional = false, nullable = false),
                        Field("sid", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OpenWhat.Resume(a[1] as String) },
                        { v -> arrayOf("resume", v.sid) },
                    )),
                Variant("look", OpenWhat.Look::class.java, obj(
                        listOf(
                        Field("kind", { tag("look") }, optional = false, nullable = false),
                        Field("sid", { opt(Str) }, optional = true, nullable = true),
                        Field("session", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> OpenWhat.Look(a[1] as String?, a[2] as String?) },
                        { v -> arrayOf("look", v.sid, v.session) },
                    )),
                Variant("shell", OpenWhat.Shell::class.java, obj(
                        listOf(
                        Field("kind", { tag("shell") }, optional = false, nullable = false),
                        Field("session", { opt(Str) }, optional = true, nullable = true),
                        Field("cwd", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> OpenWhat.Shell(a[1] as String?, a[2] as String?) },
                        { v -> arrayOf("shell", v.session, v.cwd) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OpenWindow(
    val machine: String,
    val sid: String,
    val line: String,
    val cwd: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OpenWindow> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            Field("cwd", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> OpenWindow(a[0] as String, a[1] as String, a[2] as String, a[3] as String?) },
            { v -> arrayOf(v.machine, v.sid, v.line, v.cwd) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Opened(
    val landed: Landed,
    val session: String?,
    val at: String? = null,
    val line: String?,
    val sid: String?,
    val agent: String?,
    val cwd: String?,
    val account: LaunchedAccount?,
    val note: String?,
    val prompt: Sent?,
    val arrival: ArriveAsk?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Opened> = obj(
            listOf(
            Field("landed", { Landed.ADAPTER }, optional = false, nullable = false),
            Field("session", { opt(Str) }, optional = false, nullable = true),
            Field("at", { opt(Str) }, optional = true, nullable = true),
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("sid", { opt(Str) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = false, nullable = true),
            Field("cwd", { opt(Str) }, optional = false, nullable = true),
            Field("account", { opt(LaunchedAccount.ADAPTER) }, optional = false, nullable = true),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            Field("prompt", { opt(Sent.ADAPTER) }, optional = false, nullable = true),
            Field("arrival", { opt(ArriveAsk.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> Opened(a[0] as Landed, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as String?, a[6] as String?, a[7] as LaunchedAccount?, a[8] as String?, a[9] as Sent?, a[10] as ArriveAsk?) },
            { v -> arrayOf(v.landed, v.session, v.at, v.line, v.sid, v.agent, v.cwd, v.account, v.note, v.prompt, v.arrival) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxAckReq(
    val machine: String,
    val sid: String,
    val upto: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxAckReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("upto", { U64 }, optional = false, nullable = false),
            ),
            { a -> OutboxAckReq(a[0] as String, a[1] as String, a[2] as Long) },
            { v -> arrayOf(v.machine, v.sid, v.upto) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxAdoptReq(
    val pending: Raw,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxAdoptReq> = obj(
            listOf(
            Field("pending", { RawJson }, optional = false, nullable = false),
            ),
            { a -> OutboxAdoptReq(a[0] as Raw) },
            { v -> arrayOf(v.pending) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxAdopted(
    val took: Int,
    val dropped: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxAdopted> = obj(
            listOf(
            Field("took", { Int32 }, optional = false, nullable = false),
            Field("dropped", { Int32 }, optional = false, nullable = false),
            ),
            { a -> OutboxAdopted(a[0] as Int, a[1] as Int) },
            { v -> arrayOf(v.took, v.dropped) },
        )
    }
}

sealed interface OutboxEnd {
    /** 判别格（`at`）那个词。 */
    val at: String

    @Suppress("UNCHECKED_CAST")
    data class Receipt(
        val said: String,
    ) : OutboxEnd, Ordered {
        override val at: String get() = "receipt"
        override var wireOrder: IntArray? = null
    }
    data object Sent : OutboxEnd {
        override val at: String get() = "sent"
    }
    @Suppress("UNCHECKED_CAST")
    data class Refused(
        val said: String,
    ) : OutboxEnd, Ordered {
        override val at: String get() = "refused"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class None(
        val said: String,
    ) : OutboxEnd, Ordered {
        override val at: String get() = "none"
        override var wireOrder: IntArray? = null
    }
    data object Unclear : OutboxEnd {
        override val at: String get() = "unclear"
    }
    data object Cancelled : OutboxEnd {
        override val at: String get() = "cancelled"
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxEnd> =
            tagged<OutboxEnd>(
                "at",
                listOf(
                Variant("receipt", OutboxEnd.Receipt::class.java, obj(
                        listOf(
                        Field("at", { tag("receipt") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxEnd.Receipt(a[1] as String) },
                        { v -> arrayOf("receipt", v.said) },
                    )),
                Variant("sent", OutboxEnd.Sent::class.java, obj(
                        listOf(
                        Field("at", { tag("sent") }, optional = false, nullable = false),
                        ),
                        { OutboxEnd.Sent },
                        { arrayOf("sent") },
                    )),
                Variant("refused", OutboxEnd.Refused::class.java, obj(
                        listOf(
                        Field("at", { tag("refused") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxEnd.Refused(a[1] as String) },
                        { v -> arrayOf("refused", v.said) },
                    )),
                Variant("none", OutboxEnd.None::class.java, obj(
                        listOf(
                        Field("at", { tag("none") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxEnd.None(a[1] as String) },
                        { v -> arrayOf("none", v.said) },
                    )),
                Variant("unclear", OutboxEnd.Unclear::class.java, obj(
                        listOf(
                        Field("at", { tag("unclear") }, optional = false, nullable = false),
                        ),
                        { OutboxEnd.Unclear },
                        { arrayOf("unclear") },
                    )),
                Variant("cancelled", OutboxEnd.Cancelled::class.java, obj(
                        listOf(
                        Field("at", { tag("cancelled") }, optional = false, nullable = false),
                        ),
                        { OutboxEnd.Cancelled },
                        { arrayOf("cancelled") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxLanded(
    val id: String,
    val text: String,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxLanded> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> OutboxLanded(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.id, v.text, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxListedReq(
    val machine: String,
    val sid: String,
    val sent: List<String>,
    val queued: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxListedReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("sent", { arr(Str) }, optional = false, nullable = false),
            Field("queued", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> OutboxListedReq(a[0] as String, a[1] as String, a[2] as List<String>, a[3] as List<String>) },
            { v -> arrayOf(v.machine, v.sid, v.sent, v.queued) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxNote(
    val n: Long,
    val id: String,
    val text: String,
    val rewindTo: String? = null,
    val carried: Boolean,
    val what: OutboxNoteAt,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxNote> = obj(
            listOf(
            Field("n", { U64 }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("rewindTo", { opt(Str) }, optional = true, nullable = true),
            Field("carried", { Bool }, optional = false, nullable = false),
            Field("what", { OutboxNoteAt.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> OutboxNote(a[0] as Long, a[1] as String, a[2] as String, a[3] as String?, a[4] as Boolean, a[5] as OutboxNoteAt) },
            { v -> arrayOf(v.n, v.id, v.text, v.rewindTo, v.carried, v.what) },
        )
    }
}

sealed interface OutboxNoteAt {
    /** 判别格（`at`）那个词。 */
    val at: String

    @Suppress("UNCHECKED_CAST")
    data class Receipt(
        val said: String,
    ) : OutboxNoteAt, Ordered {
        override val at: String get() = "receipt"
        override var wireOrder: IntArray? = null
    }
    data object Sent : OutboxNoteAt {
        override val at: String get() = "sent"
    }
    @Suppress("UNCHECKED_CAST")
    data class Refused(
        val said: String,
    ) : OutboxNoteAt, Ordered {
        override val at: String get() = "refused"
        override var wireOrder: IntArray? = null
    }
    data object Unclear : OutboxNoteAt {
        override val at: String get() = "unclear"
    }
    @Suppress("UNCHECKED_CAST")
    data class Back(
        val queue: QueueList? = null,
    ) : OutboxNoteAt, Ordered {
        override val at: String get() = "back"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class In(
        val said: String,
        val queue: QueueList,
    ) : OutboxNoteAt, Ordered {
        override val at: String get() = "in"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Lost(
        val said: String,
        val detail: String,
    ) : OutboxNoteAt, Ordered {
        override val at: String get() = "lost"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxNoteAt> =
            tagged<OutboxNoteAt>(
                "at",
                listOf(
                Variant("receipt", OutboxNoteAt.Receipt::class.java, obj(
                        listOf(
                        Field("at", { tag("receipt") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxNoteAt.Receipt(a[1] as String) },
                        { v -> arrayOf("receipt", v.said) },
                    )),
                Variant("sent", OutboxNoteAt.Sent::class.java, obj(
                        listOf(
                        Field("at", { tag("sent") }, optional = false, nullable = false),
                        ),
                        { OutboxNoteAt.Sent },
                        { arrayOf("sent") },
                    )),
                Variant("refused", OutboxNoteAt.Refused::class.java, obj(
                        listOf(
                        Field("at", { tag("refused") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxNoteAt.Refused(a[1] as String) },
                        { v -> arrayOf("refused", v.said) },
                    )),
                Variant("unclear", OutboxNoteAt.Unclear::class.java, obj(
                        listOf(
                        Field("at", { tag("unclear") }, optional = false, nullable = false),
                        ),
                        { OutboxNoteAt.Unclear },
                        { arrayOf("unclear") },
                    )),
                Variant("back", OutboxNoteAt.Back::class.java, obj(
                        listOf(
                        Field("at", { tag("back") }, optional = false, nullable = false),
                        Field("queue", { opt(QueueList.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> OutboxNoteAt.Back(a[1] as QueueList?) },
                        { v -> arrayOf("back", v.queue) },
                    )),
                Variant("in", OutboxNoteAt.In::class.java, obj(
                        listOf(
                        Field("at", { tag("in") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("queue", { QueueList.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> OutboxNoteAt.In(a[1] as String, a[2] as QueueList) },
                        { v -> arrayOf("in", v.said, v.queue) },
                    )),
                Variant("lost", OutboxNoteAt.Lost::class.java, obj(
                        listOf(
                        Field("at", { tag("lost") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxNoteAt.Lost(a[1] as String, a[2] as String) },
                        { v -> arrayOf("lost", v.said, v.detail) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxRow(
    val id: String,
    val text: String,
    val said: String,
    val tone: OutboxTone,
    val withdrawable: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxRow> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("tone", { OutboxTone.ADAPTER }, optional = false, nullable = false),
            Field("withdrawable", { Bool }, optional = false, nullable = false),
            ),
            { a -> OutboxRow(a[0] as String, a[1] as String, a[2] as String, a[3] as OutboxTone, a[4] as Boolean) },
            { v -> arrayOf(v.id, v.text, v.said, v.tone, v.withdrawable) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxSayReq(
    val machine: String,
    val sid: String,
    val text: String,
    val attachments: List<String>? = null,
    val rewind: Rewind? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxSayReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("attachments", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("rewind", { opt(Rewind.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> OutboxSayReq(a[0] as String, a[1] as String, a[2] as String, a[3] as List<String>?, a[4] as Rewind?) },
            { v -> arrayOf(v.machine, v.sid, v.text, v.attachments, v.rewind) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxShown(
    val machine: String,
    val sid: String,
    val rows: List<OutboxRow>,
    val landed: List<OutboxLanded>,
    val editHeld: List<String>,
    val editUnclear: List<String>,
    val ends: List<OutboxNote>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxShown> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("rows", { arr(OutboxRow.ADAPTER) }, optional = false, nullable = false),
            Field("landed", { arr(OutboxLanded.ADAPTER) }, optional = false, nullable = false),
            Field("editHeld", { arr(Str) }, optional = false, nullable = false),
            Field("editUnclear", { arr(Str) }, optional = false, nullable = false),
            Field("ends", { arr(OutboxNote.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> OutboxShown(a[0] as String, a[1] as String, a[2] as List<OutboxRow>, a[3] as List<OutboxLanded>, a[4] as List<String>, a[5] as List<String>, a[6] as List<OutboxNote>) },
            { v -> arrayOf(v.machine, v.sid, v.rows, v.landed, v.editHeld, v.editUnclear, v.ends) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxViewReq(
    val machine: String,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxViewReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> OutboxViewReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxWithdrawReq(
    val machine: String,
    val sid: String,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxWithdrawReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> OutboxWithdrawReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.machine, v.sid, v.id) },
        )
    }
}

sealed interface OutboxWithdrawn {
    /** 判别格（`at`）那个词。 */
    val at: String

    @Suppress("UNCHECKED_CAST")
    data class Back(
        val queue: QueueList? = null,
    ) : OutboxWithdrawn, Ordered {
        override val at: String get() = "back"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class In(
        val said: String,
        val queue: QueueList,
    ) : OutboxWithdrawn, Ordered {
        override val at: String get() = "in"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Lost(
        val said: String,
        val detail: String,
    ) : OutboxWithdrawn, Ordered {
        override val at: String get() = "lost"
        override var wireOrder: IntArray? = null
    }
    data object Ignored : OutboxWithdrawn {
        override val at: String get() = "ignored"
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxWithdrawn> =
            tagged<OutboxWithdrawn>(
                "at",
                listOf(
                Variant("back", OutboxWithdrawn.Back::class.java, obj(
                        listOf(
                        Field("at", { tag("back") }, optional = false, nullable = false),
                        Field("queue", { opt(QueueList.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> OutboxWithdrawn.Back(a[1] as QueueList?) },
                        { v -> arrayOf("back", v.queue) },
                    )),
                Variant("in", OutboxWithdrawn.In::class.java, obj(
                        listOf(
                        Field("at", { tag("in") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("queue", { QueueList.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> OutboxWithdrawn.In(a[1] as String, a[2] as QueueList) },
                        { v -> arrayOf("in", v.said, v.queue) },
                    )),
                Variant("lost", OutboxWithdrawn.Lost::class.java, obj(
                        listOf(
                        Field("at", { tag("lost") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxWithdrawn.Lost(a[1] as String, a[2] as String) },
                        { v -> arrayOf("lost", v.said, v.detail) },
                    )),
                Variant("ignored", OutboxWithdrawn.Ignored::class.java, obj(
                        listOf(
                        Field("at", { tag("ignored") }, optional = false, nullable = false),
                        ),
                        { OutboxWithdrawn.Ignored },
                        { arrayOf("ignored") },
                    )),
                ),
            )
    }
}

sealed interface OutcomeReply {
    /** 判别格（`state`）那个词。 */
    val state: String

    @Suppress("UNCHECKED_CAST")
    data class Done(
        val reply: Raw,
        val atMs: Long,
    ) : OutcomeReply, Ordered {
        override val state: String get() = "done"
        override var wireOrder: IntArray? = null
    }
    data object Unseen : OutcomeReply {
        override val state: String get() = "unseen"
    }
    data object Doing : OutcomeReply {
        override val state: String get() = "doing"
    }
    data object Cut : OutcomeReply {
        override val state: String get() = "cut"
    }

    companion object {
        val ADAPTER: JsonAdapter<OutcomeReply> =
            tagged<OutcomeReply>(
                "state",
                listOf(
                Variant("done", OutcomeReply.Done::class.java, obj(
                        listOf(
                        Field("state", { tag("done") }, optional = false, nullable = false),
                        Field("reply", { RawJson }, optional = false, nullable = false),
                        Field("atMs", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> OutcomeReply.Done(a[1] as Raw, a[2] as Long) },
                        { v -> arrayOf("done", v.reply, v.atMs) },
                    )),
                Variant("unseen", OutcomeReply.Unseen::class.java, obj(
                        listOf(
                        Field("state", { tag("unseen") }, optional = false, nullable = false),
                        ),
                        { OutcomeReply.Unseen },
                        { arrayOf("unseen") },
                    )),
                Variant("doing", OutcomeReply.Doing::class.java, obj(
                        listOf(
                        Field("state", { tag("doing") }, optional = false, nullable = false),
                        ),
                        { OutcomeReply.Doing },
                        { arrayOf("doing") },
                    )),
                Variant("cut", OutcomeReply.Cut::class.java, obj(
                        listOf(
                        Field("state", { tag("cut") }, optional = false, nullable = false),
                        ),
                        { OutcomeReply.Cut },
                        { arrayOf("cut") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutcomeReq(
    val cmd: String,
    val key: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutcomeReq> = obj(
            listOf(
            Field("cmd", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            ),
            { a -> OutcomeReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.cmd, v.key) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Patch(
    val starred: Boolean? = null,
    val customTitle: String? = null,
    val autoAnswer: AutoAnswer? = null,
    val pinned: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Patch> = obj(
            listOf(
            Field("starred", { opt(Bool) }, optional = true, nullable = true),
            Field("customTitle", { opt(Str) }, optional = true, nullable = true),
            Field("autoAnswer", { opt(AutoAnswer.ADAPTER) }, optional = true, nullable = true),
            Field("pinned", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> Patch(a[0] as Boolean?, a[1] as String?, a[2] as AutoAnswer?, a[3] as Boolean?) },
            { v -> arrayOf(v.starred, v.customTitle, v.autoAnswer, v.pinned) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PendingCall(
    val id: String,
    val name: String,
    val what: String?,
    val at: String?,
    val atMs: Long?,
    val state: StepWait,
    val why: UnclearWhy?,
    val text: String?,
    val whyText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PendingCall> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("what", { opt(Str) }, optional = false, nullable = true),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            Field("atMs", { opt(Lng) }, optional = false, nullable = true),
            Field("state", { StepWait.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(UnclearWhy.ADAPTER) }, optional = false, nullable = true),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("whyText", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PendingCall(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Long?, a[5] as StepWait, a[6] as UnclearWhy?, a[7] as String?, a[8] as String?) },
            { v -> arrayOf(v.id, v.name, v.what, v.at, v.atMs, v.state, v.why, v.text, v.whyText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Placed(
    val sid: String,
    val rank: String? = null,
    val join: String? = null,
    val leave: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Placed> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("rank", { opt(Str) }, optional = true, nullable = true),
            Field("join", { opt(Str) }, optional = true, nullable = true),
            Field("leave", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Placed(a[0] as String, a[1] as String?, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.sid, v.rank, v.join, v.leave) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanTitle(
    val waiting: String,
    val approved: String,
    val kept: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanTitle> = obj(
            listOf(
            Field("waiting", { Str }, optional = false, nullable = false),
            Field("approved", { Str }, optional = false, nullable = false),
            Field("kept", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanTitle(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.waiting, v.approved, v.kept) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PolicySet(
    val policy: PsExecPolicy,
    val setError: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PolicySet> = obj(
            listOf(
            Field("policy", { PsExecPolicy.ADAPTER }, optional = false, nullable = false),
            Field("setError", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PolicySet(a[0] as PsExecPolicy, a[1] as String?) },
            { v -> arrayOf(v.policy, v.setError) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PolicySetReq(
    val host: PsHost,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PolicySetReq> = obj(
            listOf(
            Field("host", { PsHost.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PolicySetReq(a[0] as PsHost) },
            { v -> arrayOf(v.host) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Preview(
    val screen: String,
    val cols: Int,
    val rows: Int,
    val cursor: Cursor,
    val lines: List<ScreenLine>,
    val scrollbackLines: Long,
    val capped: Boolean,
    val capturedAtText: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Preview> = obj(
            listOf(
            Field("screen", { Str }, optional = false, nullable = false),
            Field("cols", { Int32 }, optional = false, nullable = false),
            Field("rows", { Int32 }, optional = false, nullable = false),
            Field("cursor", { Cursor.ADAPTER }, optional = false, nullable = false),
            Field("lines", { arr(ScreenLine.ADAPTER) }, optional = false, nullable = false),
            Field("scrollback_lines", { Lng }, optional = false, nullable = false),
            Field("capped", { Bool }, optional = false, nullable = false),
            Field("captured_at_text", { Str }, optional = false, nullable = false),
            ),
            { a -> Preview(a[0] as String, a[1] as Int, a[2] as Int, a[3] as Cursor, a[4] as List<ScreenLine>, a[5] as Long, a[6] as Boolean, a[7] as String) },
            { v -> arrayOf(v.screen, v.cols, v.rows, v.cursor, v.lines, v.scrollbackLines, v.capped, v.capturedAtText) },
        )
    }
}

sealed interface ProfileAccountPick {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Account(
        val name: String,
    ) : ProfileAccountPick, Ordered {
        override val kind: String get() = "account"
        override var wireOrder: IntArray? = null
    }
    data object Base : ProfileAccountPick {
        override val kind: String get() = "base"
    }

    companion object {
        val ADAPTER: JsonAdapter<ProfileAccountPick> =
            tagged<ProfileAccountPick>(
                "kind",
                listOf(
                Variant("account", ProfileAccountPick.Account::class.java, obj(
                        listOf(
                        Field("kind", { tag("account") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ProfileAccountPick.Account(a[1] as String) },
                        { v -> arrayOf("account", v.name) },
                    )),
                Variant("base", ProfileAccountPick.Base::class.java, obj(
                        listOf(
                        Field("kind", { tag("base") }, optional = false, nullable = false),
                        ),
                        { ProfileAccountPick.Base },
                        { arrayOf("base") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileAffected(
    val name: String,
    val changes: List<ProfileSlotChange>,
    val problem: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileAffected> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("changes", { arr(ProfileSlotChange.ADAPTER) }, optional = false, nullable = false),
            Field("problem", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfileAffected(a[0] as String, a[1] as List<ProfileSlotChange>, a[2] as String?) },
            { v -> arrayOf(v.name, v.changes, v.problem) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileBase(
    val name: String,
    val from: String?,
    val said: String,
    val selectable: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileBase> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("from", { opt(Str) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            Field("selectable", { Bool }, optional = false, nullable = false),
            ),
            { a -> ProfileBase(a[0] as String, a[1] as String?, a[2] as String, a[3] as Boolean) },
            { v -> arrayOf(v.name, v.from, v.said, v.selectable) },
        )
    }
}

enum class ProfileChildren(val wire: String) {
    REPARENT("reparent"),
    CASCADE("cascade"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ProfileChildren> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileCwdCase(
    val at: String,
    val to: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileCwdCase> = obj(
            listOf(
            Field("at", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileCwdCase(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.at, v.to) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileDrop(
    val label: String,
    val kids: List<String>,
    val restores: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileDrop> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("kids", { arr(Str) }, optional = false, nullable = false),
            Field("restores", { Bool }, optional = false, nullable = false),
            ),
            { a -> ProfileDrop(a[0] as String, a[1] as List<String>, a[2] as Boolean) },
            { v -> arrayOf(v.label, v.kids, v.restores) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileForm(
    val name: String,
    val from: String?,
    val account: ProfileAccountPick?,
    val tmux: ProfileTmuxPick?,
    val cwdIf: List<ProfileCwdCase>?,
    val cwd: String?,
    val agent: String?,
    val args: String?,
    val launcher: String?,
    val tmuxSize: String?,
    val detach: Boolean,
    val tab: Tab?,
    val tabGroup: String?,
    val say: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileForm> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("from", { opt(Str) }, optional = false, nullable = true),
            Field("account", { opt(ProfileAccountPick.ADAPTER) }, optional = false, nullable = true),
            Field("tmux", { opt(ProfileTmuxPick.ADAPTER) }, optional = false, nullable = true),
            Field("cwdIf", { opt(arr(ProfileCwdCase.ADAPTER)) }, optional = false, nullable = true),
            Field("cwd", { opt(Str) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = false, nullable = true),
            Field("args", { opt(Str) }, optional = false, nullable = true),
            Field("launcher", { opt(Str) }, optional = false, nullable = true),
            Field("tmuxSize", { opt(Str) }, optional = false, nullable = true),
            Field("detach", { Bool }, optional = false, nullable = false),
            Field("tab", { opt(Tab.ADAPTER) }, optional = false, nullable = true),
            Field("tabGroup", { opt(Str) }, optional = false, nullable = true),
            Field("say", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfileForm(a[0] as String, a[1] as String?, a[2] as ProfileAccountPick?, a[3] as ProfileTmuxPick?, a[4] as List<ProfileCwdCase>?, a[5] as String?, a[6] as String?, a[7] as String?, a[8] as String?, a[9] as String?, a[10] as Boolean, a[11] as Tab?, a[12] as String?, a[13] as String?) },
            { v -> arrayOf(v.name, v.from, v.account, v.tmux, v.cwdIf, v.cwd, v.agent, v.args, v.launcher, v.tmuxSize, v.detach, v.tab, v.tabGroup, v.say) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileInherit(
    val slot: ProfileSlotId,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileInherit> = obj(
            listOf(
            Field("slot", { ProfileSlotId.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileInherit(a[0] as ProfileSlotId, a[1] as String) },
            { v -> arrayOf(v.slot, v.said) },
        )
    }
}

enum class ProfileKind(val wire: String) {
    LINK("link"),
    FUNCTION("function"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ProfileKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileMergeRow(
    val key: String,
    val slot: ProfileSlotId,
    val label: String,
    val vals: List<String>,
    val said: String,
    val from: String,
    val fromSaid: String,
    val overriddenBy: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileMergeRow> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("slot", { ProfileSlotId.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("vals", { arr(Str) }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            Field("fromSaid", { Str }, optional = false, nullable = false),
            Field("overriddenBy", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfileMergeRow(a[0] as String, a[1] as ProfileSlotId, a[2] as String, a[3] as List<String>, a[4] as String, a[5] as String, a[6] as String, a[7] as String?) },
            { v -> arrayOf(v.key, v.slot, v.label, v.vals, v.said, v.from, v.fromSaid, v.overriddenBy) },
        )
    }
}

sealed interface ProfileOp {
    /** 判别格（`op`）那个词。 */
    val op: String

    @Suppress("UNCHECKED_CAST")
    data class Set(
        val was: String?,
        val form: ProfileForm,
    ) : ProfileOp, Ordered {
        override val op: String get() = "set"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Remove(
        val name: String,
        val children: ProfileChildren? = null,
    ) : ProfileOp, Ordered {
        override val op: String get() = "remove"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class SaveSet(
        val was: String?,
        val set: SetEdit,
    ) : ProfileOp, Ordered {
        override val op: String get() = "saveSet"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class RemoveSet(
        val name: String,
    ) : ProfileOp, Ordered {
        override val op: String get() = "removeSet"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ProfileOp> =
            tagged<ProfileOp>(
                "op",
                listOf(
                Variant("set", ProfileOp.Set::class.java, obj(
                        listOf(
                        Field("op", { tag("set") }, optional = false, nullable = false),
                        Field("was", { opt(Str) }, optional = false, nullable = true),
                        Field("form", { ProfileForm.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> ProfileOp.Set(a[1] as String?, a[2] as ProfileForm) },
                        { v -> arrayOf("set", v.was, v.form) },
                    )),
                Variant("remove", ProfileOp.Remove::class.java, obj(
                        listOf(
                        Field("op", { tag("remove") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("children", { opt(ProfileChildren.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> ProfileOp.Remove(a[1] as String, a[2] as ProfileChildren?) },
                        { v -> arrayOf("remove", v.name, v.children) },
                    )),
                Variant("saveSet", ProfileOp.SaveSet::class.java, obj(
                        listOf(
                        Field("op", { tag("saveSet") }, optional = false, nullable = false),
                        Field("was", { opt(Str) }, optional = false, nullable = true),
                        Field("set", { SetEdit.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> ProfileOp.SaveSet(a[1] as String?, a[2] as SetEdit) },
                        { v -> arrayOf("saveSet", v.was, v.set) },
                    )),
                Variant("removeSet", ProfileOp.RemoveSet::class.java, obj(
                        listOf(
                        Field("op", { tag("removeSet") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ProfileOp.RemoveSet(a[1] as String) },
                        { v -> arrayOf("removeSet", v.name) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileOwnItem(
    val key: String,
    val slot: ProfileSlotId,
    val vals: List<String>,
    val line: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileOwnItem> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("slot", { ProfileSlotId.ADAPTER }, optional = false, nullable = false),
            Field("vals", { arr(Str) }, optional = false, nullable = false),
            Field("line", { Lng }, optional = false, nullable = false),
            ),
            { a -> ProfileOwnItem(a[0] as String, a[1] as ProfileSlotId, a[2] as List<String>, a[3] as Long) },
            { v -> arrayOf(v.key, v.slot, v.vals, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileProblem(
    val line: Long?,
    val message: String,
    val detail: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileProblem> = obj(
            listOf(
            Field("line", { opt(Lng) }, optional = false, nullable = true),
            Field("message", { Str }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfileProblem(a[0] as Long?, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.line, v.message, v.detail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileResolved(
    val chain: List<String>,
    val rows: List<ProfileMergeRow>,
    val inherit: List<ProfileInherit>,
    val line: String?,
    val lineShort: String?,
    val lineError: String?,
    val problem: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileResolved> = obj(
            listOf(
            Field("chain", { arr(Str) }, optional = false, nullable = false),
            Field("rows", { arr(ProfileMergeRow.ADAPTER) }, optional = false, nullable = false),
            Field("inherit", { arr(ProfileInherit.ADAPTER) }, optional = false, nullable = false),
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("lineShort", { opt(Str) }, optional = false, nullable = true),
            Field("lineError", { opt(Str) }, optional = false, nullable = true),
            Field("problem", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfileResolved(a[0] as List<String>, a[1] as List<ProfileMergeRow>, a[2] as List<ProfileInherit>, a[3] as String?, a[4] as String?, a[5] as String?, a[6] as String?) },
            { v -> arrayOf(v.chain, v.rows, v.inherit, v.line, v.lineShort, v.lineError, v.problem) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileRow(
    val name: String,
    val from: String?,
    val own: List<ProfileOwnItem>,
    val agent: List<String>,
    val usable: Boolean,
    val problem: ProfileProblem?,
    val badge: String?,
    val drop: ProfileDrop?,
    val kind: ProfileKind,
    val functionWhy: String?,
    val functionLine: String?,
    val said: String,
    val form: ProfileForm,
    val start: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileRow> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("from", { opt(Str) }, optional = false, nullable = true),
            Field("own", { arr(ProfileOwnItem.ADAPTER) }, optional = false, nullable = false),
            Field("agent", { arr(Str) }, optional = false, nullable = false),
            Field("usable", { Bool }, optional = false, nullable = false),
            Field("problem", { opt(ProfileProblem.ADAPTER) }, optional = false, nullable = true),
            Field("badge", { opt(Str) }, optional = false, nullable = true),
            Field("drop", { opt(ProfileDrop.ADAPTER) }, optional = false, nullable = true),
            Field("kind", { ProfileKind.ADAPTER }, optional = false, nullable = false),
            Field("functionWhy", { opt(Str) }, optional = false, nullable = true),
            Field("functionLine", { opt(Str) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            Field("form", { ProfileForm.ADAPTER }, optional = false, nullable = false),
            Field("start", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileRow(a[0] as String, a[1] as String?, a[2] as List<ProfileOwnItem>, a[3] as List<String>, a[4] as Boolean, a[5] as ProfileProblem?, a[6] as String?, a[7] as ProfileDrop?, a[8] as ProfileKind, a[9] as String?, a[10] as String?, a[11] as String, a[12] as ProfileForm, a[13] as String) },
            { v -> arrayOf(v.name, v.from, v.own, v.agent, v.usable, v.problem, v.badge, v.drop, v.kind, v.functionWhy, v.functionLine, v.said, v.form, v.start) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileSlot(
    val id: ProfileSlotId,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileSlot> = obj(
            listOf(
            Field("id", { ProfileSlotId.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileSlot(a[0] as ProfileSlotId, a[1] as String) },
            { v -> arrayOf(v.id, v.label) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileSlotChange(
    val slot: ProfileSlotId,
    val label: String,
    val before: String,
    val after: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileSlotChange> = obj(
            listOf(
            Field("slot", { ProfileSlotId.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("before", { Str }, optional = false, nullable = false),
            Field("after", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileSlotChange(a[0] as ProfileSlotId, a[1] as String, a[2] as String, a[3] as String) },
            { v -> arrayOf(v.slot, v.label, v.before, v.after) },
        )
    }
}

enum class ProfileSlotId(val wire: String) {
    ACCOUNT("account"),
    TMUX("tmux"),
    CWD_IF("cwdIf"),
    CWD("cwd"),
    AGENT("agent"),
    ARGS("args"),
    LAUNCHER("launcher"),
    TMUX_SIZE("tmuxSize"),
    DETACH("detach"),
    TAB("tab"),
    TAB_GROUP("tabGroup"),
    SAY("say"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ProfileSlotId> = enumOf(entries) { it.wire }
    }
}

enum class ProfileTmuxMode(val wire: String) {
    AUTO("auto"),
    FIXED("fixed"),
    BASE("base"),
    HOSTED("hosted"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ProfileTmuxMode> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileTmuxNaming(
    val mode: ProfileTmuxMode,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileTmuxNaming> = obj(
            listOf(
            Field("mode", { ProfileTmuxMode.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileTmuxNaming(a[0] as ProfileTmuxMode, a[1] as String) },
            { v -> arrayOf(v.mode, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfileTmuxPick(
    val mode: ProfileTmuxMode,
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfileTmuxPick> = obj(
            listOf(
            Field("mode", { ProfileTmuxMode.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfileTmuxPick(a[0] as ProfileTmuxMode, a[1] as String) },
            { v -> arrayOf(v.mode, v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesBases(
    val bases: List<ProfileBase>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesBases> = obj(
            listOf(
            Field("bases", { arr(ProfileBase.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ProfilesBases(a[0] as List<ProfileBase>) },
            { v -> arrayOf(v.bases) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesBasesReq(
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesBasesReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> ProfilesBasesReq(a[0] as String) },
            { v -> arrayOf(v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesBook(
    val path: String,
    val pathShown: String,
    val rev: String?,
    val editedAt: String?,
    val fileProblem: ProfileProblem?,
    val profiles: List<ProfileRow>,
    val sets: List<SetOut>,
    val binDir: String,
    val accounts: List<String>,
    val tmux: Boolean?,
    val slots: List<ProfileSlot>,
    val tmuxNaming: List<ProfileTmuxNaming>,
    val start: ProfileForm,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesBook> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("pathShown", { Str }, optional = false, nullable = false),
            Field("rev", { opt(Str) }, optional = false, nullable = true),
            Field("editedAt", { opt(Str) }, optional = false, nullable = true),
            Field("fileProblem", { opt(ProfileProblem.ADAPTER) }, optional = false, nullable = true),
            Field("profiles", { arr(ProfileRow.ADAPTER) }, optional = false, nullable = false),
            Field("sets", { arr(SetOut.ADAPTER) }, optional = false, nullable = false),
            Field("binDir", { Str }, optional = false, nullable = false),
            Field("accounts", { arr(Str) }, optional = false, nullable = false),
            Field("tmux", { opt(Bool) }, optional = false, nullable = true),
            Field("slots", { arr(ProfileSlot.ADAPTER) }, optional = false, nullable = false),
            Field("tmuxNaming", { arr(ProfileTmuxNaming.ADAPTER) }, optional = false, nullable = false),
            Field("start", { ProfileForm.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ProfilesBook(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as ProfileProblem?, a[5] as List<ProfileRow>, a[6] as List<SetOut>, a[7] as String, a[8] as List<String>, a[9] as Boolean?, a[10] as List<ProfileSlot>, a[11] as List<ProfileTmuxNaming>, a[12] as ProfileForm) },
            { v -> arrayOf(v.path, v.pathShown, v.rev, v.editedAt, v.fileProblem, v.profiles, v.sets, v.binDir, v.accounts, v.tmux, v.slots, v.tmuxNaming, v.start) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesImpact(
    val affected: List<ProfileAffected>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesImpact> = obj(
            listOf(
            Field("affected", { arr(ProfileAffected.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ProfilesImpact(a[0] as List<ProfileAffected>) },
            { v -> arrayOf(v.affected) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesImpactReq(
    val changes: List<ProfileOp>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesImpactReq> = obj(
            listOf(
            Field("changes", { arr(ProfileOp.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ProfilesImpactReq(a[0] as List<ProfileOp>) },
            { v -> arrayOf(v.changes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesResolveReq(
    val name: String,
    val edit: ProfileForm? = null,
    val at: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesResolveReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("edit", { opt(ProfileForm.ADAPTER) }, optional = true, nullable = true),
            Field("at", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ProfilesResolveReq(a[0] as String, a[1] as ProfileForm?, a[2] as String?) },
            { v -> arrayOf(v.name, v.edit, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesWriteDone(
    val rev: String?,
    val reload: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesWriteDone> = obj(
            listOf(
            Field("rev", { opt(Str) }, optional = false, nullable = true),
            Field("reload", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfilesWriteDone(a[0] as String?, a[1] as String?) },
            { v -> arrayOf(v.rev, v.reload) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProfilesWriteReq(
    val changes: List<ProfileOp>,
    val ifRev: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProfilesWriteReq> = obj(
            listOf(
            Field("changes", { arr(ProfileOp.ADAPTER) }, optional = false, nullable = false),
            Field("ifRev", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ProfilesWriteReq(a[0] as List<ProfileOp>, a[1] as String?) },
            { v -> arrayOf(v.changes, v.ifRev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProseHlReq(
    val codes: List<HlCode>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProseHlReq> = obj(
            listOf(
            Field("codes", { arr(HlCode.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ProseHlReq(a[0] as List<HlCode>) },
            { v -> arrayOf(v.codes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PsExecPolicy(
    val host: PsHost,
    val effective: String?,
    val loads: Boolean?,
    val groupPolicy: Boolean,
    val error: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PsExecPolicy> = obj(
            listOf(
            Field("host", { PsHost.ADAPTER }, optional = false, nullable = false),
            Field("effective", { opt(Str) }, optional = false, nullable = true),
            Field("loads", { opt(Bool) }, optional = false, nullable = true),
            Field("groupPolicy", { Bool }, optional = false, nullable = false),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PsExecPolicy(a[0] as PsHost, a[1] as String?, a[2] as Boolean?, a[3] as Boolean, a[4] as String?) },
            { v -> arrayOf(v.host, v.effective, v.loads, v.groupPolicy, v.error) },
        )
    }
}

enum class PsHost(val wire: String) {
    POWERSHELL("powershell"),
    PWSH("pwsh"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PsHost> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class QueueCancelled(
    val cancelled: Boolean,
    val said: String,
    val queue: QueueList,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QueueCancelled> = obj(
            listOf(
            Field("cancelled", { Bool }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("queue", { QueueList.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QueueCancelled(a[0] as Boolean, a[1] as String, a[2] as QueueList) },
            { v -> arrayOf(v.cancelled, v.said, v.queue) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QueueItem(
    val seq: Long? = null,
    val id: String,
    val end: String,
    val text: String,
    val attachments: List<String>? = null,
    val rewind: Rewind? = null,
    val state: QueueState,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QueueItem> = obj(
            listOf(
            Field("seq", { opt(U64) }, optional = true, nullable = true),
            Field("id", { Str }, optional = false, nullable = false),
            Field("end", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("attachments", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("rewind", { opt(Rewind.ADAPTER) }, optional = true, nullable = true),
            Field("state", { QueueState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> QueueItem(a[0] as Long?, a[1] as String, a[2] as String, a[3] as String, a[4] as List<String>?, a[5] as Rewind?, a[6] as QueueState, a[7] as String) },
            { v -> arrayOf(v.seq, v.id, v.end, v.text, v.attachments, v.rewind, v.state, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QueueList(
    val items: List<QueueItem>,
    val sent: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QueueList> = obj(
            listOf(
            Field("items", { arr(QueueItem.ADAPTER) }, optional = false, nullable = false),
            Field("sent", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> QueueList(a[0] as List<QueueItem>, a[1] as List<String>) },
            { v -> arrayOf(v.items, v.sent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QueuePut(
    val outcome: QueuePutOutcome,
    val seq: Long? = null,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QueuePut> = obj(
            listOf(
            Field("outcome", { QueuePutOutcome.ADAPTER }, optional = false, nullable = false),
            Field("seq", { opt(U64) }, optional = true, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> QueuePut(a[0] as QueuePutOutcome, a[1] as Long?, a[2] as String) },
            { v -> arrayOf(v.outcome, v.seq, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ReadRow(
    val end: Long?,
    val hash: Long,
    val record: LineRecord? = null,
    val cwd: String? = null,
    val cells: List<RecordCell>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReadRow> = obj(
            listOf(
            Field("end", { opt(U64) }, optional = false, nullable = true),
            Field("hash", { U64 }, optional = false, nullable = false),
            Field("record", { opt(LineRecord.ADAPTER) }, optional = true, nullable = true),
            Field("cwd", { opt(Str) }, optional = true, nullable = true),
            Field("cells", { opt(arr(RecordCell.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> ReadRow(a[0] as Long?, a[1] as Long, a[2] as LineRecord?, a[3] as String?, a[4] as List<RecordCell>?) },
            { v -> arrayOf(v.end, v.hash, v.record, v.cwd, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RecentDir(
    val cwd: String,
    val shown: String,
    val lastText: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RecentDir> = obj(
            listOf(
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("shown", { Str }, optional = false, nullable = false),
            Field("lastText", { Str }, optional = false, nullable = false),
            ),
            { a -> RecentDir(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.cwd, v.shown, v.lastText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RecordCell(
    val plugin: RecordCellPlugin,
    val cells: List<TranslateCell>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RecordCell> = obj(
            listOf(
            Field("plugin", { RecordCellPlugin.ADAPTER }, optional = false, nullable = false),
            Field("cells", { arr(TranslateCell.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RecordCell(a[0] as RecordCellPlugin, a[1] as List<TranslateCell>) },
            { v -> arrayOf(v.plugin, v.cells) },
        )
    }
}

enum class RecordClass(val wire: String) {
    SAID("said"),
    REPLY("reply"),
    RETRY("retry"),
    TITLE("title"),
    UNREAD("unread"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RecordClass> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class RecordLine(
    val sessionId: String,
    val path: String,
    val seq: Long,
    val end: Long?,
    val cwd: String?,
    val record: LineRecord,
    val cells: List<RecordCell>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RecordLine> = obj(
            listOf(
            Field("session_id", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            Field("end", { opt(U64) }, optional = false, nullable = true),
            Field("cwd", { opt(Str) }, optional = false, nullable = true),
            Field("record", { LineRecord.ADAPTER }, optional = false, nullable = false),
            Field("cells", { opt(arr(RecordCell.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> RecordLine(a[0] as String, a[1] as String, a[2] as Long, a[3] as Long?, a[4] as String?, a[5] as LineRecord, a[6] as List<RecordCell>?) },
            { v -> arrayOf(v.sessionId, v.path, v.seq, v.end, v.cwd, v.record, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RecordProbe(
    val present: Boolean,
    val root: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RecordProbe> = obj(
            listOf(
            Field("present", { Bool }, optional = false, nullable = false),
            Field("root", { Str }, optional = false, nullable = false),
            ),
            { a -> RecordProbe(a[0] as Boolean, a[1] as String) },
            { v -> arrayOf(v.present, v.root) },
        )
    }
}

enum class Refused(val wire: String) {
    NOT_YOURS("not_yours"),
    NOT_MANAGED("not_managed"),
    OTHER_WINDOWS("other_windows"),
    NOT_KNOWN("not_known"),
    AMBIGUOUS("ambiguous"),
    ENDED("ended"),
    SCREEN_CHANGED("screen_changed"),
    WAITING("waiting"),
    HELD_ELSEWHERE("held_elsewhere"),
    HOST_OUTDATED("host_outdated"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Refused> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ReplyError(
    val status: Int? = null,
    val title: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReplyError> = obj(
            listOf(
            Field("status", { opt(Int32) }, optional = true, nullable = true),
            Field("title", { Str }, optional = false, nullable = false),
            ),
            { a -> ReplyError(a[0] as Int?, a[1] as String) },
            { v -> arrayOf(v.status, v.title) },
        )
    }
}

enum class ResultKind(val wire: String) {
    LAUNCHED("launched"),
    HANDBACK("handback"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ResultKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ResumeWith(
    val model: String? = null,
    val permissionMode: String? = null,
    val end: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ResumeWith> = obj(
            listOf(
            Field("model", { opt(Str) }, optional = true, nullable = true),
            Field("permissionMode", { opt(Str) }, optional = true, nullable = true),
            Field("end", { U64 }, optional = false, nullable = false),
            ),
            { a -> ResumeWith(a[0] as String?, a[1] as String?, a[2] as Long) },
            { v -> arrayOf(v.model, v.permissionMode, v.end) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ResyncReq(
    val sid: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ResyncReq> = obj(
            listOf(
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ResyncReq(a[0] as String?) },
            { v -> arrayOf(v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Resynced(
    val added: Long,
    val removed: Long,
    val said: String,
    val unavailable: List<Unavailable>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Resynced> = obj(
            listOf(
            Field("added", { Lng }, optional = false, nullable = false),
            Field("removed", { Lng }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("unavailable", { arr(Unavailable.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Resynced(a[0] as Long, a[1] as Long, a[2] as String, a[3] as List<Unavailable>) },
            { v -> arrayOf(v.added, v.removed, v.said, v.unavailable) },
        )
    }
}

enum class RetryOutcome(val wire: String) {
    RETRYING("retrying"),
    RECOVERED("recovered"),
    FAILED("failed"),
    INTERRUPTED("interrupted"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RetryOutcome> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class RetryRun(
    val id: String,
    val outcome: RetryOutcome,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RetryRun> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("outcome", { RetryOutcome.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> RetryRun(a[0] as String, a[1] as RetryOutcome, a[2] as String) },
            { v -> arrayOf(v.id, v.outcome, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Rewind(
    val to: String,
    val how: RewindHow,
    val `when`: RewindWhen,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Rewind> = obj(
            listOf(
            Field("to", { Str }, optional = false, nullable = false),
            Field("how", { RewindHow.ADAPTER }, optional = false, nullable = false),
            Field("when", { RewindWhen.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Rewind(a[0] as String, a[1] as RewindHow, a[2] as RewindWhen) },
            { v -> arrayOf(v.to, v.how, v.`when`) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RewindChoiceRow(
    val how: RewindHow,
    val text: String,
    val default: Boolean,
    val enabled: Boolean,
    val why: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RewindChoiceRow> = obj(
            listOf(
            Field("how", { RewindHow.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("default", { Bool }, optional = false, nullable = false),
            Field("enabled", { Bool }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RewindChoiceRow(a[0] as RewindHow, a[1] as String, a[2] as Boolean, a[3] as Boolean, a[4] as String?) },
            { v -> arrayOf(v.how, v.text, v.default, v.enabled, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RewindOptions(
    val how: List<RewindChoiceRow>,
    val `when`: List<RewindWhenRow>,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RewindOptions> = obj(
            listOf(
            Field("how", { arr(RewindChoiceRow.ADAPTER) }, optional = false, nullable = false),
            Field("when", { arr(RewindWhenRow.ADAPTER) }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RewindOptions(a[0] as List<RewindChoiceRow>, a[1] as List<RewindWhenRow>, a[2] as String?) },
            { v -> arrayOf(v.how, v.`when`, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RewindWhenRow(
    val `when`: RewindWhen,
    val text: String,
    val default: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RewindWhenRow> = obj(
            listOf(
            Field("when", { RewindWhen.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("default", { Bool }, optional = false, nullable = false),
            ),
            { a -> RewindWhenRow(a[0] as RewindWhen, a[1] as String, a[2] as Boolean) },
            { v -> arrayOf(v.`when`, v.text, v.default) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RowArchive(
    val archived: Boolean,
    val label: String,
    val failed: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RowArchive> = obj(
            listOf(
            Field("archived", { Bool }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("failed", { Str }, optional = false, nullable = false),
            ),
            { a -> RowArchive(a[0] as Boolean, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.archived, v.label, v.failed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RowEdit(
    val cwd: String,
    val alias: String,
    val n: Int,
    val tabGroup: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RowEdit> = obj(
            listOf(
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("alias", { Str }, optional = false, nullable = false),
            Field("n", { Int32 }, optional = false, nullable = false),
            Field("tabGroup", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> RowEdit(a[0] as String, a[1] as String, a[2] as Int, a[3] as String?) },
            { v -> arrayOf(v.cwd, v.alias, v.n, v.tabGroup) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RowLaunched(
    val cwd: String,
    val alias: String,
    val group: GroupRef?,
    val opened: List<Opened>,
    val failed: List<Failed>,
    val blocked: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RowLaunched> = obj(
            listOf(
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("alias", { Str }, optional = false, nullable = false),
            Field("group", { opt(GroupRef.ADAPTER) }, optional = false, nullable = true),
            Field("opened", { arr(Opened.ADAPTER) }, optional = false, nullable = false),
            Field("failed", { arr(Failed.ADAPTER) }, optional = false, nullable = false),
            Field("blocked", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> RowLaunched(a[0] as String, a[1] as String, a[2] as GroupRef?, a[3] as List<Opened>, a[4] as List<Failed>, a[5] as String?) },
            { v -> arrayOf(v.cwd, v.alias, v.group, v.opened, v.failed, v.blocked) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RowPlan(
    val cwd: String,
    val alias: String,
    val want: Int,
    val have: Int,
    val more: Int,
    val group: String,
    val blocked: String?,
    val said: String,
    val haveSaid: String,
    val moreSaid: String,
    val canMore: Boolean,
    val moreWhy: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RowPlan> = obj(
            listOf(
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("alias", { Str }, optional = false, nullable = false),
            Field("want", { Int32 }, optional = false, nullable = false),
            Field("have", { Int32 }, optional = false, nullable = false),
            Field("more", { Int32 }, optional = false, nullable = false),
            Field("group", { Str }, optional = false, nullable = false),
            Field("blocked", { opt(Str) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            Field("haveSaid", { Str }, optional = false, nullable = false),
            Field("moreSaid", { Str }, optional = false, nullable = false),
            Field("canMore", { Bool }, optional = false, nullable = false),
            Field("moreWhy", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> RowPlan(a[0] as String, a[1] as String, a[2] as Int, a[3] as Int, a[4] as Int, a[5] as String, a[6] as String?, a[7] as String, a[8] as String, a[9] as String, a[10] as Boolean, a[11] as String?) },
            { v -> arrayOf(v.cwd, v.alias, v.want, v.have, v.more, v.group, v.blocked, v.said, v.haveSaid, v.moreSaid, v.canMore, v.moreWhy) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Rules(
    val childTab: Tab,
    val bgTab: Tab,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Rules> = obj(
            listOf(
            Field("childTab", { Tab.ADAPTER }, optional = false, nullable = false),
            Field("bgTab", { Tab.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Rules(a[0] as Tab, a[1] as Tab) },
            { v -> arrayOf(v.childTab, v.bgTab) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunRow(
    val record: LineRecord,
    val rid: String? = null,
    val cells: List<RecordCell>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunRow> = obj(
            listOf(
            Field("record", { LineRecord.ADAPTER }, optional = false, nullable = false),
            Field("rid", { opt(Str) }, optional = true, nullable = true),
            Field("cells", { opt(arr(RecordCell.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> RunRow(a[0] as LineRecord, a[1] as String?, a[2] as List<RecordCell>?) },
            { v -> arrayOf(v.record, v.rid, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SaidPart(
    val text: String,
    val fold: TextFold? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SaidPart> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("fold", { opt(TextFold.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> SaidPart(a[0] as String, a[1] as TextFold?) },
            { v -> arrayOf(v.text, v.fold) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenLine(
    val text: String,
    val spans: List<Span>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenLine> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("spans", { opt(arr(Span.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> ScreenLine(a[0] as String, a[1] as List<Span>?) },
            { v -> arrayOf(v.text, v.spans) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SearchDown(
    val origin: String,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SearchDown> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> SearchDown(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.origin, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SearchHit(
    val uuid: String,
    val who: String,
    val before: String,
    val matched: String,
    val after: String,
    val tool: String? = null,
    val offset: Long,
    val line: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SearchHit> = obj(
            listOf(
            Field("uuid", { Str }, optional = false, nullable = false),
            Field("who", { Str }, optional = false, nullable = false),
            Field("before", { Str }, optional = false, nullable = false),
            Field("matched", { Str }, optional = false, nullable = false),
            Field("after", { Str }, optional = false, nullable = false),
            Field("tool", { opt(Str) }, optional = true, nullable = true),
            Field("offset", { U64 }, optional = false, nullable = false),
            Field("line", { U64 }, optional = false, nullable = false),
            ),
            { a -> SearchHit(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as String?, a[6] as Long, a[7] as Long) },
            { v -> arrayOf(v.uuid, v.who, v.before, v.matched, v.after, v.tool, v.offset, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SearchRow(
    val atText: String,
    val spanText: String,
    val label: String,
    val starred: Boolean,
    val hidden: Hidden?,
    val archive: RowArchive?,
    val agent: String,
    val sessionId: String,
    val projectPath: String,
    val projectName: String,
    val jsonlPath: String,
    val title: String,
    val updatedAt: Long,
    val hits: List<SearchHit>,
    val moreHits: Int,
    val hitsTruncated: Boolean,
    val isBg: Boolean,
    val can: Can,
    val face: SessionFace,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SearchRow> = obj(
            listOf(
            Field("atText", { Str }, optional = false, nullable = false),
            Field("spanText", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("starred", { Bool }, optional = false, nullable = false),
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = false, nullable = true),
            Field("archive", { opt(RowArchive.ADAPTER) }, optional = false, nullable = true),
            Field("agent", { Str }, optional = false, nullable = false),
            Field("sessionId", { Str }, optional = false, nullable = false),
            Field("projectPath", { Str }, optional = false, nullable = false),
            Field("projectName", { Str }, optional = false, nullable = false),
            Field("jsonlPath", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("updatedAt", { Lng }, optional = false, nullable = false),
            Field("hits", { arr(SearchHit.ADAPTER) }, optional = false, nullable = false),
            Field("moreHits", { Int32 }, optional = false, nullable = false),
            Field("hitsTruncated", { Bool }, optional = false, nullable = false),
            Field("isBg", { Bool }, optional = false, nullable = false),
            Field("can", { Can.ADAPTER }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SearchRow(a[0] as String, a[1] as String, a[2] as String, a[3] as Boolean, a[4] as Hidden?, a[5] as RowArchive?, a[6] as String, a[7] as String, a[8] as String, a[9] as String, a[10] as String, a[11] as String, a[12] as Long, a[13] as List<SearchHit>, a[14] as Int, a[15] as Boolean, a[16] as Boolean, a[17] as Can, a[18] as SessionFace) },
            { v -> arrayOf(v.atText, v.spanText, v.label, v.starred, v.hidden, v.archive, v.agent, v.sessionId, v.projectPath, v.projectName, v.jsonlPath, v.title, v.updatedAt, v.hits, v.moreHits, v.hitsTruncated, v.isBg, v.can, v.face) },
        )
    }
}

enum class SearchScope(val wire: String) {
    USER("user"),
    ASSISTANT("assistant"),
    REPORT("report"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SearchScope> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SegHl(
    val hl: List<List<Long>>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SegHl> = obj(
            listOf(
            Field("hl", { arr(arr(Lng)) }, optional = false, nullable = false),
            ),
            { a -> SegHl(a[0] as List<List<Long>>) },
            { v -> arrayOf(v.hl) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Sent(
    val result: SentResult,
    val why: Refused? = null,
    val said: String? = null,
    val note: String,
    val screen: String? = null,
    val acts: List<SentAct>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Sent> = obj(
            listOf(
            Field("result", { SentResult.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(Refused.ADAPTER) }, optional = true, nullable = true),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            Field("note", { Str }, optional = false, nullable = false),
            Field("screen", { opt(Str) }, optional = true, nullable = true),
            Field("acts", { opt(arr(SentAct.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> Sent(a[0] as SentResult, a[1] as Refused?, a[2] as String?, a[3] as String, a[4] as String?, a[5] as List<SentAct>?) },
            { v -> arrayOf(v.result, v.why, v.said, v.note, v.screen, v.acts) },
        )
    }
}

enum class SentAct(val wire: String) {
    RETRY("retry"),
    RECAPTURE("recapture"),
    RELIST("relist"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SentAct> = enumOf(entries) { it.wire }
    }
}

enum class SentResult(val wire: String) {
    DELIVERED("delivered"),
    UNSURE("unsure"),
    REFUSED("refused"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SentResult> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAct(
    val say: String,
    val confirm: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAct> = obj(
            listOf(
            Field("say", { Str }, optional = false, nullable = false),
            Field("confirm", { Bool }, optional = false, nullable = false),
            ),
            { a -> SessionAct(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.say, v.confirm) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionCommand(
    val name: String,
    val text: String?,
    val scope: CommandScope,
    val scopeText: String,
    val confirm: Boolean,
    val needsArgsText: String?,
    val confirmText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionCommand> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("scope", { CommandScope.ADAPTER }, optional = false, nullable = false),
            Field("scopeText", { Str }, optional = false, nullable = false),
            Field("confirm", { Bool }, optional = false, nullable = false),
            Field("needsArgsText", { opt(Str) }, optional = false, nullable = true),
            Field("confirmText", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SessionCommand(a[0] as String, a[1] as String?, a[2] as CommandScope, a[3] as String, a[4] as Boolean, a[5] as String?, a[6] as String?) },
            { v -> arrayOf(v.name, v.text, v.scope, v.scopeText, v.confirm, v.needsArgsText, v.confirmText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionCommands(
    val commands: List<SessionCommand>,
    val skills: List<SessionSkill>,
    val skillsSlash: Boolean,
    val problems: List<String>,
    val compact: SessionAct?,
    val clear: SessionAct?,
    val shellPrefix: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionCommands> = obj(
            listOf(
            Field("commands", { arr(SessionCommand.ADAPTER) }, optional = false, nullable = false),
            Field("skills", { arr(SessionSkill.ADAPTER) }, optional = false, nullable = false),
            Field("skillsSlash", { Bool }, optional = false, nullable = false),
            Field("problems", { arr(Str) }, optional = false, nullable = false),
            Field("compact", { opt(SessionAct.ADAPTER) }, optional = false, nullable = true),
            Field("clear", { opt(SessionAct.ADAPTER) }, optional = false, nullable = true),
            Field("shellPrefix", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionCommands(a[0] as List<SessionCommand>, a[1] as List<SessionSkill>, a[2] as Boolean, a[3] as List<String>, a[4] as SessionAct?, a[5] as SessionAct?, a[6] as String?) },
            { v -> arrayOf(v.commands, v.skills, v.skillsSlash, v.problems, v.compact, v.clear, v.shellPrefix) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionCommandsReq(
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionCommandsReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionCommandsReq(a[0] as String) },
            { v -> arrayOf(v.sid) },
        )
    }
}

sealed interface SessionContainer {
    /** 判别格（`host`）那个词。 */
    val host: String

    @Suppress("UNCHECKED_CAST")
    data class Tmux(
        val terminal: String? = null,
    ) : SessionContainer, Ordered {
        override val host: String get() = "tmux"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Managed(
        val terminal: String? = null,
    ) : SessionContainer, Ordered {
        override val host: String get() = "managed"
        override var wireOrder: IntArray? = null
    }
    data object None : SessionContainer {
        override val host: String get() = "none"
    }

    companion object {
        val ADAPTER: JsonAdapter<SessionContainer> =
            tagged<SessionContainer>(
                "host",
                listOf(
                Variant("tmux", SessionContainer.Tmux::class.java, obj(
                        listOf(
                        Field("host", { tag("tmux") }, optional = false, nullable = false),
                        Field("terminal", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> SessionContainer.Tmux(a[1] as String?) },
                        { v -> arrayOf("tmux", v.terminal) },
                    )),
                Variant("managed", SessionContainer.Managed::class.java, obj(
                        listOf(
                        Field("host", { tag("managed") }, optional = false, nullable = false),
                        Field("terminal", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> SessionContainer.Managed(a[1] as String?) },
                        { v -> arrayOf("managed", v.terminal) },
                    )),
                Variant("none", SessionContainer.None::class.java, obj(
                        listOf(
                        Field("host", { tag("none") }, optional = false, nullable = false),
                        ),
                        { SessionContainer.None },
                        { arrayOf("none") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionInterruptReq(
    val sid: String,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionInterruptReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionInterruptReq(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.sid, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionItem(
    val machine: String,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionItem> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionItem(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionModelReq(
    val sid: String,
    val model: String,
    val client: String? = null,
    val effort: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionModelReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("model", { Str }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            Field("effort", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionModelReq(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.sid, v.model, v.client, v.effort) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionOpenReq(
    val what: OpenWhat,
    val account: AccountAsk? = null,
    val run: Launch? = null,
    val local: Boolean,
    val ticket: String? = null,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionOpenReq> = obj(
            listOf(
            Field("what", { OpenWhat.ADAPTER }, optional = false, nullable = false),
            Field("account", { opt(AccountAsk.ADAPTER) }, optional = true, nullable = true),
            Field("run", { opt(Launch.ADAPTER) }, optional = true, nullable = true),
            Field("local", { Bool }, optional = false, nullable = false),
            Field("ticket", { opt(Str) }, optional = true, nullable = true),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionOpenReq(a[0] as OpenWhat, a[1] as AccountAsk?, a[2] as Launch?, a[3] as Boolean, a[4] as String?, a[5] as String?) },
            { v -> arrayOf(v.what, v.account, v.run, v.local, v.ticket, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionOutcome(
    val machine: String,
    val sid: String,
    val outcome: SessionState,
    val why: String?,
    val said: String?,
    val copyDetail: String,
    val title: String,
    val session: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionOutcome> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("outcome", { SessionState.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("copyDetail", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("session", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SessionOutcome(a[0] as String, a[1] as String, a[2] as SessionState, a[3] as String?, a[4] as String?, a[5] as String, a[6] as String, a[7] as String?) },
            { v -> arrayOf(v.machine, v.sid, v.outcome, v.why, v.said, v.copyDetail, v.title, v.session) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionPermissionReq(
    val sid: String,
    val mode: String,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionPermissionReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("mode", { Str }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionPermissionReq(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.sid, v.mode, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionQueueCancelReq(
    val machine: String,
    val sid: String,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionQueueCancelReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionQueueCancelReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.machine, v.sid, v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionQueuePutReq(
    val machine: String,
    val sid: String,
    val id: String,
    val end: String,
    val text: String,
    val attachments: List<String>? = null,
    val rewind: Rewind? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionQueuePutReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("end", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("attachments", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("rewind", { opt(Rewind.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> SessionQueuePutReq(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as List<String>?, a[6] as Rewind?) },
            { v -> arrayOf(v.machine, v.sid, v.id, v.end, v.text, v.attachments, v.rewind) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionQueueReadReq(
    val machine: String,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionQueueReadReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionQueueReadReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionRewindOptionsReq(
    val machine: String,
    val sid: String,
    val to: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionRewindOptionsReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionRewindOptionsReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.machine, v.sid, v.to) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionSelf(
    val sid: String,
    val groups: List<GroupRead>,
    val looked: Looked,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionSelf> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("groups", { arr(GroupRead.ADAPTER) }, optional = false, nullable = false),
            Field("looked", { Looked.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SessionSelf(a[0] as String, a[1] as List<GroupRead>, a[2] as Looked) },
            { v -> arrayOf(v.sid, v.groups, v.looked) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionSkill(
    val name: String,
    val text: String?,
    val say: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionSkill> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("say", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionSkill(a[0] as String, a[1] as String?, a[2] as String) },
            { v -> arrayOf(v.name, v.text, v.say) },
        )
    }
}

enum class SessionState(val wire: String) {
    DONE("done"),
    SKIPPED("skipped"),
    FAILED("failed"),
    UNSURE("unsure"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SessionState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionWindow(
    val labels: List<String>,
    val chain: List<ChainLink>,
    val face: FrontFace? = null,
    val missed: List<MissedFace>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionWindow> = obj(
            listOf(
            Field("labels", { arr(Str) }, optional = false, nullable = false),
            Field("chain", { arr(ChainLink.ADAPTER) }, optional = false, nullable = false),
            Field("face", { opt(FrontFace.ADAPTER) }, optional = true, nullable = true),
            Field("missed", { arr(MissedFace.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SessionWindow(a[0] as List<String>, a[1] as List<ChainLink>, a[2] as FrontFace?, a[3] as List<MissedFace>) },
            { v -> arrayOf(v.labels, v.chain, v.face, v.missed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionWindowReq(
    val machine: String,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionWindowReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionWindowReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionsBatchReply(
    val results: List<SessionOutcome>,
    val said: String,
    val failed: Boolean,
    val lines: List<String>,
    val copyDetail: String,
    val windows: List<OpenWindow>,
    val undo: List<SessionsBatchReq>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionsBatchReply> = obj(
            listOf(
            Field("results", { arr(SessionOutcome.ADAPTER) }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("failed", { Bool }, optional = false, nullable = false),
            Field("lines", { arr(Str) }, optional = false, nullable = false),
            Field("copyDetail", { Str }, optional = false, nullable = false),
            Field("windows", { arr(OpenWindow.ADAPTER) }, optional = false, nullable = false),
            Field("undo", { arr(SessionsBatchReq.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SessionsBatchReply(a[0] as List<SessionOutcome>, a[1] as String, a[2] as Boolean, a[3] as List<String>, a[4] as String, a[5] as List<OpenWindow>, a[6] as List<SessionsBatchReq>) },
            { v -> arrayOf(v.results, v.said, v.failed, v.lines, v.copyDetail, v.windows, v.undo) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionsBatchReq(
    val op: Raw,
    val items: List<SessionItem>,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionsBatchReq> = obj(
            listOf(
            Field("op", { RawJson }, optional = false, nullable = false),
            Field("items", { arr(SessionItem.ADAPTER) }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionsBatchReq(a[0] as Raw, a[1] as List<SessionItem>, a[2] as String?) },
            { v -> arrayOf(v.op, v.items, v.client) },
        )
    }
}

data object SessionsNeedsReq {
    val ADAPTER: JsonAdapter<SessionsNeedsReq> = obj(emptyList(), { SessionsNeedsReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class SetEdit(
    val name: String,
    val rows: List<RowEdit>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetEdit> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("rows", { arr(RowEdit.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SetEdit(a[0] as String, a[1] as List<RowEdit>) },
            { v -> arrayOf(v.name, v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SetLaunchReq(
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetLaunchReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> SetLaunchReq(a[0] as String) },
            { v -> arrayOf(v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SetLaunched(
    val rows: List<RowLaunched>,
    val started: Int,
    val failed: Int,
    val said: String,
    val detail: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetLaunched> = obj(
            listOf(
            Field("rows", { arr(RowLaunched.ADAPTER) }, optional = false, nullable = false),
            Field("started", { Int32 }, optional = false, nullable = false),
            Field("failed", { Int32 }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("detail", { Str }, optional = false, nullable = false),
            ),
            { a -> SetLaunched(a[0] as List<RowLaunched>, a[1] as Int, a[2] as Int, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.rows, v.started, v.failed, v.said, v.detail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SetOut(
    val name: String,
    val rows: List<SetRowOut>,
    val problems: List<ProfileProblem>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetOut> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("rows", { arr(SetRowOut.ADAPTER) }, optional = false, nullable = false),
            Field("problems", { arr(ProfileProblem.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SetOut(a[0] as String, a[1] as List<SetRowOut>, a[2] as List<ProfileProblem>) },
            { v -> arrayOf(v.name, v.rows, v.problems) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SetPlan(
    val rows: List<RowPlan>,
    val more: Int,
    val short: String,
    val moreSaid: String,
    val totalSaid: String,
    val startSaid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetPlan> = obj(
            listOf(
            Field("rows", { arr(RowPlan.ADAPTER) }, optional = false, nullable = false),
            Field("more", { Int32 }, optional = false, nullable = false),
            Field("short", { Str }, optional = false, nullable = false),
            Field("moreSaid", { Str }, optional = false, nullable = false),
            Field("totalSaid", { Str }, optional = false, nullable = false),
            Field("startSaid", { Str }, optional = false, nullable = false),
            ),
            { a -> SetPlan(a[0] as List<RowPlan>, a[1] as Int, a[2] as String, a[3] as String, a[4] as String, a[5] as String) },
            { v -> arrayOf(v.rows, v.more, v.short, v.moreSaid, v.totalSaid, v.startSaid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SetPlanReq(
    val name: String? = null,
    val rows: List<RowEdit>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetPlanReq> = obj(
            listOf(
            Field("name", { opt(Str) }, optional = true, nullable = true),
            Field("rows", { opt(arr(RowEdit.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> SetPlanReq(a[0] as String?, a[1] as List<RowEdit>?) },
            { v -> arrayOf(v.name, v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SetRowOut(
    val cwd: String,
    val alias: String,
    val n: Int,
    val tabGroup: String?,
    val line: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SetRowOut> = obj(
            listOf(
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("alias", { Str }, optional = false, nullable = false),
            Field("n", { Int32 }, optional = false, nullable = false),
            Field("tabGroup", { opt(Str) }, optional = false, nullable = true),
            Field("line", { Lng }, optional = false, nullable = false),
            ),
            { a -> SetRowOut(a[0] as String, a[1] as String, a[2] as Int, a[3] as String?, a[4] as Long) },
            { v -> arrayOf(v.cwd, v.alias, v.n, v.tabGroup, v.line) },
        )
    }
}

enum class ShellKind(val wire: String) {
    POSIX("posix"),
    POWERSHELL("powershell"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ShellKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ShellMode(
    val prefix: String,
    val mark: String,
    val hint: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ShellMode> = obj(
            listOf(
            Field("prefix", { Str }, optional = false, nullable = false),
            Field("mark", { Str }, optional = false, nullable = false),
            Field("hint", { Str }, optional = false, nullable = false),
            ),
            { a -> ShellMode(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.prefix, v.mark, v.hint) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Showing(
    val terminals: List<Terminal>,
    val why: ShownWhy? = null,
    val tmux: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Showing> = obj(
            listOf(
            Field("terminals", { arr(Terminal.ADAPTER) }, optional = false, nullable = false),
            Field("why", { opt(ShownWhy.ADAPTER) }, optional = true, nullable = true),
            Field("tmux", { Bool }, optional = false, nullable = false),
            ),
            { a -> Showing(a[0] as List<Terminal>, a[1] as ShownWhy?, a[2] as Boolean) },
            { v -> arrayOf(v.terminals, v.why, v.tmux) },
        )
    }
}

enum class ShownWhy(val wire: String) {
    DETACHED("detached"),
    NO_TERMINAL("no-terminal"),
    UNREADABLE("unreadable"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ShownWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SidReq(
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SidReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> SidReq(a[0] as String) },
            { v -> arrayOf(v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SidsReq(
    val sids: List<String>,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SidsReq> = obj(
            listOf(
            Field("sids", { arr(Str) }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SidsReq(a[0] as List<String>, a[1] as String?) },
            { v -> arrayOf(v.sids, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Span(
    val from: Long,
    val to: Long,
    val fg: String? = null,
    val bg: String? = null,
    val bold: Boolean? = null,
    val dim: Boolean? = null,
    val italic: Boolean? = null,
    val underline: Boolean? = null,
    val inverse: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Span> = obj(
            listOf(
            Field("from", { Lng }, optional = false, nullable = false),
            Field("to", { Lng }, optional = false, nullable = false),
            Field("fg", { opt(Str) }, optional = true, nullable = true),
            Field("bg", { opt(Str) }, optional = true, nullable = true),
            Field("bold", { opt(Bool) }, optional = true, nullable = true),
            Field("dim", { opt(Bool) }, optional = true, nullable = true),
            Field("italic", { opt(Bool) }, optional = true, nullable = true),
            Field("underline", { opt(Bool) }, optional = true, nullable = true),
            Field("inverse", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> Span(a[0] as Long, a[1] as Long, a[2] as String?, a[3] as String?, a[4] as Boolean?, a[5] as Boolean?, a[6] as Boolean?, a[7] as Boolean?, a[8] as Boolean?) },
            { v -> arrayOf(v.from, v.to, v.fg, v.bg, v.bold, v.dim, v.italic, v.underline, v.inverse) },
        )
    }
}

sealed interface Speaker {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Human : Speaker {
        override val kind: String get() = "human"
    }
    @Suppress("UNCHECKED_CAST")
    data class SlashCommand(
        val name: String,
        val args: String,
    ) : Speaker, Ordered {
        override val kind: String get() = "slashCommand"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class BashInput(
        val command: String,
    ) : Speaker, Ordered {
        override val kind: String get() = "bashInput"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class BashOutput(
        val stdout: String,
        val stderr: String,
        val stdoutFold: TextFold? = null,
        val stderrFold: TextFold? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "bashOutput"
        override var wireOrder: IntArray? = null
    }
    data object CommandOutput : Speaker {
        override val kind: String get() = "commandOutput"
    }
    @Suppress("UNCHECKED_CAST")
    data class TaskNotification(
        val taskId: String? = null,
        val status: String? = null,
        val summary: String? = null,
        val toolUseId: String? = null,
        val end: TaskEnd? = null,
        val row: String? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "taskNotification"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class AgentMessage(
        val from: String? = null,
        val name: String? = null,
        val handback: Boolean,
        val doc: Doc? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "agentMessage"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class PeerSession(
        val from: String? = null,
        val doc: Doc? = null,
        val title: String? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "peerSession"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Coordinator(
        val doc: Doc? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "coordinator"
        override var wireOrder: IntArray? = null
    }
    data object AgentTask : Speaker {
        override val kind: String get() = "agentTask"
    }
    @Suppress("UNCHECKED_CAST")
    data class System(
        val body: String? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "system"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class CompactSummary(
        val titleText: String? = null,
    ) : Speaker, Ordered {
        override val kind: String get() = "compactSummary"
        override var wireOrder: IntArray? = null
    }
    data object Interrupt : Speaker {
        override val kind: String get() = "interrupt"
    }
    data object ToolResult : Speaker {
        override val kind: String get() = "toolResult"
    }

    companion object {
        val ADAPTER: JsonAdapter<Speaker> =
            tagged<Speaker>(
                "kind",
                listOf(
                Variant("human", Speaker.Human::class.java, obj(
                        listOf(
                        Field("kind", { tag("human") }, optional = false, nullable = false),
                        ),
                        { Speaker.Human },
                        { arrayOf("human") },
                    )),
                Variant("slashCommand", Speaker.SlashCommand::class.java, obj(
                        listOf(
                        Field("kind", { tag("slashCommand") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("args", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Speaker.SlashCommand(a[1] as String, a[2] as String) },
                        { v -> arrayOf("slashCommand", v.name, v.args) },
                    )),
                Variant("bashInput", Speaker.BashInput::class.java, obj(
                        listOf(
                        Field("kind", { tag("bashInput") }, optional = false, nullable = false),
                        Field("command", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Speaker.BashInput(a[1] as String) },
                        { v -> arrayOf("bashInput", v.command) },
                    )),
                Variant("bashOutput", Speaker.BashOutput::class.java, obj(
                        listOf(
                        Field("kind", { tag("bashOutput") }, optional = false, nullable = false),
                        Field("stdout", { Str }, optional = false, nullable = false),
                        Field("stderr", { Str }, optional = false, nullable = false),
                        Field("stdoutFold", { opt(TextFold.ADAPTER) }, optional = true, nullable = true),
                        Field("stderrFold", { opt(TextFold.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.BashOutput(a[1] as String, a[2] as String, a[3] as TextFold?, a[4] as TextFold?) },
                        { v -> arrayOf("bashOutput", v.stdout, v.stderr, v.stdoutFold, v.stderrFold) },
                    )),
                Variant("commandOutput", Speaker.CommandOutput::class.java, obj(
                        listOf(
                        Field("kind", { tag("commandOutput") }, optional = false, nullable = false),
                        ),
                        { Speaker.CommandOutput },
                        { arrayOf("commandOutput") },
                    )),
                Variant("taskNotification", Speaker.TaskNotification::class.java, obj(
                        listOf(
                        Field("kind", { tag("taskNotification") }, optional = false, nullable = false),
                        Field("taskId", { opt(Str) }, optional = true, nullable = true),
                        Field("status", { opt(Str) }, optional = true, nullable = true),
                        Field("summary", { opt(Str) }, optional = true, nullable = true),
                        Field("toolUseId", { opt(Str) }, optional = true, nullable = true),
                        Field("end", { opt(TaskEnd.ADAPTER) }, optional = true, nullable = true),
                        Field("row", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.TaskNotification(a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as TaskEnd?, a[6] as String?) },
                        { v -> arrayOf("taskNotification", v.taskId, v.status, v.summary, v.toolUseId, v.end, v.row) },
                    )),
                Variant("agentMessage", Speaker.AgentMessage::class.java, obj(
                        listOf(
                        Field("kind", { tag("agentMessage") }, optional = false, nullable = false),
                        Field("from", { opt(Str) }, optional = true, nullable = true),
                        Field("name", { opt(Str) }, optional = true, nullable = true),
                        Field("handback", { Bool }, optional = false, nullable = false),
                        Field("doc", { opt(Doc.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.AgentMessage(a[1] as String?, a[2] as String?, a[3] as Boolean, a[4] as Doc?) },
                        { v -> arrayOf("agentMessage", v.from, v.name, v.handback, v.doc) },
                    )),
                Variant("peerSession", Speaker.PeerSession::class.java, obj(
                        listOf(
                        Field("kind", { tag("peerSession") }, optional = false, nullable = false),
                        Field("from", { opt(Str) }, optional = true, nullable = true),
                        Field("doc", { opt(Doc.ADAPTER) }, optional = true, nullable = true),
                        Field("title", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.PeerSession(a[1] as String?, a[2] as Doc?, a[3] as String?) },
                        { v -> arrayOf("peerSession", v.from, v.doc, v.title) },
                    )),
                Variant("coordinator", Speaker.Coordinator::class.java, obj(
                        listOf(
                        Field("kind", { tag("coordinator") }, optional = false, nullable = false),
                        Field("doc", { opt(Doc.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.Coordinator(a[1] as Doc?) },
                        { v -> arrayOf("coordinator", v.doc) },
                    )),
                Variant("agentTask", Speaker.AgentTask::class.java, obj(
                        listOf(
                        Field("kind", { tag("agentTask") }, optional = false, nullable = false),
                        ),
                        { Speaker.AgentTask },
                        { arrayOf("agentTask") },
                    )),
                Variant("system", Speaker.System::class.java, obj(
                        listOf(
                        Field("kind", { tag("system") }, optional = false, nullable = false),
                        Field("body", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.System(a[1] as String?) },
                        { v -> arrayOf("system", v.body) },
                    )),
                Variant("compactSummary", Speaker.CompactSummary::class.java, obj(
                        listOf(
                        Field("kind", { tag("compactSummary") }, optional = false, nullable = false),
                        Field("titleText", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> Speaker.CompactSummary(a[1] as String?) },
                        { v -> arrayOf("compactSummary", v.titleText) },
                    )),
                Variant("interrupt", Speaker.Interrupt::class.java, obj(
                        listOf(
                        Field("kind", { tag("interrupt") }, optional = false, nullable = false),
                        ),
                        { Speaker.Interrupt },
                        { arrayOf("interrupt") },
                    )),
                Variant("toolResult", Speaker.ToolResult::class.java, obj(
                        listOf(
                        Field("kind", { tag("toolResult") }, optional = false, nullable = false),
                        ),
                        { Speaker.ToolResult },
                        { arrayOf("toolResult") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class SshCommand(
    val window: String,
    val line: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SshCommand> = obj(
            listOf(
            Field("window", { Str }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            ),
            { a -> SshCommand(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.window, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SshConnection(
    val clientAddr: String,
    val clientPort: Int,
    val serverAddr: String,
    val serverPort: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SshConnection> = obj(
            listOf(
            Field("clientAddr", { Str }, optional = false, nullable = false),
            Field("clientPort", { Int32 }, optional = false, nullable = false),
            Field("serverAddr", { Str }, optional = false, nullable = false),
            Field("serverPort", { Int32 }, optional = false, nullable = false),
            ),
            { a -> SshConnection(a[0] as String, a[1] as Int, a[2] as String, a[3] as Int) },
            { v -> arrayOf(v.clientAddr, v.clientPort, v.serverAddr, v.serverPort) },
        )
    }
}

enum class StandingWord(val wire: String) {
    RUNNING("running"),
    AMBIGUOUS("ambiguous"),
    IDLE("idle"),
    NONE("none"),
    NO_TMUX("no_tmux"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<StandingWord> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class StartedBy(
    val client: String?,
    val mine: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StartedBy> = obj(
            listOf(
            Field("client", { opt(Str) }, optional = false, nullable = true),
            Field("mine", { Bool }, optional = false, nullable = false),
            ),
            { a -> StartedBy(a[0] as String?, a[1] as Boolean) },
            { v -> arrayOf(v.client, v.mine) },
        )
    }
}

sealed interface StepAsk {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Questions(
        val questions: List<AskQuestion>,
    ) : StepAsk, Ordered {
        override val kind: String get() = "questions"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Plan(
        val doc: Doc,
        val title: PlanTitle,
    ) : StepAsk, Ordered {
        override val kind: String get() = "plan"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<StepAsk> =
            tagged<StepAsk>(
                "kind",
                listOf(
                Variant("questions", StepAsk.Questions::class.java, obj(
                        listOf(
                        Field("kind", { tag("questions") }, optional = false, nullable = false),
                        Field("questions", { arr(AskQuestion.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> StepAsk.Questions(a[1] as List<AskQuestion>) },
                        { v -> arrayOf("questions", v.questions) },
                    )),
                Variant("plan", StepAsk.Plan::class.java, obj(
                        listOf(
                        Field("kind", { tag("plan") }, optional = false, nullable = false),
                        Field("doc", { Doc.ADAPTER }, optional = false, nullable = false),
                        Field("title", { PlanTitle.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> StepAsk.Plan(a[1] as Doc, a[2] as PlanTitle) },
                        { v -> arrayOf("plan", v.doc, v.title) },
                    )),
                ),
            )
    }
}

sealed interface StepBody {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Changes(
        val diff: LineDiff,
    ) : StepBody, Ordered {
        override val kind: String get() = "changes"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Command(
        val line: String,
    ) : StepBody, Ordered {
        override val kind: String get() = "command"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<StepBody> =
            tagged<StepBody>(
                "kind",
                listOf(
                Variant("changes", StepBody.Changes::class.java, obj(
                        listOf(
                        Field("kind", { tag("changes") }, optional = false, nullable = false),
                        Field("diff", { LineDiff.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> StepBody.Changes(a[1] as LineDiff) },
                        { v -> arrayOf("changes", v.diff) },
                    )),
                Variant("command", StepBody.Command::class.java, obj(
                        listOf(
                        Field("kind", { tag("command") }, optional = false, nullable = false),
                        Field("line", { Str }, optional = false, nullable = false),
                        ),
                        { a -> StepBody.Command(a[1] as String) },
                        { v -> arrayOf("command", v.line) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class StepResult(
    val ok: Boolean,
    val rejected: Boolean? = null,
    val lines: Int? = null,
    val added: Int? = null,
    val removed: Int? = null,
    val files: Int? = null,
    val answer: Answer? = null,
    val exitCode: Int? = null,
    val error: String? = null,
    val file: String? = null,
    val patch: LineDiff? = null,
    val text: String,
    val preview: String? = null,
    val chars: Int? = null,
    val kind: ResultKind? = null,
    val resultText: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StepResult> = obj(
            listOf(
            Field("ok", { Bool }, optional = false, nullable = false),
            Field("rejected", { opt(Bool) }, optional = true, nullable = true),
            Field("lines", { opt(Int32) }, optional = true, nullable = true),
            Field("added", { opt(Int32) }, optional = true, nullable = true),
            Field("removed", { opt(Int32) }, optional = true, nullable = true),
            Field("files", { opt(Int32) }, optional = true, nullable = true),
            Field("answer", { opt(Answer.ADAPTER) }, optional = true, nullable = true),
            Field("exitCode", { opt(Int32) }, optional = true, nullable = true),
            Field("error", { opt(Str) }, optional = true, nullable = true),
            Field("file", { opt(Str) }, optional = true, nullable = true),
            Field("patch", { opt(LineDiff.ADAPTER) }, optional = true, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            Field("preview", { opt(Str) }, optional = true, nullable = true),
            Field("chars", { opt(Int32) }, optional = true, nullable = true),
            Field("kind", { opt(ResultKind.ADAPTER) }, optional = true, nullable = true),
            Field("resultText", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> StepResult(a[0] as Boolean, a[1] as Boolean?, a[2] as Int?, a[3] as Int?, a[4] as Int?, a[5] as Int?, a[6] as Answer?, a[7] as Int?, a[8] as String?, a[9] as String?, a[10] as LineDiff?, a[11] as String, a[12] as String?, a[13] as Int?, a[14] as ResultKind?, a[15] as String?) },
            { v -> arrayOf(v.ok, v.rejected, v.lines, v.added, v.removed, v.files, v.answer, v.exitCode, v.error, v.file, v.patch, v.text, v.preview, v.chars, v.kind, v.resultText) },
        )
    }
}

enum class StepWait(val wire: String) {
    RUNNING("running"),
    AWAITING("awaiting"),
    UNCLEAR("unclear"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<StepWait> = enumOf(entries) { it.wire }
    }
}

enum class TailHow(val wire: String) {
    TAIL("tail"),
    RESUME("resume"),
    HANDOFF("handoff"),
    TRUNCATED("truncated"),
    REWRITTEN("rewritten"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TailHow> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Task(
    val id: String,
    val subject: String,
    val status: TaskStatus,
    val statusText: String,
    val blocks: List<String>,
    val description: String? = null,
    val activeForm: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Task> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("subject", { Str }, optional = false, nullable = false),
            Field("status", { TaskStatus.ADAPTER }, optional = false, nullable = false),
            Field("statusText", { Str }, optional = false, nullable = false),
            Field("blocks", { arr(Str) }, optional = false, nullable = false),
            Field("description", { opt(Str) }, optional = true, nullable = true),
            Field("activeForm", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Task(a[0] as String, a[1] as String, a[2] as TaskStatus, a[3] as String, a[4] as List<String>, a[5] as String?, a[6] as String?) },
            { v -> arrayOf(v.id, v.subject, v.status, v.statusText, v.blocks, v.description, v.activeForm) },
        )
    }
}

enum class TaskEnd(val wire: String) {
    DONE("done"),
    FAILED("failed"),
    STOPPED("stopped"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TaskEnd> = enumOf(entries) { it.wire }
    }
}

enum class TaskStatus(val wire: String) {
    PENDING("pending"),
    IN_PROGRESS("in_progress"),
    COMPLETED("completed"),
    DELETED("deleted"),
    OTHER("other"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TaskStatus> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TasksList(
    val tasks: List<Task>,
    val chip: String,
    val hint: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TasksList> = obj(
            listOf(
            Field("tasks", { arr(Task.ADAPTER) }, optional = false, nullable = false),
            Field("chip", { Str }, optional = false, nullable = false),
            Field("hint", { Str }, optional = false, nullable = false),
            ),
            { a -> TasksList(a[0] as List<Task>, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.tasks, v.chip, v.hint) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TasksListReq(
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TasksListReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> TasksListReq(a[0] as String) },
            { v -> arrayOf(v.sid) },
        )
    }
}

sealed interface TermInput {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Shared : TermInput {
        override val kind: String get() = "shared"
    }
    @Suppress("UNCHECKED_CAST")
    data class Held(
        val holder: InputHolder,
    ) : TermInput, Ordered {
        override val kind: String get() = "held"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<TermInput> =
            tagged<TermInput>(
                "kind",
                listOf(
                Variant("shared", TermInput.Shared::class.java, obj(
                        listOf(
                        Field("kind", { tag("shared") }, optional = false, nullable = false),
                        ),
                        { TermInput.Shared },
                        { arrayOf("shared") },
                    )),
                Variant("held", TermInput.Held::class.java, obj(
                        listOf(
                        Field("kind", { tag("held") }, optional = false, nullable = false),
                        Field("holder", { InputHolder.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> TermInput.Held(a[1] as InputHolder) },
                        { v -> arrayOf("held", v.holder) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class TermSession(
    val sid: String,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TermSession> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TermSession(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.sid, v.agent) },
        )
    }
}

enum class TermState(val wire: String) {
    RUNNING("running"),
    IDLE("idle"),
    PROGRAM_EXITED("program_exited"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TermState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Terminal(
    val ssh: SshConnection?,
    val activity: Long?,
    val window: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Terminal> = obj(
            listOf(
            Field("ssh", { opt(SshConnection.ADAPTER) }, optional = false, nullable = true),
            Field("activity", { opt(U64) }, optional = false, nullable = true),
            Field("window", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Terminal(a[0] as SshConnection?, a[1] as Long?, a[2] as String?) },
            { v -> arrayOf(v.ssh, v.activity, v.window) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalAt(
    val host: String,
    val terminal: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalAt> = obj(
            listOf(
            Field("host", { Str }, optional = false, nullable = false),
            Field("terminal", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalAt(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.host, v.terminal) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalCan(
    val input: TerminalCanInput,
    val end: TerminalCanEnd,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalCan> = obj(
            listOf(
            Field("input", { TerminalCanInput.ADAPTER }, optional = false, nullable = false),
            Field("end", { TerminalCanEnd.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TerminalCan(a[0] as TerminalCanInput, a[1] as TerminalCanEnd) },
            { v -> arrayOf(v.input, v.end) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalEndReq(
    val terminal: String? = null,
    val sid: String? = null,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalEndReq> = obj(
            listOf(
            Field("terminal", { opt(Str) }, optional = true, nullable = true),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TerminalEndReq(a[0] as String?, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.terminal, v.sid, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalEnded(
    val terminal: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalEnded> = obj(
            listOf(
            Field("terminal", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalEnded(a[0] as String) },
            { v -> arrayOf(v.terminal) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalHoldReq(
    val terminal: String,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalHoldReq> = obj(
            listOf(
            Field("terminal", { Str }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TerminalHoldReq(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.terminal, v.client) },
        )
    }
}

enum class TerminalHost(val wire: String) {
    TMUX("tmux"),
    MANAGED("managed"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TerminalHost> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalInputReq(
    val terminal: String? = null,
    val sid: String? = null,
    val text: String? = null,
    val enter: Boolean? = null,
    val key: String? = null,
    val seenScreen: String? = null,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalInputReq> = obj(
            listOf(
            Field("terminal", { opt(Str) }, optional = true, nullable = true),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            Field("text", { opt(Str) }, optional = true, nullable = true),
            Field("enter", { opt(Bool) }, optional = true, nullable = true),
            Field("key", { opt(Str) }, optional = true, nullable = true),
            Field("seen_screen", { opt(Str) }, optional = true, nullable = true),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TerminalInputReq(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as Boolean?, a[4] as String?, a[5] as String?, a[6] as String?) },
            { v -> arrayOf(v.terminal, v.sid, v.text, v.enter, v.key, v.seenScreen, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalItem(
    val terminal: String,
    val host: TerminalHost,
    val name: String,
    val title: String,
    val program: String,
    val cwd: String,
    val session: TermSession? = null,
    val startedBy: StartedBy,
    val clients: List<Attached>,
    val input: TermInput,
    val state: TermState,
    val can: TerminalCan,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalItem> = obj(
            listOf(
            Field("terminal", { Str }, optional = false, nullable = false),
            Field("host", { TerminalHost.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("program", { Str }, optional = false, nullable = false),
            Field("cwd", { Str }, optional = false, nullable = false),
            Field("session", { opt(TermSession.ADAPTER) }, optional = true, nullable = true),
            Field("started_by", { StartedBy.ADAPTER }, optional = false, nullable = false),
            Field("clients", { arr(Attached.ADAPTER) }, optional = false, nullable = false),
            Field("input", { TermInput.ADAPTER }, optional = false, nullable = false),
            Field("state", { TermState.ADAPTER }, optional = false, nullable = false),
            Field("can", { TerminalCan.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TerminalItem(a[0] as String, a[1] as TerminalHost, a[2] as String, a[3] as String, a[4] as String, a[5] as String, a[6] as TermSession?, a[7] as StartedBy, a[8] as List<Attached>, a[9] as TermInput, a[10] as TermState, a[11] as TerminalCan) },
            { v -> arrayOf(v.terminal, v.host, v.name, v.title, v.program, v.cwd, v.session, v.startedBy, v.clients, v.input, v.state, v.can) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalOutcome(
    val machine: String,
    val terminal: String,
    val outcome: SessionState,
    val why: String?,
    val said: String?,
    val copyDetail: String,
    val title: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalOutcome> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("terminal", { Str }, optional = false, nullable = false),
            Field("outcome", { SessionState.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("copyDetail", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalOutcome(a[0] as String, a[1] as String, a[2] as SessionState, a[3] as String?, a[4] as String?, a[5] as String, a[6] as String) },
            { v -> arrayOf(v.machine, v.terminal, v.outcome, v.why, v.said, v.copyDetail, v.title) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalPreviewReq(
    val terminal: String? = null,
    val sid: String? = null,
    val color: Boolean? = null,
    val scrollback: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalPreviewReq> = obj(
            listOf(
            Field("terminal", { opt(Str) }, optional = true, nullable = true),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            Field("color", { opt(Bool) }, optional = true, nullable = true),
            Field("scrollback", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> TerminalPreviewReq(a[0] as String?, a[1] as String?, a[2] as Boolean?, a[3] as Long?) },
            { v -> arrayOf(v.terminal, v.sid, v.color, v.scrollback) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalSshReq(
    val machine: String,
    val command: String? = null,
    val cwd: TerminalSshReqCwd? = null,
    val sid: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalSshReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("command", { opt(Str) }, optional = true, nullable = true),
            Field("cwd", { opt(TerminalSshReqCwd.ADAPTER) }, optional = true, nullable = true),
            Field("sid", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TerminalSshReq(a[0] as String, a[1] as String?, a[2] as TerminalSshReqCwd?, a[3] as String?) },
            { v -> arrayOf(v.machine, v.command, v.cwd, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalsBoard(
    val filters: List<BoardFilter>,
    val groups: List<BoardGroup>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalsBoard> = obj(
            listOf(
            Field("filters", { arr(BoardFilter.ADAPTER) }, optional = false, nullable = false),
            Field("groups", { arr(BoardGroup.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> TerminalsBoard(a[0] as List<BoardFilter>, a[1] as List<BoardGroup>) },
            { v -> arrayOf(v.filters, v.groups) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalsEndItem(
    val machine: String,
    val terminal: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalsEndItem> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("terminal", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalsEndItem(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.terminal) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalsEndReply(
    val results: List<TerminalOutcome>,
    val said: String,
    val failed: Boolean,
    val lines: List<String>,
    val copyDetail: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalsEndReply> = obj(
            listOf(
            Field("results", { arr(TerminalOutcome.ADAPTER) }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("failed", { Bool }, optional = false, nullable = false),
            Field("lines", { arr(Str) }, optional = false, nullable = false),
            Field("copyDetail", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalsEndReply(a[0] as List<TerminalOutcome>, a[1] as String, a[2] as Boolean, a[3] as List<String>, a[4] as String) },
            { v -> arrayOf(v.results, v.said, v.failed, v.lines, v.copyDetail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalsEndReq(
    val items: List<TerminalsEndItem>,
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalsEndReq> = obj(
            listOf(
            Field("items", { arr(TerminalsEndItem.ADAPTER) }, optional = false, nullable = false),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TerminalsEndReq(a[0] as List<TerminalsEndItem>, a[1] as String?) },
            { v -> arrayOf(v.items, v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalsList(
    val terminals: List<TerminalItem>,
    val complete: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalsList> = obj(
            listOf(
            Field("terminals", { arr(TerminalItem.ADAPTER) }, optional = false, nullable = false),
            Field("complete", { Bool }, optional = false, nullable = false),
            ),
            { a -> TerminalsList(a[0] as List<TerminalItem>, a[1] as Boolean) },
            { v -> arrayOf(v.terminals, v.complete) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalsListReq(
    val client: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalsListReq> = obj(
            listOf(
            Field("client", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TerminalsListReq(a[0] as String?) },
            { v -> arrayOf(v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TextFold(
    val shown: Int,
    val total: Int,
    val more: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TextFold> = obj(
            listOf(
            Field("shown", { Int32 }, optional = false, nullable = false),
            Field("total", { Int32 }, optional = false, nullable = false),
            Field("more", { Str }, optional = false, nullable = false),
            ),
            { a -> TextFold(a[0] as Int, a[1] as Int, a[2] as String) },
            { v -> arrayOf(v.shown, v.total, v.more) },
        )
    }
}

enum class TitleBy(val wire: String) {
    AGENT("agent"),
    USER("user"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TitleBy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TokenUse(
    val input: Long,
    val output: Long,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TokenUse> = obj(
            listOf(
            Field("input", { U64 }, optional = false, nullable = false),
            Field("output", { U64 }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> TokenUse(a[0] as Long, a[1] as Long, a[2] as String) },
            { v -> arrayOf(v.input, v.output, v.text) },
        )
    }
}

enum class ToolCard(val wire: String) {
    AGENT("agent"),
    INTERACTIVE("interactive"),
    DIFF("diff"),
    MD("md"),
    COMMAND("command"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ToolCard> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ToolStep(
    val tool: String,
    val arg: String? = null,
    val path: Boolean? = null,
    val note: String? = null,
    val file: String? = null,
    val body: StepBody? = null,
    val known: Boolean,
    val text: String? = null,
    val ask: StepAsk? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ToolStep> = obj(
            listOf(
            Field("tool", { Str }, optional = false, nullable = false),
            Field("arg", { opt(Str) }, optional = true, nullable = true),
            Field("path", { opt(Bool) }, optional = true, nullable = true),
            Field("note", { opt(Str) }, optional = true, nullable = true),
            Field("file", { opt(Str) }, optional = true, nullable = true),
            Field("body", { opt(StepBody.ADAPTER) }, optional = true, nullable = true),
            Field("known", { Bool }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = true, nullable = true),
            Field("ask", { opt(StepAsk.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> ToolStep(a[0] as String, a[1] as String?, a[2] as Boolean?, a[3] as String?, a[4] as String?, a[5] as StepBody?, a[6] as Boolean, a[7] as String?, a[8] as StepAsk?) },
            { v -> arrayOf(v.tool, v.arg, v.path, v.note, v.file, v.body, v.known, v.text, v.ask) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TurnPart(
    val text: String,
    val tone: Tone,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TurnPart> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TurnPart(a[0] as String, a[1] as Tone) },
            { v -> arrayOf(v.text, v.tone) },
        )
    }
}

enum class TurnPhase(val wire: String) {
    IDLE("idle"),
    RUNNING("running"),
    AWAITING("awaiting"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TurnPhase> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TurnRow(
    val at: Long,
    val line: Long,
    val uuid: String,
    val start: String,
    val end: String,
    val startText: String,
    val said: String,
    val tools: Int,
    val thinking: Int,
    val agents: Int,
    val background: Int,
    val retries: Int,
    val shown: List<String>,
    val reply: String,
    val done: Boolean,
    val phase: TurnPhase,
    val folds: List<FoldSegment>,
    val tipText: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TurnRow> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("line", { U64 }, optional = false, nullable = false),
            Field("uuid", { Str }, optional = false, nullable = false),
            Field("start", { Str }, optional = false, nullable = false),
            Field("end", { Str }, optional = false, nullable = false),
            Field("startText", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("tools", { Int32 }, optional = false, nullable = false),
            Field("thinking", { Int32 }, optional = false, nullable = false),
            Field("agents", { Int32 }, optional = false, nullable = false),
            Field("background", { Int32 }, optional = false, nullable = false),
            Field("retries", { Int32 }, optional = false, nullable = false),
            Field("shown", { arr(Str) }, optional = false, nullable = false),
            Field("reply", { Str }, optional = false, nullable = false),
            Field("done", { Bool }, optional = false, nullable = false),
            Field("phase", { TurnPhase.ADAPTER }, optional = false, nullable = false),
            Field("folds", { arr(FoldSegment.ADAPTER) }, optional = false, nullable = false),
            Field("tipText", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TurnRow(a[0] as Long, a[1] as Long, a[2] as String, a[3] as String, a[4] as String, a[5] as String, a[6] as String, a[7] as Int, a[8] as Int, a[9] as Int, a[10] as Int, a[11] as Int, a[12] as List<String>, a[13] as String, a[14] as Boolean, a[15] as TurnPhase, a[16] as List<FoldSegment>, a[17] as String?) },
            { v -> arrayOf(v.at, v.line, v.uuid, v.start, v.end, v.startText, v.said, v.tools, v.thinking, v.agents, v.background, v.retries, v.shown, v.reply, v.done, v.phase, v.folds, v.tipText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TurnSpan(
    val text: String,
    val from: Long?,
    val to: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TurnSpan> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("from", { opt(Lng) }, optional = false, nullable = true),
            Field("to", { opt(Lng) }, optional = false, nullable = true),
            ),
            { a -> TurnSpan(a[0] as String, a[1] as Long?, a[2] as Long?) },
            { v -> arrayOf(v.text, v.from, v.to) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Unavailable(
    val command: String,
    val code: String,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Unavailable> = obj(
            listOf(
            Field("command", { Str }, optional = false, nullable = false),
            Field("code", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> Unavailable(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.command, v.code, v.said) },
        )
    }
}

enum class UnclearWhy(val wire: String) {
    NO_WRITER("noWriter"),
    UNTRACKED("untracked"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<UnclearWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class UnfollowReq(
    val ticket: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UnfollowReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            ),
            { a -> UnfollowReq(a[0] as String) },
            { v -> arrayOf(v.ticket) },
        )
    }
}

enum class UnreadWhy(val wire: String) {
    UNKNOWN_TYPE("unknownType"),
    PARSE_FAILED("parseFailed"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<UnreadWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class UsageFact(
    val model: String?,
    val limit: Long,
    val percent: Int?,
    val contextText: String,
    val contextTone: Tone,
    val promptTokensText: String,
    val limitText: String,
    val limitFromText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UsageFact> = obj(
            listOf(
            Field("model", { opt(Str) }, optional = false, nullable = true),
            Field("limit", { U64 }, optional = false, nullable = false),
            Field("percent", { opt(Int32) }, optional = false, nullable = true),
            Field("contextText", { Str }, optional = false, nullable = false),
            Field("contextTone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("promptTokensText", { Str }, optional = false, nullable = false),
            Field("limitText", { Str }, optional = false, nullable = false),
            Field("limitFromText", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> UsageFact(a[0] as String?, a[1] as Long, a[2] as Int?, a[3] as String, a[4] as Tone, a[5] as String, a[6] as String, a[7] as String?) },
            { v -> arrayOf(v.model, v.limit, v.percent, v.contextText, v.contextTone, v.promptTokensText, v.limitText, v.limitFromText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class UserInputRow(
    val at: Long,
    val line: Long,
    val uuid: String,
    val timestamp: String,
    val excerpt: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UserInputRow> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("line", { U64 }, optional = false, nullable = false),
            Field("uuid", { Str }, optional = false, nullable = false),
            Field("timestamp", { Str }, optional = false, nullable = false),
            Field("excerpt", { Str }, optional = false, nullable = false),
            ),
            { a -> UserInputRow(a[0] as Long, a[1] as Long, a[2] as String, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.at, v.line, v.uuid, v.timestamp, v.excerpt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class UserInputs(
    val from: Long,
    val end: Long,
    val next: Long?,
    val entries: List<UserInputRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UserInputs> = obj(
            listOf(
            Field("from", { U64 }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            Field("next", { opt(U64) }, optional = false, nullable = true),
            Field("entries", { arr(UserInputRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> UserInputs(a[0] as Long, a[1] as Long, a[2] as Long?, a[3] as List<UserInputRow>) },
            { v -> arrayOf(v.from, v.end, v.next, v.entries) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class UserInputsReq(
    val path: String,
    val from: Long? = null,
    val limit: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UserInputsReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("from", { opt(U64) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> UserInputsReq(a[0] as String, a[1] as Long?, a[2] as Long?) },
            { v -> arrayOf(v.path, v.from, v.limit) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class UserText(
    val speaker: Speaker,
    val text: String,
    val parts: List<SaidPart>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UserText> = obj(
            listOf(
            Field("speaker", { Speaker.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("parts", { opt(arr(SaidPart.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> UserText(a[0] as Speaker, a[1] as String, a[2] as List<SaidPart>?) },
            { v -> arrayOf(v.speaker, v.text, v.parts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class WatchAsk(
    val sids: List<String>,
    val branch: List<BranchHeld>? = null,
    val kept: List<String>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WatchAsk> = obj(
            listOf(
            Field("sids", { arr(Str) }, optional = false, nullable = false),
            Field("branch", { opt(arr(BranchHeld.ADAPTER)) }, optional = true, nullable = true),
            Field("kept", { opt(arr(Str)) }, optional = true, nullable = true),
            ),
            { a -> WatchAsk(a[0] as List<String>, a[1] as List<BranchHeld>?, a[2] as List<String>?) },
            { v -> arrayOf(v.sids, v.branch, v.kept) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class WatchFrom(
    val sid: String,
    val path: String,
    val seq: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WatchFrom> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            ),
            { a -> WatchFrom(a[0] as String, a[1] as String, a[2] as Long) },
            { v -> arrayOf(v.sid, v.path, v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class WatchReply(
    val from: List<WatchFrom>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WatchReply> = obj(
            listOf(
            Field("from", { arr(WatchFrom.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> WatchReply(a[0] as List<WatchFrom>) },
            { v -> arrayOf(v.from) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Whereabout(
    val sid: String,
    val standing: StandingWord,
    val names: List<String>,
    val terminals: List<TerminalAt>,
    val run: Launch,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Whereabout> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("standing", { StandingWord.ADAPTER }, optional = false, nullable = false),
            Field("names", { arr(Str) }, optional = false, nullable = false),
            Field("terminals", { arr(TerminalAt.ADAPTER) }, optional = false, nullable = false),
            Field("run", { Launch.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Whereabout(a[0] as String, a[1] as StandingWord, a[2] as List<String>, a[3] as List<TerminalAt>, a[4] as Launch) },
            { v -> arrayOf(v.sid, v.standing, v.names, v.terminals, v.run) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Whereabouts(
    val results: List<Whereabout>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Whereabouts> = obj(
            listOf(
            Field("results", { arr(Whereabout.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Whereabouts(a[0] as List<Whereabout>) },
            { v -> arrayOf(v.results) },
        )
    }
}
