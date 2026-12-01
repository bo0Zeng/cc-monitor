// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedMachinesKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

@Suppress("UNCHECKED_CAST")
data class AgentHomeCheck(
    val said: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AgentHomeCheck> = obj(
            listOf(
            Field("said", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> AgentHomeCheck(a[0] as String?) },
            { v -> arrayOf(v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AgentHomeCheckReq(
    val path: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AgentHomeCheckReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            ),
            { a -> AgentHomeCheckReq(a[0] as String) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BackendLogReq(
    val maxBytes: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BackendLogReq> = obj(
            listOf(
            Field("maxBytes", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> BackendLogReq(a[0] as Long?) },
            { v -> arrayOf(v.maxBytes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CcmCard(
    val version: String,
    val agents: List<String>,
    val build: String,
    val onPath: OnPath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CcmCard> = obj(
            listOf(
            Field("version", { Str }, optional = false, nullable = false),
            Field("agents", { arr(Str) }, optional = false, nullable = false),
            Field("build", { Str }, optional = false, nullable = false),
            Field("onPath", { OnPath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> CcmCard(a[0] as String, a[1] as List<String>, a[2] as String, a[3] as OnPath) },
            { v -> arrayOf(v.version, v.agents, v.build, v.onPath) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CcmLine(
    val line: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CcmLine> = obj(
            listOf(
            Field("line", { Str }, optional = false, nullable = false),
            ),
            { a -> CcmLine(a[0] as String) },
            { v -> arrayOf(v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CcmPrintReq(
    val args: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CcmPrintReq> = obj(
            listOf(
            Field("args", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> CcmPrintReq(a[0] as List<String>) },
            { v -> arrayOf(v.args) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CcmSkillInstalled(
    val dest: String,
    val written: List<String>,
    val backups: List<String>,
    val retired: List<String>,
    val recordFailed: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CcmSkillInstalled> = obj(
            listOf(
            Field("dest", { Str }, optional = false, nullable = false),
            Field("written", { arr(Str) }, optional = false, nullable = false),
            Field("backups", { arr(Str) }, optional = false, nullable = false),
            Field("retired", { arr(Str) }, optional = false, nullable = false),
            Field("recordFailed", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> CcmSkillInstalled(a[0] as String, a[1] as List<String>, a[2] as List<String>, a[3] as List<String>, a[4] as String?) },
            { v -> arrayOf(v.dest, v.written, v.backups, v.retired, v.recordFailed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CcmSkillState(
    val dest: String,
    val writes: List<String>,
    val existing: List<String>,
    val version: String,
    val retired: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CcmSkillState> = obj(
            listOf(
            Field("dest", { Str }, optional = false, nullable = false),
            Field("writes", { arr(Str) }, optional = false, nullable = false),
            Field("existing", { arr(Str) }, optional = false, nullable = false),
            Field("version", { Str }, optional = false, nullable = false),
            Field("retired", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> CcmSkillState(a[0] as String, a[1] as List<String>, a[2] as List<String>, a[3] as String, a[4] as List<String>) },
            { v -> arrayOf(v.dest, v.writes, v.existing, v.version, v.retired) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChangedAct(
    val does: ChangedDo,
    val label: String,
    val ask: ChangedAsk?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChangedAct> = obj(
            listOf(
            Field("does", { ChangedDo.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("ask", { opt(ChangedAsk.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> ChangedAct(a[0] as ChangedDo, a[1] as String, a[2] as ChangedAsk?) },
            { v -> arrayOf(v.does, v.label, v.ask) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChangedAsk(
    val title: String,
    val action: String,
    val body: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChangedAsk> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("action", { Str }, optional = false, nullable = false),
            Field("body", { Str }, optional = false, nullable = false),
            ),
            { a -> ChangedAsk(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.title, v.action, v.body) },
        )
    }
}

enum class ChangedDo(val wire: String) {
    REVERT("revert"),
    FORGET("forget"),
    REVEAL("reveal"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ChangedDo> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ChangedFile(
    val path: String,
    val what: String,
    val undo: UndoAt?,
    val acts: List<ChangedAct>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChangedFile> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("what", { Str }, optional = false, nullable = false),
            Field("undo", { opt(UndoAt.ADAPTER) }, optional = false, nullable = true),
            Field("acts", { opt(arr(ChangedAct.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> ChangedFile(a[0] as String, a[1] as String, a[2] as UndoAt?, a[3] as List<ChangedAct>?) },
            { v -> arrayOf(v.path, v.what, v.undo, v.acts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Chore(
    val id: String,
    val kind: ChoreKind,
    val state: ChoreState,
    val name: String,
    val loc: String,
    val said: String,
    val why: String,
    val steps: List<String>,
    val diff: LineDiff?,
    val copy: String?,
    val whole: String?,
    val wholeCovers: List<String>,
    val file: String?,
    val go: UndoAt?,
    val howUrl: String?,
    val action: ChoreAction,
    val tag: ChoreTag,
    val tone: ChoreTone,
    val newlyDone: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Chore> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("kind", { ChoreKind.ADAPTER }, optional = false, nullable = false),
            Field("state", { ChoreState.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("loc", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("why", { Str }, optional = false, nullable = false),
            Field("steps", { arr(Str) }, optional = false, nullable = false),
            Field("diff", { opt(LineDiff.ADAPTER) }, optional = false, nullable = true),
            Field("copy", { opt(Str) }, optional = false, nullable = true),
            Field("whole", { opt(Str) }, optional = false, nullable = true),
            Field("wholeCovers", { arr(Str) }, optional = false, nullable = false),
            Field("file", { opt(Str) }, optional = false, nullable = true),
            Field("go", { opt(UndoAt.ADAPTER) }, optional = false, nullable = true),
            Field("howUrl", { opt(Str) }, optional = false, nullable = true),
            Field("action", { ChoreAction.ADAPTER }, optional = false, nullable = false),
            Field("tag", { ChoreTag.ADAPTER }, optional = false, nullable = false),
            Field("tone", { ChoreTone.ADAPTER }, optional = false, nullable = false),
            Field("newlyDone", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> Chore(a[0] as String, a[1] as ChoreKind, a[2] as ChoreState, a[3] as String, a[4] as String, a[5] as String, a[6] as String, a[7] as List<String>, a[8] as LineDiff?, a[9] as String?, a[10] as String?, a[11] as List<String>, a[12] as String?, a[13] as UndoAt?, a[14] as String?, a[15] as ChoreAction, a[16] as ChoreTag, a[17] as ChoreTone, a[18] as Boolean?) },
            { v -> arrayOf(v.id, v.kind, v.state, v.name, v.loc, v.said, v.why, v.steps, v.diff, v.copy, v.whole, v.wholeCovers, v.file, v.go, v.howUrl, v.action, v.tag, v.tone, v.newlyDone) },
        )
    }
}

enum class ChoreAction(val wire: String) {
    COPY_COMMAND("copyCommand"),
    COPY_SNIPPET("copySnippet"),
    DECIDE("decide"),
    LOCATE("locate"),
    HOW("how"),
    INSTALL_FIRST("installFirst"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ChoreAction> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ChoreCounts(
    val badge: Long,
    val open: Long,
    val must: Long,
    val decide: Long,
    val install: Long,
    val optional: Long,
    val done: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChoreCounts> = obj(
            listOf(
            Field("badge", { Lng }, optional = false, nullable = false),
            Field("open", { Lng }, optional = false, nullable = false),
            Field("must", { Lng }, optional = false, nullable = false),
            Field("decide", { Lng }, optional = false, nullable = false),
            Field("install", { Lng }, optional = false, nullable = false),
            Field("optional", { Lng }, optional = false, nullable = false),
            Field("done", { Lng }, optional = false, nullable = false),
            ),
            { a -> ChoreCounts(a[0] as Long, a[1] as Long, a[2] as Long, a[3] as Long, a[4] as Long, a[5] as Long, a[6] as Long) },
            { v -> arrayOf(v.badge, v.open, v.must, v.decide, v.install, v.optional, v.done) },
        )
    }
}

enum class ChoreKind(val wire: String) {
    MUST("must"),
    DECIDE("decide"),
    INSTALL("install"),
    INSTALL_OPTIONAL("installOptional"),
    OPTIONAL("optional"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ChoreKind> = enumOf(entries) { it.wire }
    }
}

enum class ChoreState(val wire: String) {
    TODO("todo"),
    DONE("done"),
    EXPIRED("expired"),
    BLOCKED("blocked"),
    DECLINED("declined"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ChoreState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ChoreTag(
    val text: String,
    val kind: ChoreKind,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChoreTag> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("kind", { ChoreKind.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ChoreTag(a[0] as String, a[1] as ChoreKind) },
            { v -> arrayOf(v.text, v.kind) },
        )
    }
}

enum class ChoreTone(val wire: String) {
    OK("ok"),
    BAD("bad"),
    WARN("warn"),
    MUTED("muted"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ChoreTone> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ChoresAt(
    val origin: String,
    val report: DataReport? = null,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChoresAt> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("report", { opt(DataReport.ADAPTER) }, optional = true, nullable = true),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ChoresAt(a[0] as String, a[1] as DataReport?, a[2] as String?) },
            { v -> arrayOf(v.origin, v.report, v.said) },
        )
    }
}

sealed interface ChoresMarkReq {
    /** 判别格（`op`）那个词。 */
    val op: String

    @Suppress("UNCHECKED_CAST")
    data class Decline(
        val id: String,
    ) : ChoresMarkReq, Ordered {
        override val op: String get() = "decline"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Undecline(
        val id: String,
    ) : ChoresMarkReq, Ordered {
        override val op: String get() = "undecline"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class SelfPaste(
        val rc: String,
    ) : ChoresMarkReq, Ordered {
        override val op: String get() = "selfPaste"
        override var wireOrder: IntArray? = null
    }
    data object UnselfPaste : ChoresMarkReq {
        override val op: String get() = "unselfPaste"
    }
    data object SkipStart : ChoresMarkReq {
        override val op: String get() = "skipStart"
    }
    data object UnskipStart : ChoresMarkReq {
        override val op: String get() = "unskipStart"
    }

    companion object {
        val ADAPTER: JsonAdapter<ChoresMarkReq> =
            tagged<ChoresMarkReq>(
                "op",
                listOf(
                Variant("decline", ChoresMarkReq.Decline::class.java, obj(
                        listOf(
                        Field("op", { tag("decline") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ChoresMarkReq.Decline(a[1] as String) },
                        { v -> arrayOf("decline", v.id) },
                    )),
                Variant("undecline", ChoresMarkReq.Undecline::class.java, obj(
                        listOf(
                        Field("op", { tag("undecline") }, optional = false, nullable = false),
                        Field("id", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ChoresMarkReq.Undecline(a[1] as String) },
                        { v -> arrayOf("undecline", v.id) },
                    )),
                Variant("selfPaste", ChoresMarkReq.SelfPaste::class.java, obj(
                        listOf(
                        Field("op", { tag("selfPaste") }, optional = false, nullable = false),
                        Field("rc", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ChoresMarkReq.SelfPaste(a[1] as String) },
                        { v -> arrayOf("selfPaste", v.rc) },
                    )),
                Variant("unselfPaste", ChoresMarkReq.UnselfPaste::class.java, obj(
                        listOf(
                        Field("op", { tag("unselfPaste") }, optional = false, nullable = false),
                        ),
                        { ChoresMarkReq.UnselfPaste },
                        { arrayOf("unselfPaste") },
                    )),
                Variant("skipStart", ChoresMarkReq.SkipStart::class.java, obj(
                        listOf(
                        Field("op", { tag("skipStart") }, optional = false, nullable = false),
                        ),
                        { ChoresMarkReq.SkipStart },
                        { arrayOf("skipStart") },
                    )),
                Variant("unskipStart", ChoresMarkReq.UnskipStart::class.java, obj(
                        listOf(
                        Field("op", { tag("unskipStart") }, optional = false, nullable = false),
                        ),
                        { ChoresMarkReq.UnskipStart },
                        { arrayOf("unskipStart") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChoresMarks(
    val declined: List<String>,
    val selfPaste: String?,
    val startSkipped: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChoresMarks> = obj(
            listOf(
            Field("declined", { arr(Str) }, optional = false, nullable = false),
            Field("selfPaste", { opt(Str) }, optional = false, nullable = true),
            Field("startSkipped", { Bool }, optional = false, nullable = false),
            ),
            { a -> ChoresMarks(a[0] as List<String>, a[1] as String?, a[2] as Boolean) },
            { v -> arrayOf(v.declined, v.selfPaste, v.startSkipped) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChoresMergeReq(
    val client: FootprintClient? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChoresMergeReq> = obj(
            listOf(
            Field("client", { opt(FootprintClient.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> ChoresMergeReq(a[0] as FootprintClient?) },
            { v -> arrayOf(v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChoresMerged(
    val total: ChoreCounts,
    val machines: List<ChoresAt>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChoresMerged> = obj(
            listOf(
            Field("total", { ChoreCounts.ADAPTER }, optional = false, nullable = false),
            Field("machines", { arr(ChoresAt.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ChoresMerged(a[0] as ChoreCounts, a[1] as List<ChoresAt>) },
            { v -> arrayOf(v.total, v.machines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DataReport(
    val changedFiles: List<ChangedFile>,
    val todo: List<Chore>,
    val tmux: Boolean?,
    val counts: ChoreCounts,
    val rank: Int,
    val own: List<OwnItem>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DataReport> = obj(
            listOf(
            Field("changedFiles", { arr(ChangedFile.ADAPTER) }, optional = false, nullable = false),
            Field("todo", { arr(Chore.ADAPTER) }, optional = false, nullable = false),
            Field("tmux", { opt(Bool) }, optional = false, nullable = true),
            Field("counts", { ChoreCounts.ADAPTER }, optional = false, nullable = false),
            Field("rank", { Int32 }, optional = false, nullable = false),
            Field("own", { arr(OwnItem.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> DataReport(a[0] as List<ChangedFile>, a[1] as List<Chore>, a[2] as Boolean?, a[3] as ChoreCounts, a[4] as Int, a[5] as List<OwnItem>) },
            { v -> arrayOf(v.changedFiles, v.todo, v.tmux, v.counts, v.rank, v.own) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DeployInstallReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DeployInstallReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> DeployInstallReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DeployUninstallReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DeployUninstallReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> DeployUninstallReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DiagnosticsReport(
    val text: String,
    val unknownSaid: String,
    val configUnknownKeys: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DiagnosticsReport> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("unknownSaid", { Str }, optional = false, nullable = false),
            Field("configUnknownKeys", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> DiagnosticsReport(a[0] as String, a[1] as String, a[2] as List<String>) },
            { v -> arrayOf(v.text, v.unknownSaid, v.configUnknownKeys) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DiagnosticsReportReq(
    val version: String,
    val logFile: String? = null,
    val configKeys: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DiagnosticsReportReq> = obj(
            listOf(
            Field("version", { Str }, optional = false, nullable = false),
            Field("logFile", { opt(Str) }, optional = true, nullable = true),
            Field("configKeys", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> DiagnosticsReportReq(a[0] as String, a[1] as String?, a[2] as List<String>) },
            { v -> arrayOf(v.version, v.logFile, v.configKeys) },
        )
    }
}

enum class DialWhy(val wire: String) {
    RESOLVE("resolve"),
    UNREACHABLE("unreachable"),
    TIMEOUT("timeout"),
    HOST_KEY("host_key"),
    HOST_KEY_UNKNOWN("host_key_unknown"),
    AUTH("auth"),
    PASSWORD("password"),
    KEY_UNREADABLE("key_unreadable"),
    JUMP("jump"),
    SESSION_DENIED("session_denied"),
    OTHER("other"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<DialWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class DriftEntry(
    val key: String,
    val count: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DriftEntry> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("count", { U64 }, optional = false, nullable = false),
            ),
            { a -> DriftEntry(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.key, v.count) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DriftFaceReport(
    val face: String,
    val entries: List<DriftEntry>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DriftFaceReport> = obj(
            listOf(
            Field("face", { Str }, optional = false, nullable = false),
            Field("entries", { arr(DriftEntry.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> DriftFaceReport(a[0] as String, a[1] as List<DriftEntry>) },
            { v -> arrayOf(v.face, v.entries) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DriftReport(
    val faces: List<DriftFaceReport>,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DriftReport> = obj(
            listOf(
            Field("faces", { arr(DriftFaceReport.ADAPTER) }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> DriftReport(a[0] as List<DriftFaceReport>, a[1] as String) },
            { v -> arrayOf(v.faces, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ElemKey(
    val fields: List<String>,
    val equals: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ElemKey> = obj(
            listOf(
            Field("fields", { arr(Str) }, optional = false, nullable = false),
            Field("equals", { Str }, optional = false, nullable = false),
            ),
            { a -> ElemKey(a[0] as List<String>, a[1] as String) },
            { v -> arrayOf(v.fields, v.equals) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExitPolicy(
    val state: FileState,
    val killOnExit: Boolean,
    val reason: String?,
    val detail: String?,
    val path: String?,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExitPolicy> = obj(
            listOf(
            Field("state", { FileState.ADAPTER }, optional = false, nullable = false),
            Field("killOnExit", { Bool }, optional = false, nullable = false),
            Field("reason", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> ExitPolicy(a[0] as FileState, a[1] as Boolean, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as String) },
            { v -> arrayOf(v.state, v.killOnExit, v.reason, v.detail, v.path, v.said) },
        )
    }
}

data object ExitPolicyReadReq {
    val ADAPTER: JsonAdapter<ExitPolicyReadReq> = obj(emptyList(), { ExitPolicyReadReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class ExitPolicySetReq(
    val killOnExit: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExitPolicySetReq> = obj(
            listOf(
            Field("killOnExit", { Bool }, optional = false, nullable = false),
            ),
            { a -> ExitPolicySetReq(a[0] as Boolean) },
            { v -> arrayOf(v.killOnExit) },
        )
    }
}

sealed interface FeatureCell {
    /** 判别格（`state`）那个词。 */
    val state: String

    val name: String

    val tier: Tier

    val next: Boolean

    val said: String

    val title: String

    @Suppress("UNCHECKED_CAST")
    data class On(
        override val name: String,
        override val tier: Tier,
        override val next: Boolean,
        override val said: String,
        override val title: String,
    ) : FeatureCell, Ordered {
        override val state: String get() = "on"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Off(
        override val name: String,
        override val tier: Tier,
        override val next: Boolean,
        override val said: String,
        override val title: String,
    ) : FeatureCell, Ordered {
        override val state: String get() = "off"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Gap(
        override val name: String,
        override val tier: Tier,
        override val next: Boolean,
        override val said: String,
        override val title: String,
        val code: String,
    ) : FeatureCell, Ordered {
        override val state: String get() = "gap"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<FeatureCell> =
            tagged<FeatureCell>(
                "state",
                listOf(
                Variant("on", FeatureCell.On::class.java, obj(
                        listOf(
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("tier", { Tier.ADAPTER }, optional = false, nullable = false),
                        Field("next", { Bool }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("state", { tag("on") }, optional = false, nullable = false),
                        ),
                        { a -> FeatureCell.On(a[0] as String, a[1] as Tier, a[2] as Boolean, a[3] as String, a[4] as String) },
                        { v -> arrayOf(v.name, v.tier, v.next, v.said, v.title, "on") },
                    )),
                Variant("off", FeatureCell.Off::class.java, obj(
                        listOf(
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("tier", { Tier.ADAPTER }, optional = false, nullable = false),
                        Field("next", { Bool }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("state", { tag("off") }, optional = false, nullable = false),
                        ),
                        { a -> FeatureCell.Off(a[0] as String, a[1] as Tier, a[2] as Boolean, a[3] as String, a[4] as String) },
                        { v -> arrayOf(v.name, v.tier, v.next, v.said, v.title, "off") },
                    )),
                Variant("gap", FeatureCell.Gap::class.java, obj(
                        listOf(
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("tier", { Tier.ADAPTER }, optional = false, nullable = false),
                        Field("next", { Bool }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("state", { tag("gap") }, optional = false, nullable = false),
                        Field("code", { Str }, optional = false, nullable = false),
                        ),
                        { a -> FeatureCell.Gap(a[0] as String, a[1] as Tier, a[2] as Boolean, a[3] as String, a[4] as String, a[6] as String) },
                        { v -> arrayOf(v.name, v.tier, v.next, v.said, v.title, "gap", v.code) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class FeatureColumn(
    val machine: String,
    val said: String? = null,
    val cells: List<FeatureCell>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FeatureColumn> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            Field("cells", { arr(FeatureCell.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> FeatureColumn(a[0] as String, a[1] as String?, a[2] as List<FeatureCell>) },
            { v -> arrayOf(v.machine, v.said, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FeaturesMatrixReply(
    val columns: List<FeatureColumn>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FeaturesMatrixReply> = obj(
            listOf(
            Field("columns", { arr(FeatureColumn.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> FeaturesMatrixReply(a[0] as List<FeatureColumn>) },
            { v -> arrayOf(v.columns) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FeaturesSet(
    val off: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FeaturesSet> = obj(
            listOf(
            Field("off", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> FeaturesSet(a[0] as List<String>) },
            { v -> arrayOf(v.off) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FeaturesSetReply(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FeaturesSetReply> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> FeaturesSetReply(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

enum class FileState(val wire: String) {
    ABSENT("absent"),
    OK("ok"),
    UNREADABLE("unreadable"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FileState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FirstRun(
    val steps: List<FirstRunStep>,
    val skipped: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FirstRun> = obj(
            listOf(
            Field("steps", { arr(FirstRunStep.ADAPTER) }, optional = false, nullable = false),
            Field("skipped", { Bool }, optional = false, nullable = false),
            ),
            { a -> FirstRun(a[0] as List<FirstRunStep>, a[1] as Boolean) },
            { v -> arrayOf(v.steps, v.skipped) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FirstRunAct(
    val label: String,
    val go: FirstRunGo,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FirstRunAct> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("go", { FirstRunGo.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FirstRunAct(a[0] as String, a[1] as FirstRunGo) },
            { v -> arrayOf(v.label, v.go) },
        )
    }
}

enum class FirstRunGo(val wire: String) {
    ALIASES("aliases"),
    ADD_MACHINE("add_machine"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FirstRunGo> = enumOf(entries) { it.wire }
    }
}

data object FirstRunReq {
    val ADAPTER: JsonAdapter<FirstRunReq> = obj(emptyList(), { FirstRunReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class FirstRunStep(
    val id: FirstRunStepId,
    val done: Boolean,
    val name: String,
    val hint: String,
    val act: FirstRunAct,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FirstRunStep> = obj(
            listOf(
            Field("id", { FirstRunStepId.ADAPTER }, optional = false, nullable = false),
            Field("done", { Bool }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("hint", { Str }, optional = false, nullable = false),
            Field("act", { FirstRunAct.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FirstRunStep(a[0] as FirstRunStepId, a[1] as Boolean, a[2] as String, a[3] as String, a[4] as FirstRunAct) },
            { v -> arrayOf(v.id, v.done, v.name, v.hint, v.act) },
        )
    }
}

enum class FirstRunStepId(val wire: String) {
    TERMINAL("terminal"),
    REMOTE("remote"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FirstRunStepId> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FleetLines(
    val line: String,
    val hint: String,
    val count: String,
    val allListed: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FleetLines> = obj(
            listOf(
            Field("line", { Str }, optional = false, nullable = false),
            Field("hint", { Str }, optional = false, nullable = false),
            Field("count", { Str }, optional = false, nullable = false),
            Field("allListed", { Bool }, optional = false, nullable = false),
            ),
            { a -> FleetLines(a[0] as String, a[1] as String, a[2] as String, a[3] as Boolean) },
            { v -> arrayOf(v.line, v.hint, v.count, v.allListed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FootprintClient(
    val home: String,
    val path: String? = null,
    val webview: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FootprintClient> = obj(
            listOf(
            Field("home", { Str }, optional = false, nullable = false),
            Field("path", { opt(Str) }, optional = true, nullable = true),
            Field("webview", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> FootprintClient(a[0] as String, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.home, v.path, v.webview) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FootprintReq(
    val client: FootprintClient? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FootprintReq> = obj(
            listOf(
            Field("client", { opt(FootprintClient.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> FootprintReq(a[0] as FootprintClient?) },
            { v -> arrayOf(v.client) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForwardId(
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForwardId> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> ForwardId(a[0] as String) },
            { v -> arrayOf(v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForwardRow(
    val id: String,
    val origin: String,
    val localPort: Int,
    val remoteHost: String,
    val remotePort: Int,
    val state: ForwardRowState,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForwardRow> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("origin", { Str }, optional = false, nullable = false),
            Field("localPort", { Int32 }, optional = false, nullable = false),
            Field("remoteHost", { Str }, optional = false, nullable = false),
            Field("remotePort", { Int32 }, optional = false, nullable = false),
            Field("state", { ForwardRowState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> ForwardRow(a[0] as String, a[1] as String, a[2] as Int, a[3] as String, a[4] as Int, a[5] as ForwardRowState, a[6] as String) },
            { v -> arrayOf(v.id, v.origin, v.localPort, v.remoteHost, v.remotePort, v.state, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForwardStartReq(
    val origin: String,
    val localPort: String,
    val remoteHost: String,
    val remotePort: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForwardStartReq> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("localPort", { Str }, optional = false, nullable = false),
            Field("remoteHost", { Str }, optional = false, nullable = false),
            Field("remotePort", { Str }, optional = false, nullable = false),
            ),
            { a -> ForwardStartReq(a[0] as String, a[1] as String, a[2] as String, a[3] as String) },
            { v -> arrayOf(v.origin, v.localPort, v.remoteHost, v.remotePort) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ForwardStarted(
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForwardStarted> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> ForwardStarted(a[0] as String) },
            { v -> arrayOf(v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Forwards(
    val forwards: List<ForwardRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Forwards> = obj(
            listOf(
            Field("forwards", { arr(ForwardRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Forwards(a[0] as List<ForwardRow>) },
            { v -> arrayOf(v.forwards) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Host(
    val label: String,
    val host: String,
    val port: Long? = null,
    val user: String,
    val keyPath: String,
    val addresses: List<String>,
    val jump: String,
    val connect: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Host> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("host", { Str }, optional = false, nullable = false),
            Field("port", { opt(Lng) }, optional = true, nullable = true),
            Field("user", { Str }, optional = false, nullable = false),
            Field("keyPath", { Str }, optional = false, nullable = false),
            Field("addresses", { arr(Str) }, optional = false, nullable = false),
            Field("jump", { Str }, optional = false, nullable = false),
            Field("connect", { Bool }, optional = false, nullable = false),
            ),
            { a -> Host(a[0] as String, a[1] as String, a[2] as Long?, a[3] as String, a[4] as String, a[5] as List<String>, a[6] as String, a[7] as Boolean) },
            { v -> arrayOf(v.label, v.host, v.port, v.user, v.keyPath, v.addresses, v.jump, v.connect) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HostKeysForgetReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HostKeysForgetReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> HostKeysForgetReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Installed(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Installed> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> Installed(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class KeyAddReq(
    val key: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<KeyAddReq> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            ),
            { a -> KeyAddReq(a[0] as String) },
            { v -> arrayOf(v.key) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class KeyAdded(
    val outcome: PushOutcome,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<KeyAdded> = obj(
            listOf(
            Field("outcome", { PushOutcome.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> KeyAdded(a[0] as PushOutcome, a[1] as String) },
            { v -> arrayOf(v.outcome, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LastSeen(
    val accounts: Seen<AccountsList>?,
    val data: Seen<DataReport>?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LastSeen> = obj(
            listOf(
            Field("accounts", { opt(Seen.adapter(AccountsList.ADAPTER)) }, optional = false, nullable = true),
            Field("data", { opt(Seen.adapter(DataReport.ADAPTER)) }, optional = false, nullable = true),
            ),
            { a -> LastSeen(a[0] as Seen<AccountsList>?, a[1] as Seen<DataReport>?) },
            { v -> arrayOf(v.accounts, v.data) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LastSeenReadReq(
    val origin: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LastSeenReadReq> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            ),
            { a -> LastSeenReadReq(a[0] as String) },
            { v -> arrayOf(v.origin) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LastSeenWriteReq(
    val origin: String,
    val kind: SeenKind? = null,
    val value: Map<String, Raw>? = null,
    val forget: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LastSeenWriteReq> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("kind", { opt(SeenKind.ADAPTER) }, optional = true, nullable = true),
            Field("value", { opt(dict(RawJson)) }, optional = true, nullable = true),
            Field("forget", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> LastSeenWriteReq(a[0] as String, a[1] as SeenKind?, a[2] as Map<String, Raw>?, a[3] as Boolean?) },
            { v -> arrayOf(v.origin, v.kind, v.value, v.forget) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LastSeenWritten(
    val atMs: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LastSeenWritten> = obj(
            listOf(
            Field("atMs", { U64 }, optional = false, nullable = false),
            ),
            { a -> LastSeenWritten(a[0] as Long) },
            { v -> arrayOf(v.atMs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LogTail(
    val path: String?,
    val sizeText: String?,
    val text: String,
    val truncated: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LogTail> = obj(
            listOf(
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("size_text", { opt(Str) }, optional = false, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            ),
            { a -> LogTail(a[0] as String?, a[1] as String?, a[2] as String, a[3] as Boolean) },
            { v -> arrayOf(v.path, v.sizeText, v.text, v.truncated) },
        )
    }
}

enum class MachineDot(val wire: String) {
    UP("up"),
    PENDING("pending"),
    WARN("warn"),
    FAILED("failed"),
    OFF("off"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineDot> = enumOf(entries) { it.wire }
    }
}

sealed interface MachineEdit {
    /** 判别格（`op`）那个词。 */
    val op: String

    val where: List<ElemKey>

    @Suppress("UNCHECKED_CAST")
    data class Setin(
        override val where: List<ElemKey>,
        val field: String,
        val value: Raw,
    ) : MachineEdit, Ordered {
        override val op: String get() = "setin"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Insertin(
        override val where: List<ElemKey>,
        val value: Raw,
    ) : MachineEdit, Ordered {
        override val op: String get() = "insertin"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Removein(
        override val where: List<ElemKey>,
    ) : MachineEdit, Ordered {
        override val op: String get() = "removein"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<MachineEdit> =
            tagged<MachineEdit>(
                "op",
                listOf(
                Variant("setin", MachineEdit.Setin::class.java, obj(
                        listOf(
                        Field("op", { tag("setin") }, optional = false, nullable = false),
                        Field("where", { arr(ElemKey.ADAPTER) }, optional = false, nullable = false),
                        Field("field", { Str }, optional = false, nullable = false),
                        Field("value", { RawJson }, optional = false, nullable = false),
                        ),
                        { a -> MachineEdit.Setin(a[1] as List<ElemKey>, a[2] as String, a[3] as Raw) },
                        { v -> arrayOf("setin", v.where, v.field, v.value) },
                    )),
                Variant("insertin", MachineEdit.Insertin::class.java, obj(
                        listOf(
                        Field("op", { tag("insertin") }, optional = false, nullable = false),
                        Field("where", { arr(ElemKey.ADAPTER) }, optional = false, nullable = false),
                        Field("value", { RawJson }, optional = false, nullable = false),
                        ),
                        { a -> MachineEdit.Insertin(a[1] as List<ElemKey>, a[2] as Raw) },
                        { v -> arrayOf("insertin", v.where, v.value) },
                    )),
                Variant("removein", MachineEdit.Removein::class.java, obj(
                        listOf(
                        Field("op", { tag("removein") }, optional = false, nullable = false),
                        Field("where", { arr(ElemKey.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MachineEdit.Removein(a[1] as List<ElemKey>) },
                        { v -> arrayOf("removein", v.where) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineFault(
    val code: MachineFaultCode,
    val name: String,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineFault> = obj(
            listOf(
            Field("code", { MachineFaultCode.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineFault(a[0] as MachineFaultCode, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.code, v.name, v.said) },
        )
    }
}

enum class MachineFaultCode(val wire: String) {
    NO_HOST("no_host"),
    NO_USER("no_user"),
    PORT("port"),
    NAME_TAKEN("name_taken"),
    LEADING_DASH("leading_dash"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineFaultCode> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineFind(
    val hit: MachineHit?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineFind> = obj(
            listOf(
            Field("hit", { opt(MachineHit.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> MachineFind(a[0] as MachineHit?) },
            { v -> arrayOf(v.hit) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineFindReq(
    val query: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineFindReq> = obj(
            listOf(
            Field("query", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineFindReq(a[0] as String) },
            { v -> arrayOf(v.query) },
        )
    }
}

enum class MachineFix(val wire: String) {
    RETRY("retry"),
    CONN_SETTINGS("conn_settings"),
    PUSH_KEY("push_key"),
    COMPARE_FINGERPRINT("compare_fingerprint"),
    UPDATE("update"),
    CONNECT("connect"),
    INSTALL("install"),
    USE_KEY("use_key"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineFix> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineFixButton(
    val fix: MachineFix,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineFixButton> = obj(
            listOf(
            Field("fix", { MachineFix.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineFixButton(a[0] as MachineFix, a[1] as String) },
            { v -> arrayOf(v.fix, v.label) },
        )
    }
}

enum class MachineFrom(val wire: String) {
    LOCAL("local"),
    TABLE("table"),
    SSH_CONFIG("ssh_config"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineFrom> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineHit(
    val machine: String,
    val from: MachineFrom,
    val nth: Int?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineHit> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("from", { MachineFrom.ADAPTER }, optional = false, nullable = false),
            Field("nth", { opt(Int32) }, optional = false, nullable = true),
            ),
            { a -> MachineHit(a[0] as String, a[1] as MachineFrom, a[2] as Int?) },
            { v -> arrayOf(v.machine, v.from, v.nth) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineMenu(
    val from: MachineFrom,
    val head: MachineState?,
    val actions: List<MenuAction>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineMenu> = obj(
            listOf(
            Field("from", { MachineFrom.ADAPTER }, optional = false, nullable = false),
            Field("head", { opt(MachineState.ADAPTER) }, optional = false, nullable = true),
            Field("actions", { arr(MenuAction.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MachineMenu(a[0] as MachineFrom, a[1] as MachineState?, a[2] as List<MenuAction>) },
            { v -> arrayOf(v.from, v.head, v.actions) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineMenuReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineMenuReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineMenuReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineRead(
    val machines: Map<String, MachineState>,
    val empty: FleetLines,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineRead> = obj(
            listOf(
            Field("machines", { dict(MachineState.ADAPTER) }, optional = false, nullable = false),
            Field("empty", { FleetLines.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> MachineRead(a[0] as Map<String, MachineState>, a[1] as FleetLines) },
            { v -> arrayOf(v.machines, v.empty) },
        )
    }
}

data object MachineReadReq {
    val ADAPTER: JsonAdapter<MachineReadReq> = obj(emptyList(), { MachineReadReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class MachineRow(
    val name: String,
    val host: Host,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineRow> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("host", { Host.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> MachineRow(a[0] as String, a[1] as Host) },
            { v -> arrayOf(v.name, v.host) },
        )
    }
}

enum class MachineStage(val wire: String) {
    DEPLOY("deploy"),
    ATTACH("attach"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineStage> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineState(
    val name: String,
    val state: MachineStateKind,
    val dot: MachineDot,
    val linked: Boolean,
    val offline: Boolean,
    val askSummary: Boolean,
    val reason: DialWhy?,
    val stage: MachineStage?,
    val version: String?,
    val os: String?,
    val word: String,
    val said: String,
    val offlineSaid: String,
    val heldSaid: String,
    val withdrawHeld: String,
    val rewindHeld: String,
    val fixes: List<MachineFixButton>,
    val seenHostKey: String?,
    val expectedHostKey: String?,
    val detail: String?,
    val route: String? = null,
    val strip: MachineStripLine? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineState> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("state", { MachineStateKind.ADAPTER }, optional = false, nullable = false),
            Field("dot", { MachineDot.ADAPTER }, optional = false, nullable = false),
            Field("linked", { Bool }, optional = false, nullable = false),
            Field("offline", { Bool }, optional = false, nullable = false),
            Field("askSummary", { Bool }, optional = false, nullable = false),
            Field("reason", { opt(DialWhy.ADAPTER) }, optional = false, nullable = true),
            Field("stage", { opt(MachineStage.ADAPTER) }, optional = false, nullable = true),
            Field("version", { opt(Str) }, optional = false, nullable = true),
            Field("os", { opt(Str) }, optional = false, nullable = true),
            Field("word", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("offlineSaid", { Str }, optional = false, nullable = false),
            Field("heldSaid", { Str }, optional = false, nullable = false),
            Field("withdrawHeld", { Str }, optional = false, nullable = false),
            Field("rewindHeld", { Str }, optional = false, nullable = false),
            Field("fixes", { arr(MachineFixButton.ADAPTER) }, optional = false, nullable = false),
            Field("seenHostKey", { opt(Str) }, optional = false, nullable = true),
            Field("expectedHostKey", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("route", { opt(Str) }, optional = true, nullable = true),
            Field("strip", { opt(MachineStripLine.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> MachineState(a[0] as String, a[1] as MachineStateKind, a[2] as MachineDot, a[3] as Boolean, a[4] as Boolean, a[5] as Boolean, a[6] as DialWhy?, a[7] as MachineStage?, a[8] as String?, a[9] as String?, a[10] as String, a[11] as String, a[12] as String, a[13] as String, a[14] as String, a[15] as String, a[16] as List<MachineFixButton>, a[17] as String?, a[18] as String?, a[19] as String?, a[20] as String?, a[21] as MachineStripLine?) },
            { v -> arrayOf(v.name, v.state, v.dot, v.linked, v.offline, v.askSummary, v.reason, v.stage, v.version, v.os, v.word, v.said, v.offlineSaid, v.heldSaid, v.withdrawHeld, v.rewindHeld, v.fixes, v.seenHostKey, v.expectedHostKey, v.detail, v.route, v.strip) },
        )
    }
}

enum class MachineStateKind(val wire: String) {
    UP("up"),
    CONNECTING("connecting"),
    INSTALLING("installing"),
    UPDATING("updating"),
    DOWN("down"),
    HOST_KEY_CHANGED("host_key_changed"),
    NEEDS_UPDATE("needs_update"),
    NEWER("newer"),
    DISABLED("disabled"),
    UNSUPPORTED("unsupported"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineStateKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineStopReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineStopReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineStopReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineStopped(
    val stopped: String,
    val pid: Int?,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineStopped> = obj(
            listOf(
            Field("stopped", { Str }, optional = false, nullable = false),
            Field("pid", { opt(Int32) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineStopped(a[0] as String, a[1] as Int?, a[2] as String) },
            { v -> arrayOf(v.stopped, v.pid, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineStripLine(
    val tone: Tone,
    val progress: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineStripLine> = obj(
            listOf(
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("progress", { Bool }, optional = false, nullable = false),
            ),
            { a -> MachineStripLine(a[0] as Tone, a[1] as Boolean) },
            { v -> arrayOf(v.tone, v.progress) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineWakeReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineWakeReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> MachineWakeReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachinesEdits(
    val edits: List<MachineEdit>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachinesEdits> = obj(
            listOf(
            Field("edits", { arr(MachineEdit.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MachinesEdits(a[0] as List<MachineEdit>) },
            { v -> arrayOf(v.edits) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachinesReply(
    val state: FileState,
    val reason: String?,
    val detail: String?,
    val path: String?,
    val hosts: List<MachineRow>,
    val hostKeys: Map<String, List<String>>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachinesReply> = obj(
            listOf(
            Field("state", { FileState.ADAPTER }, optional = false, nullable = false),
            Field("reason", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("hosts", { arr(MachineRow.ADAPTER) }, optional = false, nullable = false),
            Field("hostKeys", { dict(arr(Str)) }, optional = false, nullable = false),
            ),
            { a -> MachinesReply(a[0] as FileState, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as List<MachineRow>, a[5] as Map<String, List<String>>) },
            { v -> arrayOf(v.state, v.reason, v.detail, v.path, v.hosts, v.hostKeys) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachinesSet(
    val machines: MachinesReply,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachinesSet> = obj(
            listOf(
            Field("machines", { MachinesReply.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> MachinesSet(a[0] as MachinesReply) },
            { v -> arrayOf(v.machines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachinesTried(
    val fault: MachineFault?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachinesTried> = obj(
            listOf(
            Field("fault", { opt(MachineFault.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> MachinesTried(a[0] as MachineFault?) },
            { v -> arrayOf(v.fault) },
        )
    }
}

enum class MenuAct(val wire: String) {
    OPEN_TERMINAL("open_terminal"),
    NEW_SESSION("new_session"),
    FILES("files"),
    MACHINE_STATUS("machine_status"),
    ADD_MACHINE("add_machine"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MenuAct> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MenuAction(
    val act: MenuAct,
    val sub: String?,
    val blocked: String?,
    val note: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MenuAction> = obj(
            listOf(
            Field("act", { MenuAct.ADAPTER }, optional = false, nullable = false),
            Field("sub", { opt(Str) }, optional = false, nullable = true),
            Field("blocked", { opt(Str) }, optional = false, nullable = true),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> MenuAction(a[0] as MenuAct, a[1] as String?, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.act, v.sub, v.blocked, v.note) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OnPath(
    val verdict: OnPathVerdict,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OnPath> = obj(
            listOf(
            Field("verdict", { OnPathVerdict.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> OnPath(a[0] as OnPathVerdict, a[1] as String) },
            { v -> arrayOf(v.verdict, v.said) },
        )
    }
}

enum class OnPathVerdict(val wire: String) {
    OURS("ours"),
    OTHER("other"),
    ABSENT("absent"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OnPathVerdict> = enumOf(entries) { it.wire }
    }
}

enum class OwnClass(val wire: String) {
    TRUTH("truth"),
    CACHE("cache"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OwnClass> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class OwnIo(
    val rows: List<OwnIoRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OwnIo> = obj(
            listOf(
            Field("rows", { arr(OwnIoRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> OwnIo(a[0] as List<OwnIoRow>) },
            { v -> arrayOf(v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OwnIoRow(
    val id: String,
    val wrote: String,
    val rate: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OwnIoRow> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("wrote", { Str }, optional = false, nullable = false),
            Field("rate", { Str }, optional = false, nullable = false),
            ),
            { a -> OwnIoRow(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.id, v.wrote, v.rate) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OwnItem(
    val id: String,
    val what: String,
    val path: String,
    val label: String,
    val abs: String,
    val dir: Boolean,
    val `class`: OwnClass,
    val exists: Boolean,
    val absentSaid: String?,
    val sizeText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OwnItem> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("what", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("abs", { Str }, optional = false, nullable = false),
            Field("dir", { Bool }, optional = false, nullable = false),
            Field("class", { OwnClass.ADAPTER }, optional = false, nullable = false),
            Field("exists", { Bool }, optional = false, nullable = false),
            Field("absent_said", { opt(Str) }, optional = false, nullable = true),
            Field("size_text", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> OwnItem(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as Boolean, a[6] as OwnClass, a[7] as Boolean, a[8] as String?, a[9] as String?) },
            { v -> arrayOf(v.id, v.what, v.path, v.label, v.abs, v.dir, v.`class`, v.exists, v.absentSaid, v.sizeText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlaceAnswer(
    val action: PlaceAnswerAction,
    val why: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlaceAnswer> = obj(
            listOf(
            Field("action", { PlaceAnswerAction.ADAPTER }, optional = false, nullable = false),
            Field("why", { Str }, optional = false, nullable = false),
            ),
            { a -> PlaceAnswer(a[0] as PlaceAnswerAction, a[1] as String) },
            { v -> arrayOf(v.action, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlaceReq(
    val dest: String,
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlaceReq> = obj(
            listOf(
            Field("dest", { Str }, optional = false, nullable = false),
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> PlaceReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.dest, v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PluginList(
    val plugins: List<PluginRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PluginList> = obj(
            listOf(
            Field("plugins", { arr(PluginRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PluginList(a[0] as List<PluginRow>) },
            { v -> arrayOf(v.plugins) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PluginRow(
    val name: String,
    val path: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PluginRow> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            ),
            { a -> PluginRow(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.name, v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PluginsAddReq(
    val path: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PluginsAddReq> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            ),
            { a -> PluginsAddReq(a[0] as String) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PluginsRemoveReq(
    val name: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PluginsRemoveReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            ),
            { a -> PluginsRemoveReq(a[0] as String) },
            { v -> arrayOf(v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Prefs(
    val launchers: Map<String, String>,
    val resumeWhere: ResumeWhere,
    val models: Map<String, String>,
    val permissionModes: Map<String, String>,
    val contextLimits: Map<String, Long>,
    val agentHomes: Map<String, String>,
    val pbDir: String?,
    val planDirs: List<String>,
    val childTab: Tab,
    val bgTab: Tab,
    val statusLine: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Prefs> = obj(
            listOf(
            Field("launchers", { dict(Str) }, optional = false, nullable = false),
            Field("resumeWhere", { ResumeWhere.ADAPTER }, optional = false, nullable = false),
            Field("models", { dict(Str) }, optional = false, nullable = false),
            Field("permissionModes", { dict(Str) }, optional = false, nullable = false),
            Field("contextLimits", { dict(Lng) }, optional = false, nullable = false),
            Field("agentHomes", { dict(Str) }, optional = false, nullable = false),
            Field("pbDir", { opt(Str) }, optional = false, nullable = true),
            Field("planDirs", { arr(Str) }, optional = false, nullable = false),
            Field("childTab", { Tab.ADAPTER }, optional = false, nullable = false),
            Field("bgTab", { Tab.ADAPTER }, optional = false, nullable = false),
            Field("statusLine", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Prefs(a[0] as Map<String, String>, a[1] as ResumeWhere, a[2] as Map<String, String>, a[3] as Map<String, String>, a[4] as Map<String, Long>, a[5] as Map<String, String>, a[6] as String?, a[7] as List<String>, a[8] as Tab, a[9] as Tab, a[10] as String?) },
            { v -> arrayOf(v.launchers, v.resumeWhere, v.models, v.permissionModes, v.contextLimits, v.agentHomes, v.pbDir, v.planDirs, v.childTab, v.bgTab, v.statusLine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PrefsReply(
    val state: FileState,
    val reason: String?,
    val detail: String?,
    val path: String?,
    val prefs: Prefs,
    val contextLimitsText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PrefsReply> = obj(
            listOf(
            Field("state", { FileState.ADAPTER }, optional = false, nullable = false),
            Field("reason", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("prefs", { Prefs.ADAPTER }, optional = false, nullable = false),
            Field("contextLimitsText", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PrefsReply(a[0] as FileState, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as Prefs, a[5] as String?) },
            { v -> arrayOf(v.state, v.reason, v.detail, v.path, v.prefs, v.contextLimitsText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PrefsSet(
    val launchers: Map<String, String>? = null,
    val resumeWhere: ResumeWhere? = null,
    val models: Map<String, String?>? = null,
    val permissionModes: Map<String, String?>? = null,
    val contextLimits: Map<String, Long>? = null,
    val agentHomes: Map<String, String>? = null,
    val childTab: Tab? = null,
    val bgTab: Tab? = null,
    val pbDir: String? = null,
    val planDirs: List<String>? = null,
    val statusLine: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PrefsSet> = obj(
            listOf(
            Field("launchers", { opt(dict(Str)) }, optional = true, nullable = true),
            Field("resumeWhere", { opt(ResumeWhere.ADAPTER) }, optional = true, nullable = true),
            Field("models", { opt(dict(opt(Str))) }, optional = true, nullable = true),
            Field("permissionModes", { opt(dict(opt(Str))) }, optional = true, nullable = true),
            Field("contextLimits", { opt(dict(Lng)) }, optional = true, nullable = true),
            Field("agentHomes", { opt(dict(Str)) }, optional = true, nullable = true),
            Field("childTab", { opt(Tab.ADAPTER) }, optional = true, nullable = true),
            Field("bgTab", { opt(Tab.ADAPTER) }, optional = true, nullable = true),
            Field("pbDir", { opt(Str) }, optional = true, nullable = true),
            Field("planDirs", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("statusLine", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PrefsSet(a[0] as Map<String, String>?, a[1] as ResumeWhere?, a[2] as Map<String, String?>?, a[3] as Map<String, String?>?, a[4] as Map<String, Long>?, a[5] as Map<String, String>?, a[6] as Tab?, a[7] as Tab?, a[8] as String?, a[9] as List<String>?, a[10] as String?) },
            { v -> arrayOf(v.launchers, v.resumeWhere, v.models, v.permissionModes, v.contextLimits, v.agentHomes, v.childTab, v.bgTab, v.pbDir, v.planDirs, v.statusLine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ProbeReq(
    val ticket: String,
    val machine: Host,
    val confirmedHostKey: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProbeReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("machine", { Host.ADAPTER }, optional = false, nullable = false),
            Field("confirmed_host_key", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ProbeReq(a[0] as String, a[1] as Host, a[2] as String?) },
            { v -> arrayOf(v.ticket, v.machine, v.confirmedHostKey) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PubkeyPushReq(
    val machine: Host,
    val pubKeyPath: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PubkeyPushReq> = obj(
            listOf(
            Field("machine", { Host.ADAPTER }, optional = false, nullable = false),
            Field("pubKeyPath", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PubkeyPushReq(a[0] as Host, a[1] as String?) },
            { v -> arrayOf(v.machine, v.pubKeyPath) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PubkeyPushed(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PubkeyPushed> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> PubkeyPushed(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

enum class PushOutcome(val wire: String) {
    ADDED("added"),
    ALREADY("already"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PushOutcome> = enumOf(entries) { it.wire }
    }
}

enum class ResumeWhere(val wire: String) {
    MANAGED("managed"),
    TMUX("tmux"),
    AS_STARTED("as_started"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ResumeWhere> = enumOf(entries) { it.wire }
    }
}

sealed interface Seen<T> {
    /** 判别格（`state`）那个词。 */
    val state: String

    val seen: SeenAt

    @Suppress("UNCHECKED_CAST")
    data class Kept<T>(
        override val seen: SeenAt,
        val value: T,
    ) : Seen<T>, Ordered {
        override val state: String get() = "kept"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unreadable<T>(
        override val seen: SeenAt,
    ) : Seen<T>, Ordered {
        override val state: String get() = "unreadable"
        override var wireOrder: IntArray? = null
    }

    companion object {
        fun <T> adapter(adT: JsonAdapter<T>): JsonAdapter<Seen<T>> =
            tagged<Seen<T>>(
                "state",
                listOf(
                Variant("kept", Seen.Kept::class.java as Class<out Seen<T>>, obj(
                        listOf(
                        Field("state", { tag("kept") }, optional = false, nullable = false),
                        Field("seen", { SeenAt.ADAPTER }, optional = false, nullable = false),
                        Field("value", { adT }, optional = false, nullable = false),
                        ),
                        { a -> Seen.Kept<T>(a[1] as SeenAt, a[2] as T) },
                        { v -> arrayOf("kept", v.seen, v.value) },
                    )),
                Variant("unreadable", Seen.Unreadable::class.java as Class<out Seen<T>>, obj(
                        listOf(
                        Field("state", { tag("unreadable") }, optional = false, nullable = false),
                        Field("seen", { SeenAt.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> Seen.Unreadable<T>(a[1] as SeenAt) },
                        { v -> arrayOf("unreadable", v.seen) },
                    )),
                ),
            )
    }
}

enum class SeenKind(val wire: String) {
    ACCOUNTS("accounts"),
    DATA("data"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SeenKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SshImportGroup(
    val label: String,
    val host: String,
    val port: Int,
    val user: String,
    val keyPath: String?,
    val addresses: List<String>,
    val jump: String?,
    val members: List<SshImportMember>,
    val inList: Boolean,
    val summary: String,
    val splitInto: String,
    val splitAction: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SshImportGroup> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("host", { Str }, optional = false, nullable = false),
            Field("port", { Int32 }, optional = false, nullable = false),
            Field("user", { Str }, optional = false, nullable = false),
            Field("keyPath", { opt(Str) }, optional = false, nullable = true),
            Field("addresses", { arr(Str) }, optional = false, nullable = false),
            Field("jump", { opt(Str) }, optional = false, nullable = true),
            Field("members", { arr(SshImportMember.ADAPTER) }, optional = false, nullable = false),
            Field("inList", { Bool }, optional = false, nullable = false),
            Field("summary", { Str }, optional = false, nullable = false),
            Field("splitInto", { Str }, optional = false, nullable = false),
            Field("splitAction", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SshImportGroup(a[0] as String, a[1] as String, a[2] as Int, a[3] as String, a[4] as String?, a[5] as List<String>, a[6] as String?, a[7] as List<SshImportMember>, a[8] as Boolean, a[9] as String, a[10] as String, a[11] as String?) },
            { v -> arrayOf(v.label, v.host, v.port, v.user, v.keyPath, v.addresses, v.jump, v.members, v.inList, v.summary, v.splitInto, v.splitAction) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SshImportMember(
    val alias: String,
    val host: String,
    val port: Int,
    val proxyJump: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SshImportMember> = obj(
            listOf(
            Field("alias", { Str }, optional = false, nullable = false),
            Field("host", { Str }, optional = false, nullable = false),
            Field("port", { Int32 }, optional = false, nullable = false),
            Field("proxyJump", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SshImportMember(a[0] as String, a[1] as String, a[2] as Int, a[3] as String?) },
            { v -> arrayOf(v.alias, v.host, v.port, v.proxyJump) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SshImported(
    val groups: List<SshImportGroup>,
    val partial: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SshImported> = obj(
            listOf(
            Field("groups", { arr(SshImportGroup.ADAPTER) }, optional = false, nullable = false),
            Field("partial", { Bool }, optional = false, nullable = false),
            ),
            { a -> SshImported(a[0] as List<SshImportGroup>, a[1] as Boolean) },
            { v -> arrayOf(v.groups, v.partial) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class StatusField(
    val key: String,
    val says: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StatusField> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("says", { Str }, optional = false, nullable = false),
            ),
            { a -> StatusField(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.key, v.says) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class StatusLinePreview(
    val line: String?,
    val unknownSaid: String?,
    val fields: List<StatusField>,
    val defaultTemplate: String,
    val from: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StatusLinePreview> = obj(
            listOf(
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("unknownSaid", { opt(Str) }, optional = false, nullable = true),
            Field("fields", { arr(StatusField.ADAPTER) }, optional = false, nullable = false),
            Field("defaultTemplate", { Str }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            ),
            { a -> StatusLinePreview(a[0] as String?, a[1] as String?, a[2] as List<StatusField>, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.line, v.unknownSaid, v.fields, v.defaultTemplate, v.from) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class StatusLinePreviewReq(
    val template: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StatusLinePreviewReq> = obj(
            listOf(
            Field("template", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> StatusLinePreviewReq(a[0] as String?) },
            { v -> arrayOf(v.template) },
        )
    }
}

enum class Tier(val wire: String) {
    CORE("core"),
    OPTIONAL("optional"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Tier> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class UndoAt(
    val page: String,
    val tab: String? = null,
    val anchor: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UndoAt> = obj(
            listOf(
            Field("page", { Str }, optional = false, nullable = false),
            Field("tab", { opt(Str) }, optional = true, nullable = true),
            Field("anchor", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> UndoAt(a[0] as String, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.page, v.tab, v.anchor) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Uninstalled(
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Uninstalled> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> Uninstalled(a[0] as String) },
            { v -> arrayOf(v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class UserPath(
    val state: UserPathState,
    val said: String,
    val detail: String?,
    val command: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UserPath> = obj(
            listOf(
            Field("state", { UserPathState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("command", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> UserPath(a[0] as UserPathState, a[1] as String, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.state, v.said, v.detail, v.command) },
        )
    }
}

enum class UserPathOp(val wire: String) {
    READ("read"),
    ADD("add"),
    REMOVE("remove"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<UserPathOp> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class UserPathReq(
    val op: UserPathOp,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UserPathReq> = obj(
            listOf(
            Field("op", { UserPathOp.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> UserPathReq(a[0] as UserPathOp) },
            { v -> arrayOf(v.op) },
        )
    }
}

enum class UserPathState(val wire: String) {
    ON("on"),
    OFF("off"),
    UNKNOWN("unknown"),
    NOT_WINDOWS("not_windows"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<UserPathState> = enumOf(entries) { it.wire }
    }
}
