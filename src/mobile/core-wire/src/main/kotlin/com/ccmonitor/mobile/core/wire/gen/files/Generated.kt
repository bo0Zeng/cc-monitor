// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedFilesKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter
import com.squareup.moshi.JsonReader

@Suppress("UNCHECKED_CAST")
data class ActState(
    val action: Action,
    val text: String,
    val why: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ActState> = obj(
            listOf(
            Field("action", { Action.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ActState(a[0] as Action, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.action, v.text, v.why) },
        )
    }
}

enum class Action(val wire: String) {
    OPEN("open"),
    EDIT("edit"),
    VIEW("view"),
    COPY("copy"),
    DOWNLOAD("download"),
    SIZE("size"),
    EXTRACT("extract"),
    CROSS_COPY("cross_copy"),
    ACROSS("across"),
    COPY_TO("copy_to"),
    RENAME("rename"),
    CHMOD("chmod"),
    DELETE("delete"),
    PROPERTIES("properties"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Action> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachItem(
    val name: String,
    val bytes: Long,
    val dir: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachItem> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("dir", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> AttachItem(a[0] as String, a[1] as Long, a[2] as Boolean?) },
            { v -> arrayOf(v.name, v.bytes, v.dir) },
        )
    }
}

enum class AttachRefused(val wire: String) {
    IS_DIR("is_dir"),
    TOO_BIG("too_big"),
    TOO_MANY("too_many"),
    TOO_MUCH("too_much"),
    DIR_FULL("dir_full"),
    NOT_WRITABLE("not_writable"),
    NO_SESSION("no_session"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AttachRefused> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachVerdict(
    val ok: Boolean,
    val `class`: FileClass,
    val classText: String,
    val why: AttachRefused? = null,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachVerdict> = obj(
            listOf(
            Field("ok", { Bool }, optional = false, nullable = false),
            Field("class", { FileClass.ADAPTER }, optional = false, nullable = false),
            Field("class_text", { Str }, optional = false, nullable = false),
            Field("why", { opt(AttachRefused.ADAPTER) }, optional = true, nullable = true),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AttachVerdict(a[0] as Boolean, a[1] as FileClass, a[2] as String, a[3] as AttachRefused?, a[4] as String?) },
            { v -> arrayOf(v.ok, v.`class`, v.classText, v.why, v.said) },
        )
    }
}

sealed interface BatchEnd {
    /** 判别格（`end`）那个词。 */
    val end: String

    @Suppress("UNCHECKED_CAST")
    data class Done(
        val reply: BatchReply,
    ) : BatchEnd, Ordered {
        override val end: String get() = "done"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val failed: com.ccmonitor.mobile.core.wire.gen.Failed,
    ) : BatchEnd, Ordered {
        override val end: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    data object Dropped : BatchEnd {
        override val end: String get() = "dropped"
    }

    companion object {
        val ADAPTER: JsonAdapter<BatchEnd> =
            tagged<BatchEnd>(
                "end",
                listOf(
                Variant("done", BatchEnd.Done::class.java, obj(
                        listOf(
                        Field("end", { tag("done") }, optional = false, nullable = false),
                        Field("reply", { BatchReply.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BatchEnd.Done(a[1] as BatchReply) },
                        { v -> arrayOf("done", v.reply) },
                    )),
                Variant("failed", BatchEnd.Failed::class.java, obj(
                        listOf(
                        Field("end", { tag("failed") }, optional = false, nullable = false),
                        Field("failed", { com.ccmonitor.mobile.core.wire.gen.Failed.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BatchEnd.Failed(a[1] as com.ccmonitor.mobile.core.wire.gen.Failed) },
                        { v -> arrayOf("failed", v.failed) },
                    )),
                Variant("dropped", BatchEnd.Dropped::class.java, obj(
                        listOf(
                        Field("end", { tag("dropped") }, optional = false, nullable = false),
                        ),
                        { BatchEnd.Dropped },
                        { arrayOf("dropped") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchJob(
    val machine: String,
    val order: BatchOrder,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchJob> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("order", { BatchOrder.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> BatchJob(a[0] as String, a[1] as BatchOrder) },
            { v -> arrayOf(v.machine, v.order) },
        )
    }
}

sealed interface BatchOrder {
    /** 判别格（`cmd`）那个词。 */
    val cmd: String

    @Suppress("UNCHECKED_CAST")
    data class FilesCopy(
        val args: FilesCopyReq,
    ) : BatchOrder, Ordered {
        override val cmd: String get() = "files-copy"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class FilesDelete(
        val args: FilesDeleteReq,
    ) : BatchOrder, Ordered {
        override val cmd: String get() = "files-delete"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class FilesChmod(
        val args: FilesChmodReq,
    ) : BatchOrder, Ordered {
        override val cmd: String get() = "files-chmod"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class TransferCopy(
        val args: TransferCopyReq,
    ) : BatchOrder, Ordered {
        override val cmd: String get() = "transfer-copy"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<BatchOrder> =
            tagged<BatchOrder>(
                "cmd",
                listOf(
                Variant("files-copy", BatchOrder.FilesCopy::class.java, obj(
                        listOf(
                        Field("cmd", { tag("files-copy") }, optional = false, nullable = false),
                        Field("args", { FilesCopyReq.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BatchOrder.FilesCopy(a[1] as FilesCopyReq) },
                        { v -> arrayOf("files-copy", v.args) },
                    )),
                Variant("files-delete", BatchOrder.FilesDelete::class.java, obj(
                        listOf(
                        Field("cmd", { tag("files-delete") }, optional = false, nullable = false),
                        Field("args", { FilesDeleteReq.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BatchOrder.FilesDelete(a[1] as FilesDeleteReq) },
                        { v -> arrayOf("files-delete", v.args) },
                    )),
                Variant("files-chmod", BatchOrder.FilesChmod::class.java, obj(
                        listOf(
                        Field("cmd", { tag("files-chmod") }, optional = false, nullable = false),
                        Field("args", { FilesChmodReq.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BatchOrder.FilesChmod(a[1] as FilesChmodReq) },
                        { v -> arrayOf("files-chmod", v.args) },
                    )),
                Variant("transfer-copy", BatchOrder.TransferCopy::class.java, obj(
                        listOf(
                        Field("cmd", { tag("transfer-copy") }, optional = false, nullable = false),
                        Field("args", { TransferCopyReq.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> BatchOrder.TransferCopy(a[1] as TransferCopyReq) },
                        { v -> arrayOf("transfer-copy", v.args) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchOutcome(
    val key: String,
    val state: ItemState,
    val path: WirePath? = null,
    val newName: WirePath? = null,
    val bytes: Long? = null,
    val files: Long? = null,
    val dirs: Long? = null,
    val removed: Long? = null,
    val before: Int? = null,
    val code: String? = null,
    val reason: String? = null,
    val detail: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchOutcome> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("state", { ItemState.ADAPTER }, optional = false, nullable = false),
            Field("path", { opt(WirePath.ADAPTER) }, optional = true, nullable = true),
            Field("new_name", { opt(WirePath.ADAPTER) }, optional = true, nullable = true),
            Field("bytes", { opt(U64) }, optional = true, nullable = true),
            Field("files", { opt(U64) }, optional = true, nullable = true),
            Field("dirs", { opt(U64) }, optional = true, nullable = true),
            Field("removed", { opt(U64) }, optional = true, nullable = true),
            Field("before", { opt(Int32) }, optional = true, nullable = true),
            Field("code", { opt(Str) }, optional = true, nullable = true),
            Field("reason", { opt(Str) }, optional = true, nullable = true),
            Field("detail", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> BatchOutcome(a[0] as String, a[1] as ItemState, a[2] as WirePath?, a[3] as WirePath?, a[4] as Long?, a[5] as Long?, a[6] as Long?, a[7] as Long?, a[8] as Int?, a[9] as String?, a[10] as String?, a[11] as String?) },
            { v -> arrayOf(v.key, v.state, v.path, v.newName, v.bytes, v.files, v.dirs, v.removed, v.before, v.code, v.reason, v.detail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchReply(
    val outcomes: List<BatchOutcome>,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchReply> = obj(
            listOf(
            Field("outcomes", { arr(BatchOutcome.ADAPTER) }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> BatchReply(a[0] as List<BatchOutcome>, a[1] as String) },
            { v -> arrayOf(v.outcomes, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchRun(
    val end: BatchEnd,
    val title: String,
    val said: String,
    val lines: List<String>,
    val copy: String? = null,
    val retry: BatchJob? = null,
    val undo: List<BatchJob>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchRun> = obj(
            listOf(
            Field("end", { BatchEnd.ADAPTER }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("lines", { arr(Str) }, optional = false, nullable = false),
            Field("copy", { opt(Str) }, optional = true, nullable = true),
            Field("retry", { opt(BatchJob.ADAPTER) }, optional = true, nullable = true),
            Field("undo", { arr(BatchJob.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> BatchRun(a[0] as BatchEnd, a[1] as String, a[2] as String, a[3] as List<String>, a[4] as String?, a[5] as BatchJob?, a[6] as List<BatchJob>) },
            { v -> arrayOf(v.end, v.title, v.said, v.lines, v.copy, v.retry, v.undo) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Bookmarks(
    val dirs: List<String>,
    val here: Map<String, Long>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Bookmarks> = obj(
            listOf(
            Field("dirs", { arr(Str) }, optional = false, nullable = false),
            Field("here", { opt(dict(Lng)) }, optional = true, nullable = true),
            ),
            { a -> Bookmarks(a[0] as List<String>, a[1] as Map<String, Long>?) },
            { v -> arrayOf(v.dirs, v.here) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BookmarksEditReq(
    val op: BookmarksEditReqOp,
    val dirs: List<String>,
    val at: List<String>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BookmarksEditReq> = obj(
            listOf(
            Field("op", { BookmarksEditReqOp.ADAPTER }, optional = false, nullable = false),
            Field("dirs", { arr(Str) }, optional = false, nullable = false),
            Field("at", { opt(arr(Str)) }, optional = true, nullable = true),
            ),
            { a -> BookmarksEditReq(a[0] as BookmarksEditReqOp, a[1] as List<String>, a[2] as List<String>?) },
            { v -> arrayOf(v.op, v.dirs, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BookmarksReadReq(
    val at: List<String>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BookmarksReadReq> = obj(
            listOf(
            Field("at", { opt(arr(Str)) }, optional = true, nullable = true),
            ),
            { a -> BookmarksReadReq(a[0] as List<String>?) },
            { v -> arrayOf(v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BrowseReply(
    val added: Long,
    val removed: Long,
    val rejected: Long,
    val browseWatchCap: Long,
    val watching: Long,
    val watchFailed: Long,
    val watchError: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BrowseReply> = obj(
            listOf(
            Field("added", { U64 }, optional = false, nullable = false),
            Field("removed", { U64 }, optional = false, nullable = false),
            Field("rejected", { U64 }, optional = false, nullable = false),
            Field("browse_watch_cap", { U64 }, optional = false, nullable = false),
            Field("watching", { U64 }, optional = false, nullable = false),
            Field("watch_failed", { U64 }, optional = false, nullable = false),
            Field("watch_error", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> BrowseReply(a[0] as Long, a[1] as Long, a[2] as Long, a[3] as Long, a[4] as Long, a[5] as Long, a[6] as String?) },
            { v -> arrayOf(v.added, v.removed, v.rejected, v.browseWatchCap, v.watching, v.watchFailed, v.watchError) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BrowseReq(
    val dirs: List<WirePath>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BrowseReq> = obj(
            listOf(
            Field("dirs", { arr(WirePath.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> BrowseReq(a[0] as List<WirePath>) },
            { v -> arrayOf(v.dirs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CaseReply(
    val folds: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CaseReply> = obj(
            listOf(
            Field("folds", { Bool }, optional = false, nullable = false),
            ),
            { a -> CaseReply(a[0] as Boolean) },
            { v -> arrayOf(v.folds) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CaseReq(
    val path: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CaseReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> CaseReq(a[0] as WirePath) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChmodAsk(
    val title: String,
    val line: String,
    val prefill: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChmodAsk> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            Field("prefill", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ChmodAsk(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.title, v.line, v.prefill) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChmodItem(
    val rel: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChmodItem> = obj(
            listOf(
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ChmodItem(a[0] as WirePath) },
            { v -> arrayOf(v.rel) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Conflict(
    val key: String,
    val name: WirePath,
    val kind: FileKind,
    val size: Long? = null,
    val sizeText: String? = null,
    val mtimeText: String? = null,
    val there: FileKind,
    val thereSizeText: String? = null,
    val thereMtimeText: String? = null,
    val answers: List<Decide>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Conflict> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("kind", { FileKind.ADAPTER }, optional = false, nullable = false),
            Field("size", { opt(U64) }, optional = true, nullable = true),
            Field("size_text", { opt(Str) }, optional = true, nullable = true),
            Field("mtime_text", { opt(Str) }, optional = true, nullable = true),
            Field("there", { FileKind.ADAPTER }, optional = false, nullable = false),
            Field("there_size_text", { opt(Str) }, optional = true, nullable = true),
            Field("there_mtime_text", { opt(Str) }, optional = true, nullable = true),
            Field("answers", { arr(Decide.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Conflict(a[0] as String, a[1] as WirePath, a[2] as FileKind, a[3] as Long?, a[4] as String?, a[5] as String?, a[6] as FileKind, a[7] as String?, a[8] as String?, a[9] as List<Decide>) },
            { v -> arrayOf(v.key, v.name, v.kind, v.size, v.sizeText, v.mtimeText, v.there, v.thereSizeText, v.thereMtimeText, v.answers) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Conflicts(
    val conflicts: List<Conflict>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Conflicts> = obj(
            listOf(
            Field("conflicts", { arr(Conflict.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Conflicts(a[0] as List<Conflict>) },
            { v -> arrayOf(v.conflicts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CopyFrom(
    val path: WirePath,
    val name: WirePath? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CopyFrom> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("name", { opt(WirePath.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> CopyFrom(a[0] as WirePath, a[1] as WirePath?) },
            { v -> arrayOf(v.path, v.name) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CopyItem(
    val from: WirePath,
    val to: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CopyItem> = obj(
            listOf(
            Field("from", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("to", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> CopyItem(a[0] as WirePath, a[1] as WirePath) },
            { v -> arrayOf(v.from, v.to) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Crumb(
    val name: WirePath,
    val path: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Crumb> = obj(
            listOf(
            Field("name", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Crumb(a[0] as WirePath, a[1] as WirePath) },
            { v -> arrayOf(v.name, v.path) },
        )
    }
}

enum class Cut(val wire: String) {
    MACHINE("machine"),
    MONITOR("monitor"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Cut> = enumOf(entries) { it.wire }
    }
}

enum class Decide(val wire: String) {
    OVERWRITE("overwrite"),
    SKIP("skip"),
    KEEP_BOTH("keep_both"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Decide> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class DeleteItem(
    val rel: WirePath,
    val recursive: Boolean? = null,
    val expect: Raw? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DeleteItem> = obj(
            listOf(
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("recursive", { opt(Bool) }, optional = true, nullable = true),
            Field("expect", { opt(RawJson) }, optional = true, nullable = true),
            ),
            { a -> DeleteItem(a[0] as WirePath, a[1] as Boolean?, a[2] as Raw?) },
            { v -> arrayOf(v.rel, v.recursive, v.expect) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DeskEntry(
    val item: Raw,
    val text: String,
    val why: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DeskEntry> = obj(
            listOf(
            Field("item", { RawJson }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> DeskEntry(a[0] as Raw, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.item, v.text, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DeskMenu(
    val groups: List<List<DeskEntry>>,
    val acts: List<ActState>,
    val chmod: ChmodAsk? = null,
    val copyAs: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DeskMenu> = obj(
            listOf(
            Field("groups", { arr(arr(DeskEntry.ADAPTER)) }, optional = false, nullable = false),
            Field("acts", { arr(ActState.ADAPTER) }, optional = false, nullable = false),
            Field("chmod", { opt(ChmodAsk.ADAPTER) }, optional = true, nullable = true),
            Field("copy_as", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> DeskMenu(a[0] as List<List<DeskEntry>>, a[1] as List<ActState>, a[2] as ChmodAsk?, a[3] as String?) },
            { v -> arrayOf(v.groups, v.acts, v.chmod, v.copyAs) },
        )
    }
}

enum class FileKind(val wire: String) {
    DIR("dir"),
    FILE("file"),
    SYMLINK("symlink"),
    OTHER("other"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FileKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesArchiveSessionReq(
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesArchiveSessionReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> FilesArchiveSessionReq(a[0] as String) },
            { v -> arrayOf(v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesBatchAnswerReply(
    val taken: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesBatchAnswerReply> = obj(
            listOf(
            Field("taken", { Bool }, optional = false, nullable = false),
            ),
            { a -> FilesBatchAnswerReply(a[0] as Boolean) },
            { v -> arrayOf(v.taken) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesBatchAnswerReq(
    val ticket: String,
    val answer: Decide? = null,
    val picks: Map<String, Decide>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesBatchAnswerReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("answer", { opt(Decide.ADAPTER) }, optional = true, nullable = true),
            Field("picks", { opt(dict(Decide.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> FilesBatchAnswerReq(a[0] as String, a[1] as Decide?, a[2] as Map<String, Decide>?) },
            { v -> arrayOf(v.ticket, v.answer, v.picks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesBatchRunReq(
    val ticket: String,
    val job: BatchJob,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesBatchRunReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("job", { BatchJob.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FilesBatchRunReq(a[0] as String, a[1] as BatchJob) },
            { v -> arrayOf(v.ticket, v.job) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesBatchStopReply(
    val stopping: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesBatchStopReply> = obj(
            listOf(
            Field("stopping", { Bool }, optional = false, nullable = false),
            ),
            { a -> FilesBatchStopReply(a[0] as Boolean) },
            { v -> arrayOf(v.stopping) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesBatchStopReq(
    val ticket: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesBatchStopReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            ),
            { a -> FilesBatchStopReq(a[0] as String) },
            { v -> arrayOf(v.ticket) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesChmodReq(
    val root: WirePath,
    val items: List<ChmodItem>,
    val mode: String,
    val ticket: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesChmodReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("items", { arr(ChmodItem.ADAPTER) }, optional = false, nullable = false),
            Field("mode", { Str }, optional = false, nullable = false),
            Field("ticket", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> FilesChmodReq(a[0] as WirePath, a[1] as List<ChmodItem>, a[2] as String, a[3] as String?) },
            { v -> arrayOf(v.root, v.items, v.mode, v.ticket) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesCommitTextReq(
    val root: WirePath,
    val rel: WirePath,
    val key: String,
    val chunks: Long,
    val bytes: Long,
    val expect: Sha256Expect,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesCommitTextReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            Field("chunks", { U64 }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("expect", { Sha256Expect.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FilesCommitTextReq(a[0] as WirePath, a[1] as WirePath, a[2] as String, a[3] as Long, a[4] as Long, a[5] as Sha256Expect) },
            { v -> arrayOf(v.root, v.rel, v.key, v.chunks, v.bytes, v.expect) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesCommitUploadReq(
    val root: WirePath,
    val rel: WirePath,
    val key: String,
    val onExists: OnExists? = null,
    val expect: Sha256Expect,
    val chunks: Long? = null,
    val bytes: Long? = null,
    val single: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesCommitUploadReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            Field("on_exists", { opt(OnExists.ADAPTER) }, optional = true, nullable = true),
            Field("expect", { Sha256Expect.ADAPTER }, optional = false, nullable = false),
            Field("chunks", { opt(U64) }, optional = true, nullable = true),
            Field("bytes", { opt(U64) }, optional = true, nullable = true),
            Field("single", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FilesCommitUploadReq(a[0] as WirePath, a[1] as WirePath, a[2] as String, a[3] as OnExists?, a[4] as Sha256Expect, a[5] as Long?, a[6] as Long?, a[7] as Boolean?) },
            { v -> arrayOf(v.root, v.rel, v.key, v.onExists, v.expect, v.chunks, v.bytes, v.single) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesCopyReq(
    val root: WirePath,
    val items: List<CopyItem>,
    val onExists: OnExists? = null,
    val decide: Map<String, Decide>? = null,
    val ticket: String? = null,
    val single: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesCopyReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("items", { arr(CopyItem.ADAPTER) }, optional = false, nullable = false),
            Field("on_exists", { opt(OnExists.ADAPTER) }, optional = true, nullable = true),
            Field("decide", { opt(dict(Decide.ADAPTER)) }, optional = true, nullable = true),
            Field("ticket", { opt(Str) }, optional = true, nullable = true),
            Field("single", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FilesCopyReq(a[0] as WirePath, a[1] as List<CopyItem>, a[2] as OnExists?, a[3] as Map<String, Decide>?, a[4] as String?, a[5] as Boolean?) },
            { v -> arrayOf(v.root, v.items, v.onExists, v.decide, v.ticket, v.single) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesCreateReq(
    val root: WirePath,
    val rel: WirePath,
    val content: WirePath? = null,
    val single: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesCreateReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("content", { opt(WirePath.ADAPTER) }, optional = true, nullable = true),
            Field("single", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FilesCreateReq(a[0] as WirePath, a[1] as WirePath, a[2] as WirePath?, a[3] as Boolean?) },
            { v -> arrayOf(v.root, v.rel, v.content, v.single) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesDeleteReq(
    val root: WirePath,
    val items: List<DeleteItem>,
    val ticket: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesDeleteReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("items", { arr(DeleteItem.ADAPTER) }, optional = false, nullable = false),
            Field("ticket", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> FilesDeleteReq(a[0] as WirePath, a[1] as List<DeleteItem>, a[2] as String?) },
            { v -> arrayOf(v.root, v.items, v.ticket) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesDeleteSessionReq(
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesDeleteSessionReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> FilesDeleteSessionReq(a[0] as String) },
            { v -> arrayOf(v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesExtractReq(
    val root: WirePath,
    val rel: WirePath,
    val fresh: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesExtractReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("fresh", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FilesExtractReq(a[0] as WirePath, a[1] as WirePath, a[2] as Boolean?) },
            { v -> arrayOf(v.root, v.rel, v.fresh) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesFindHit(
    val path: WirePath,
    val kind: FileKind,
    val `class`: FileClass,
    val location: WirePath,
    val size: Long?,
    val sizeText: String? = null,
    val mtimeSecs: Long?,
    val mtimeText: String?,
    val marks: List<FilesFindHitMarks>,
    val hidden: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesFindHit> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("kind", { FileKind.ADAPTER }, optional = false, nullable = false),
            Field("class", { FileClass.ADAPTER }, optional = false, nullable = false),
            Field("location", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("size", { opt(U64) }, optional = false, nullable = true),
            Field("size_text", { opt(Str) }, optional = true, nullable = true),
            Field("mtime_secs", { opt(U64) }, optional = false, nullable = true),
            Field("mtime_text", { opt(Str) }, optional = false, nullable = true),
            Field("marks", { arr(FilesFindHitMarks.ADAPTER) }, optional = false, nullable = false),
            Field("hidden", { Bool }, optional = false, nullable = false),
            ),
            { a -> FilesFindHit(a[0] as WirePath, a[1] as FileKind, a[2] as FileClass, a[3] as WirePath, a[4] as Long?, a[5] as String?, a[6] as Long?, a[7] as String?, a[8] as List<FilesFindHitMarks>, a[9] as Boolean) },
            { v -> arrayOf(v.path, v.kind, v.`class`, v.location, v.size, v.sizeText, v.mtimeSecs, v.mtimeText, v.marks, v.hidden) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesMenuReq(
    val picked: List<LsEntry>,
    val here: Here,
    val plan: String?,
    val modes: List<Long?>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesMenuReq> = obj(
            listOf(
            Field("picked", { arr(LsEntry.ADAPTER) }, optional = false, nullable = false),
            Field("here", { Here.ADAPTER }, optional = false, nullable = false),
            Field("plan", { opt(Str) }, optional = false, nullable = true),
            Field("modes", { opt(arr(opt(Lng))) }, optional = true, nullable = true),
            ),
            { a -> FilesMenuReq(a[0] as List<LsEntry>, a[1] as Here, a[2] as String?, a[3] as List<Long?>?) },
            { v -> arrayOf(v.picked, v.here, v.plan, v.modes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesMkdirReq(
    val root: WirePath,
    val rel: WirePath,
    val single: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesMkdirReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("single", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FilesMkdirReq(a[0] as WirePath, a[1] as WirePath, a[2] as Boolean?) },
            { v -> arrayOf(v.root, v.rel, v.single) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesPathBytesReply(
    val path: WirePath,
    val bytes: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesPathBytesReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesPathBytesReply(a[0] as WirePath, a[1] as Long) },
            { v -> arrayOf(v.path, v.bytes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesPathReply(
    val path: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesPathReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FilesPathReply(a[0] as WirePath) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesPullPartReply(
    val seq: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesPullPartReply> = obj(
            listOf(
            Field("seq", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesPullPartReply(a[0] as Long) },
            { v -> arrayOf(v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesPullPartReq(
    val ticket: String,
    val seq: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesPullPartReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesPullPartReq(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.ticket, v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesPullReply(
    val bytes: Long,
    val parts: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesPullReply> = obj(
            listOf(
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("parts", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesPullReply(a[0] as Long, a[1] as Long) },
            { v -> arrayOf(v.bytes, v.parts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesPullReq(
    val ticket: String,
    val machine: String,
    val path: WirePath,
    val cap: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesPullReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("machine", { Str }, optional = false, nullable = false),
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("cap", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesPullReq(a[0] as String, a[1] as String, a[2] as WirePath, a[3] as Long) },
            { v -> arrayOf(v.ticket, v.machine, v.path, v.cap) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesRenameReq(
    val root: WirePath,
    val from: WirePath,
    val to: WirePath,
    val single: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesRenameReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("from", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("to", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("single", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FilesRenameReq(a[0] as WirePath, a[1] as WirePath, a[2] as WirePath, a[3] as Boolean?) },
            { v -> arrayOf(v.root, v.from, v.to, v.single) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesStageChunkReply(
    val bytes: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesStageChunkReply> = obj(
            listOf(
            Field("bytes", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesStageChunkReply(a[0] as Long) },
            { v -> arrayOf(v.bytes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesStageChunkReq(
    val key: String,
    val seq: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesStageChunkReq> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesStageChunkReq(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.key, v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesTextPartReply(
    val bytes: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesTextPartReply> = obj(
            listOf(
            Field("bytes", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesTextPartReply(a[0] as Long) },
            { v -> arrayOf(v.bytes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesTextPartReq(
    val ticket: String,
    val seq: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesTextPartReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesTextPartReq(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.ticket, v.seq) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesTextSaveReq(
    val ticket: String,
    val machine: String,
    val root: WirePath,
    val rel: WirePath,
    val parts: Long,
    val bytes: Long,
    val expect: Sha256Expect,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesTextSaveReq> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("machine", { Str }, optional = false, nullable = false),
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("parts", { U64 }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("expect", { Sha256Expect.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FilesTextSaveReq(a[0] as String, a[1] as String, a[2] as WirePath, a[3] as WirePath, a[4] as Long, a[5] as Long, a[6] as Sha256Expect) },
            { v -> arrayOf(v.ticket, v.machine, v.root, v.rel, v.parts, v.bytes, v.expect) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesTreeReply(
    val path: WirePath,
    val bytes: Long,
    val sizeText: String,
    val files: Long,
    val dirs: Long,
    val links: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesTreeReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("size_text", { Str }, optional = false, nullable = false),
            Field("files", { U64 }, optional = false, nullable = false),
            Field("dirs", { U64 }, optional = false, nullable = false),
            Field("links", { U64 }, optional = false, nullable = false),
            ),
            { a -> FilesTreeReply(a[0] as WirePath, a[1] as Long, a[2] as String, a[3] as Long, a[4] as Long, a[5] as Long) },
            { v -> arrayOf(v.path, v.bytes, v.sizeText, v.files, v.dirs, v.links) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesUnarchiveSessionReq(
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesUnarchiveSessionReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> FilesUnarchiveSessionReq(a[0] as String) },
            { v -> arrayOf(v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesWriteTextReq(
    val root: WirePath,
    val rel: WirePath,
    val content: WirePath,
    val expect: Sha256Expect,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesWriteTextReq> = obj(
            listOf(
            Field("root", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("content", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("expect", { Sha256Expect.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> FilesWriteTextReq(a[0] as WirePath, a[1] as WirePath, a[2] as WirePath, a[3] as Sha256Expect) },
            { v -> arrayOf(v.root, v.rel, v.content, v.expect) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesWrittenReply(
    val path: WirePath,
    val bytes: Long,
    val sha256: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilesWrittenReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("sha256", { Str }, optional = false, nullable = false),
            ),
            { a -> FilesWrittenReply(a[0] as WirePath, a[1] as Long, a[2] as String) },
            { v -> arrayOf(v.path, v.bytes, v.sha256) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FindReply(
    val hits: List<FilesFindHit>,
    val start: WirePath?,
    val sort: FindSort,
    val desc: Boolean,
    val totalHits: Long,
    val truncated: Boolean,
    val scanned: Long,
    val indexMissing: Boolean,
    val stale: Boolean,
    val indexRoot: WirePath?,
    val outOfIndex: Boolean,
    val coverRoot: WirePath?,
    val seq: Long?,
    val offset: Long,
    val scopeText: String,
    val freshText: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FindReply> = obj(
            listOf(
            Field("hits", { arr(FilesFindHit.ADAPTER) }, optional = false, nullable = false),
            Field("start", { opt(WirePath.ADAPTER) }, optional = false, nullable = true),
            Field("sort", { FindSort.ADAPTER }, optional = false, nullable = false),
            Field("desc", { Bool }, optional = false, nullable = false),
            Field("total_hits", { U64 }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("scanned", { U64 }, optional = false, nullable = false),
            Field("index_missing", { Bool }, optional = false, nullable = false),
            Field("stale", { Bool }, optional = false, nullable = false),
            Field("index_root", { opt(WirePath.ADAPTER) }, optional = false, nullable = true),
            Field("out_of_index", { Bool }, optional = false, nullable = false),
            Field("cover_root", { opt(WirePath.ADAPTER) }, optional = false, nullable = true),
            Field("seq", { opt(U64) }, optional = false, nullable = true),
            Field("offset", { U64 }, optional = false, nullable = false),
            Field("scope_text", { Str }, optional = false, nullable = false),
            Field("fresh_text", { Str }, optional = false, nullable = false),
            ),
            { a -> FindReply(a[0] as List<FilesFindHit>, a[1] as WirePath?, a[2] as FindSort, a[3] as Boolean, a[4] as Long, a[5] as Boolean, a[6] as Long, a[7] as Boolean, a[8] as Boolean, a[9] as WirePath?, a[10] as Boolean, a[11] as WirePath?, a[12] as Long?, a[13] as Long, a[14] as String, a[15] as String) },
            { v -> arrayOf(v.hits, v.start, v.sort, v.desc, v.totalHits, v.truncated, v.scanned, v.indexMissing, v.stale, v.indexRoot, v.outOfIndex, v.coverRoot, v.seq, v.offset, v.scopeText, v.freshText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FindReq(
    val query: String,
    val under: WirePath? = null,
    val scope: FindScope? = null,
    val seq: Long? = null,
    val stream: String? = null,
    val offset: Long? = null,
    val limit: Long? = null,
    val sort: FindSort? = null,
    val desc: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FindReq> = obj(
            listOf(
            Field("query", { Str }, optional = false, nullable = false),
            Field("under", { opt(WirePath.ADAPTER) }, optional = true, nullable = true),
            Field("scope", { opt(FindScope.ADAPTER) }, optional = true, nullable = true),
            Field("seq", { opt(U64) }, optional = true, nullable = true),
            Field("stream", { opt(Str) }, optional = true, nullable = true),
            Field("offset", { opt(U64) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("sort", { opt(FindSort.ADAPTER) }, optional = true, nullable = true),
            Field("desc", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> FindReq(a[0] as String, a[1] as WirePath?, a[2] as FindScope?, a[3] as Long?, a[4] as String?, a[5] as Long?, a[6] as Long?, a[7] as FindSort?, a[8] as Boolean?) },
            { v -> arrayOf(v.query, v.under, v.scope, v.seq, v.stream, v.offset, v.limit, v.sort, v.desc) },
        )
    }
}

enum class FindScope(val wire: String) {
    UNDER("under"),
    MACHINE("machine"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FindScope> = enumOf(entries) { it.wire }
    }
}

enum class FindSort(val wire: String) {
    RELEVANCE("relevance"),
    NAME("name"),
    LOCATION("location"),
    MTIME("mtime"),
    SIZE("size"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FindSort> = enumOf(entries) { it.wire }
    }
}

sealed interface Gate {
    data class Cap(
        val value: Long,
    ) : Gate
    data class No(
        val value: String,
    ) : Gate

    companion object {
        val ADAPTER: JsonAdapter<Gate> =
            external<Gate>(
                listOf(
                Ext("cap", Gate.Cap::class.java, { Lng }, { Gate.Cap(it as Long) }, { (it as Gate.Cap).value }),
                Ext("no", Gate.No::class.java, { Str }, { Gate.No(it as String) }, { (it as Gate.No).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class Gates(
    val preview: PreviewGate,
    val view: Gate? = null,
    val edit: Gate,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Gates> = obj(
            listOf(
            Field("preview", { PreviewGate.ADAPTER }, optional = false, nullable = false),
            Field("view", { opt(Gate.ADAPTER) }, optional = true, nullable = true),
            Field("edit", { Gate.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Gates(a[0] as PreviewGate, a[1] as Gate?, a[2] as Gate) },
            { v -> arrayOf(v.preview, v.view, v.edit) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GrepHit(
    val path: WirePath,
    val rel: WirePath,
    val line: Long,
    val text: WirePath,
    val matches: Long,
    val lines: List<GrepLine>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GrepHit> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("rel", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("line", { U64 }, optional = false, nullable = false),
            Field("text", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("matches", { U64 }, optional = false, nullable = false),
            Field("lines", { arr(GrepLine.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> GrepHit(a[0] as WirePath, a[1] as WirePath, a[2] as Long, a[3] as WirePath, a[4] as Long, a[5] as List<GrepLine>) },
            { v -> arrayOf(v.path, v.rel, v.line, v.text, v.matches, v.lines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GrepLine(
    val line: Long,
    val text: WirePath,
    val marks: List<GrepLineMarks>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GrepLine> = obj(
            listOf(
            Field("line", { U64 }, optional = false, nullable = false),
            Field("text", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("marks", { arr(GrepLineMarks.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> GrepLine(a[0] as Long, a[1] as WirePath, a[2] as List<GrepLineMarks>) },
            { v -> arrayOf(v.line, v.text, v.marks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GrepReply(
    val path: WirePath,
    val hits: List<GrepHit>,
    val files: Long,
    val bytes: Long,
    val links: Long,
    val skippedBinary: Long,
    val skippedLarge: Long,
    val skippedMounts: Long,
    val unreadable: Long,
    val limit: Long,
    val truncated: Boolean,
    val stopped: GrepStopped?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GrepReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("hits", { arr(GrepHit.ADAPTER) }, optional = false, nullable = false),
            Field("files", { U64 }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("links", { U64 }, optional = false, nullable = false),
            Field("skipped_binary", { U64 }, optional = false, nullable = false),
            Field("skipped_large", { U64 }, optional = false, nullable = false),
            Field("skipped_mounts", { U64 }, optional = false, nullable = false),
            Field("unreadable", { U64 }, optional = false, nullable = false),
            Field("limit", { U64 }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("stopped", { opt(GrepStopped.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> GrepReply(a[0] as WirePath, a[1] as List<GrepHit>, a[2] as Long, a[3] as Long, a[4] as Long, a[5] as Long, a[6] as Long, a[7] as Long, a[8] as Long, a[9] as Long, a[10] as Boolean, a[11] as GrepStopped?) },
            { v -> arrayOf(v.path, v.hits, v.files, v.bytes, v.links, v.skippedBinary, v.skippedLarge, v.skippedMounts, v.unreadable, v.limit, v.truncated, v.stopped) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GrepReq(
    val path: WirePath,
    val needle: WirePath,
    val ignoreAsciiCase: Boolean? = null,
    val limit: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GrepReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("needle", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("ignore_ascii_case", { opt(Bool) }, optional = true, nullable = true),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> GrepReq(a[0] as WirePath, a[1] as WirePath, a[2] as Boolean?, a[3] as Long?) },
            { v -> arrayOf(v.path, v.needle, v.ignoreAsciiCase, v.limit) },
        )
    }
}

enum class GrepStopped(val wire: String) {
    HITS("hits"),
    BYTES("bytes"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<GrepStopped> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Here(
    val offline: Cut?,
    val unavailable: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Here> = obj(
            listOf(
            Field("offline", { opt(Cut.ADAPTER) }, optional = false, nullable = true),
            Field("unavailable", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> Here(a[0] as Cut?, a[1] as List<String>) },
            { v -> arrayOf(v.offline, v.unavailable) },
        )
    }
}

data object HomeReq {
    val ADAPTER: JsonAdapter<HomeReq> = obj(emptyList(), { HomeReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class IndexStatusReply(
    val indexMissing: Boolean,
    val entries: Long,
    val residentBytes: Long,
    val unreadableDirs: Long,
    val unreadablePaths: List<WirePath>,
    val truncated: Boolean,
    val skippedMounts: Long,
    val ageSecs: Long,
    val rewalkIntervalSecs: Long,
    val stale: Boolean,
    val browseWatches: Long,
    val browseWatchCap: Long,
    val coldFirstBuildSecs: Long,
    val holeTexts: List<String>,
    val unreadableText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<IndexStatusReply> = obj(
            listOf(
            Field("index_missing", { Bool }, optional = false, nullable = false),
            Field("entries", { U64 }, optional = false, nullable = false),
            Field("resident_bytes", { U64 }, optional = false, nullable = false),
            Field("unreadable_dirs", { U64 }, optional = false, nullable = false),
            Field("unreadable_paths", { arr(WirePath.ADAPTER) }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("skipped_mounts", { U64 }, optional = false, nullable = false),
            Field("age_secs", { U64 }, optional = false, nullable = false),
            Field("rewalk_interval_secs", { U64 }, optional = false, nullable = false),
            Field("stale", { Bool }, optional = false, nullable = false),
            Field("browse_watches", { U64 }, optional = false, nullable = false),
            Field("browse_watch_cap", { U64 }, optional = false, nullable = false),
            Field("cold_first_build_secs", { U64 }, optional = false, nullable = false),
            Field("hole_texts", { arr(Str) }, optional = false, nullable = false),
            Field("unreadable_text", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> IndexStatusReply(a[0] as Boolean, a[1] as Long, a[2] as Long, a[3] as Long, a[4] as List<WirePath>, a[5] as Boolean, a[6] as Long, a[7] as Long, a[8] as Long, a[9] as Boolean, a[10] as Long, a[11] as Long, a[12] as Long, a[13] as List<String>, a[14] as String?) },
            { v -> arrayOf(v.indexMissing, v.entries, v.residentBytes, v.unreadableDirs, v.unreadablePaths, v.truncated, v.skippedMounts, v.ageSecs, v.rewalkIntervalSecs, v.stale, v.browseWatches, v.browseWatchCap, v.coldFirstBuildSecs, v.holeTexts, v.unreadableText) },
        )
    }
}

data object IndexStatusReq {
    val ADAPTER: JsonAdapter<IndexStatusReq> = obj(emptyList(), { IndexStatusReq }, { emptyArray() })
}

enum class ItemState(val wire: String) {
    DONE("done"),
    SKIPPED("skipped"),
    EXISTS("exists"),
    FAILED("failed"),
    CANCELLED("cancelled"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ItemState> = enumOf(entries) { it.wire }
    }
}

enum class LinkTo(val wire: String) {
    DIR("dir"),
    FILE("file"),
    MISSING("missing"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LinkTo> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LsEntry(
    val path: WirePath,
    val name: WirePath,
    val kind: FileKind,
    val size: Long? = null,
    val sizeText: String? = null,
    val mtimeSecs: Long? = null,
    val mtimeText: String? = null,
    val mtimeFull: String? = null,
    val linkDir: Boolean? = null,
    val linkTo: LinkTo? = null,
    val `class`: FileClass,
    val typeText: String,
    val gates: Gates? = null,
    val shown: WirePath,
    val hidden: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LsEntry> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("name", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("kind", { FileKind.ADAPTER }, optional = false, nullable = false),
            Field("size", { opt(U64) }, optional = true, nullable = true),
            Field("size_text", { opt(Str) }, optional = true, nullable = true),
            Field("mtime_secs", { opt(U64) }, optional = true, nullable = true),
            Field("mtime_text", { opt(Str) }, optional = true, nullable = true),
            Field("mtime_full", { opt(Str) }, optional = true, nullable = true),
            Field("link_dir", { opt(Bool) }, optional = true, nullable = true),
            Field("link_to", { opt(LinkTo.ADAPTER) }, optional = true, nullable = true),
            Field("class", { FileClass.ADAPTER }, optional = false, nullable = false),
            Field("type_text", { Str }, optional = false, nullable = false),
            Field("gates", { opt(Gates.ADAPTER) }, optional = true, nullable = true),
            Field("shown", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("hidden", { Bool }, optional = false, nullable = false),
            ),
            { a -> LsEntry(a[0] as WirePath, a[1] as WirePath, a[2] as FileKind, a[3] as Long?, a[4] as String?, a[5] as Long?, a[6] as String?, a[7] as String?, a[8] as Boolean?, a[9] as LinkTo?, a[10] as FileClass, a[11] as String, a[12] as Gates?, a[13] as WirePath, a[14] as Boolean) },
            { v -> arrayOf(v.path, v.name, v.kind, v.size, v.sizeText, v.mtimeSecs, v.mtimeText, v.mtimeFull, v.linkDir, v.linkTo, v.`class`, v.typeText, v.gates, v.shown, v.hidden) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LsHead(
    val shown: WirePath,
    val up: WirePath?,
    val crumbs: List<Crumb>,
    val truncated: Boolean,
    val total: Long,
    val unreadable: Long,
    val atHome: Boolean,
    val by: LsSortBy,
    val descending: Boolean,
    val next: String? = null,
    val exact: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LsHead> = obj(
            listOf(
            Field("shown", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("up", { opt(WirePath.ADAPTER) }, optional = false, nullable = true),
            Field("crumbs", { arr(Crumb.ADAPTER) }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("total", { U64 }, optional = false, nullable = false),
            Field("unreadable", { U64 }, optional = false, nullable = false),
            Field("at_home", { Bool }, optional = false, nullable = false),
            Field("by", { LsSortBy.ADAPTER }, optional = false, nullable = false),
            Field("descending", { Bool }, optional = false, nullable = false),
            Field("next", { opt(Str) }, optional = true, nullable = true),
            Field("exact", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> LsHead(a[0] as WirePath, a[1] as WirePath?, a[2] as List<Crumb>, a[3] as Boolean, a[4] as Long, a[5] as Long, a[6] as Boolean, a[7] as LsSortBy, a[8] as Boolean, a[9] as String?, a[10] as Boolean?) },
            { v -> arrayOf(v.shown, v.up, v.crumbs, v.truncated, v.total, v.unreadable, v.atHome, v.by, v.descending, v.next, v.exact) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LsReq(
    val path: WirePath,
    val limit: Long? = null,
    val dirsOnly: Boolean? = null,
    val sort: LsSort? = null,
    val held: String? = null,
    val range: SyncRange? = null,
    val after: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LsReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("limit", { opt(U64) }, optional = true, nullable = true),
            Field("dirs_only", { opt(Bool) }, optional = true, nullable = true),
            Field("sort", { opt(LsSort.ADAPTER) }, optional = true, nullable = true),
            Field("held", { opt(Str) }, optional = true, nullable = true),
            Field("range", { opt(SyncRange.ADAPTER) }, optional = true, nullable = true),
            Field("after", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> LsReq(a[0] as WirePath, a[1] as Long?, a[2] as Boolean?, a[3] as LsSort?, a[4] as String?, a[5] as SyncRange?, a[6] as String?) },
            { v -> arrayOf(v.path, v.limit, v.dirsOnly, v.sort, v.held, v.range, v.after) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LsSort(
    val by: LsSortBy,
    val reverse: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LsSort> = obj(
            listOf(
            Field("by", { LsSortBy.ADAPTER }, optional = false, nullable = false),
            Field("reverse", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> LsSort(a[0] as LsSortBy, a[1] as Boolean?) },
            { v -> arrayOf(v.by, v.reverse) },
        )
    }
}

enum class LsSortBy(val wire: String) {
    NAME("name"),
    SIZE("size"),
    MTIME("mtime"),
    TYPE("type"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LsSortBy> = enumOf(entries) { it.wire }
    }
}

enum class OnExists(val wire: String) {
    ASK("ask"),
    OVERWRITE("overwrite"),
    SKIP("skip"),
    KEEP_BOTH("keep_both"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OnExists> = enumOf(entries) { it.wire }
    }
}

sealed interface PreviewGate {
    data class Text(
        val value: TextPreview,
    ) : PreviewGate
    data class Image(
        val value: Long,
    ) : PreviewGate
    data class No(
        val value: String,
    ) : PreviewGate

    companion object {
        val ADAPTER: JsonAdapter<PreviewGate> =
            external<PreviewGate>(
                listOf(
                Ext("text", PreviewGate.Text::class.java, { TextPreview.ADAPTER }, { PreviewGate.Text(it as TextPreview) }, { (it as PreviewGate.Text).value }),
                Ext("image", PreviewGate.Image::class.java, { Lng }, { PreviewGate.Image(it as Long) }, { (it as PreviewGate.Image).value }),
                Ext("no", PreviewGate.No::class.java, { Str }, { PreviewGate.No(it as String) }, { (it as PreviewGate.No).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ReadChunkReply(
    val path: WirePath,
    val offset: Long,
    val size: Long,
    val eof: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReadChunkReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("offset", { U64 }, optional = false, nullable = false),
            Field("size", { U64 }, optional = false, nullable = false),
            Field("eof", { Bool }, optional = false, nullable = false),
            ),
            { a -> ReadChunkReply(a[0] as WirePath, a[1] as Long, a[2] as Long, a[3] as Boolean) },
            { v -> arrayOf(v.path, v.offset, v.size, v.eof) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ReadChunkReq(
    val path: WirePath,
    val offset: Long,
    val len: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReadChunkReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("offset", { U64 }, optional = false, nullable = false),
            Field("len", { U64 }, optional = false, nullable = false),
            ),
            { a -> ReadChunkReq(a[0] as WirePath, a[1] as Long, a[2] as Long) },
            { v -> arrayOf(v.path, v.offset, v.len) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ReadTextReply(
    val path: WirePath,
    val text: String,
    val bytes: Long,
    val sha256: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReadTextReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("sha256", { Str }, optional = false, nullable = false),
            ),
            { a -> ReadTextReply(a[0] as WirePath, a[1] as String, a[2] as Long, a[3] as String) },
            { v -> arrayOf(v.path, v.text, v.bytes, v.sha256) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ReadTextReq(
    val path: WirePath,
    val maxBytes: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReadTextReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("max_bytes", { U64 }, optional = false, nullable = false),
            ),
            { a -> ReadTextReq(a[0] as WirePath, a[1] as Long) },
            { v -> arrayOf(v.path, v.maxBytes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RebuildReply(
    val path: WirePath,
    val entries: Long,
    val residentBytes: Long,
    val unreadableDirs: Long,
    val unreadablePaths: List<WirePath>,
    val truncated: Boolean,
    val skippedMounts: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RebuildReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("entries", { U64 }, optional = false, nullable = false),
            Field("resident_bytes", { U64 }, optional = false, nullable = false),
            Field("unreadable_dirs", { U64 }, optional = false, nullable = false),
            Field("unreadable_paths", { arr(WirePath.ADAPTER) }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("skipped_mounts", { U64 }, optional = false, nullable = false),
            ),
            { a -> RebuildReply(a[0] as WirePath, a[1] as Long, a[2] as Long, a[3] as Long, a[4] as List<WirePath>, a[5] as Boolean, a[6] as Long) },
            { v -> arrayOf(v.path, v.entries, v.residentBytes, v.unreadableDirs, v.unreadablePaths, v.truncated, v.skippedMounts) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RebuildReq(
    val path: WirePath? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RebuildReq> = obj(
            listOf(
            Field("path", { opt(WirePath.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> RebuildReq(a[0] as WirePath?) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAttachmentCheckReply(
    val items: List<AttachVerdict>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAttachmentCheckReply> = obj(
            listOf(
            Field("items", { arr(AttachVerdict.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SessionAttachmentCheckReply(a[0] as List<AttachVerdict>) },
            { v -> arrayOf(v.items) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAttachmentCheckReq(
    val sid: String,
    val items: List<AttachItem>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAttachmentCheckReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("items", { arr(AttachItem.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SessionAttachmentCheckReq(a[0] as String, a[1] as List<AttachItem>) },
            { v -> arrayOf(v.sid, v.items) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAttachmentCommitReply(
    val id: String,
    val name: String,
    val path: String,
    val rel: String,
    val bytes: Long,
    val sha256: String,
    val `class`: FileClass,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAttachmentCommitReply> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("rel", { Str }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("sha256", { Str }, optional = false, nullable = false),
            Field("class", { FileClass.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SessionAttachmentCommitReply(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as Long, a[5] as String, a[6] as FileClass) },
            { v -> arrayOf(v.id, v.name, v.path, v.rel, v.bytes, v.sha256, v.`class`) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAttachmentCommitReq(
    val sid: String,
    val key: String,
    val name: String,
    val bytes: Long,
    val chunks: Long? = null,
    val expect: Sha256Expect,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAttachmentCommitReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("chunks", { opt(U64) }, optional = true, nullable = true),
            Field("expect", { Sha256Expect.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SessionAttachmentCommitReq(a[0] as String, a[1] as String, a[2] as String, a[3] as Long, a[4] as Long?, a[5] as Sha256Expect) },
            { v -> arrayOf(v.sid, v.key, v.name, v.bytes, v.chunks, v.expect) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAttachmentDropReply(
    val removed: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAttachmentDropReply> = obj(
            listOf(
            Field("removed", { Bool }, optional = false, nullable = false),
            ),
            { a -> SessionAttachmentDropReply(a[0] as Boolean) },
            { v -> arrayOf(v.removed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAttachmentDropReq(
    val sid: String,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAttachmentDropReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionAttachmentDropReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.sid, v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Sha256Expect(
    val sha256: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Sha256Expect> = obj(
            listOf(
            Field("sha256", { Str }, optional = false, nullable = false),
            ),
            { a -> Sha256Expect(a[0] as String) },
            { v -> arrayOf(v.sha256) },
        )
    }
}

typealias Sha256Hex = String

@Suppress("UNCHECKED_CAST")
data class SizeReply(
    val path: WirePath,
    val bytes: Long,
    val sizeText: String,
    val files: Long,
    val dirs: Long,
    val links: Long,
    val other: Long,
    val skippedMounts: Long,
    val unreadableDirs: Long,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SizeReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("size_text", { Str }, optional = false, nullable = false),
            Field("files", { U64 }, optional = false, nullable = false),
            Field("dirs", { U64 }, optional = false, nullable = false),
            Field("links", { U64 }, optional = false, nullable = false),
            Field("other", { U64 }, optional = false, nullable = false),
            Field("skipped_mounts", { U64 }, optional = false, nullable = false),
            Field("unreadable_dirs", { U64 }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> SizeReply(a[0] as WirePath, a[1] as Long, a[2] as String, a[3] as Long, a[4] as Long, a[5] as Long, a[6] as Long, a[7] as Long, a[8] as Long, a[9] as String) },
            { v -> arrayOf(v.path, v.bytes, v.sizeText, v.files, v.dirs, v.links, v.other, v.skippedMounts, v.unreadableDirs, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SizeReq(
    val path: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SizeReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SizeReq(a[0] as WirePath) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class StatReply(
    val path: WirePath,
    val up: WirePath?,
    val kind: FileKind,
    val size: Long,
    val sizeText: String,
    val readonly: Boolean,
    val mode: Int? = null,
    val mtimeSecs: Long? = null,
    val mtimeText: String? = null,
    val mtimeFull: String? = null,
    val owner: String?,
    val linkTarget: WirePath?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StatReply> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("up", { opt(WirePath.ADAPTER) }, optional = false, nullable = true),
            Field("kind", { FileKind.ADAPTER }, optional = false, nullable = false),
            Field("size", { U64 }, optional = false, nullable = false),
            Field("size_text", { Str }, optional = false, nullable = false),
            Field("readonly", { Bool }, optional = false, nullable = false),
            Field("mode", { opt(Int32) }, optional = true, nullable = true),
            Field("mtime_secs", { opt(U64) }, optional = true, nullable = true),
            Field("mtime_text", { opt(Str) }, optional = true, nullable = true),
            Field("mtime_full", { opt(Str) }, optional = true, nullable = true),
            Field("owner", { opt(Str) }, optional = false, nullable = true),
            Field("link_target", { opt(WirePath.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> StatReply(a[0] as WirePath, a[1] as WirePath?, a[2] as FileKind, a[3] as Long, a[4] as String, a[5] as Boolean, a[6] as Int?, a[7] as Long?, a[8] as String?, a[9] as String?, a[10] as String?, a[11] as WirePath?) },
            { v -> arrayOf(v.path, v.up, v.kind, v.size, v.sizeText, v.readonly, v.mode, v.mtimeSecs, v.mtimeText, v.mtimeFull, v.owner, v.linkTarget) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class StatReq(
    val path: WirePath,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StatReq> = obj(
            listOf(
            Field("path", { WirePath.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> StatReq(a[0] as WirePath) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TextPreview(
    val cap: Long,
    val lang: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TextPreview> = obj(
            listOf(
            Field("cap", { U64 }, optional = false, nullable = false),
            Field("lang", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TextPreview(a[0] as Long, a[1] as String?) },
            { v -> arrayOf(v.cap, v.lang) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TransferCopyReq(
    val from: String,
    val to: String,
    val items: List<CopyFrom>,
    val toDir: WirePath,
    val onExists: OnExists? = null,
    val decide: Map<String, Decide>? = null,
    val ticket: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TransferCopyReq> = obj(
            listOf(
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("items", { arr(CopyFrom.ADAPTER) }, optional = false, nullable = false),
            Field("to_dir", { WirePath.ADAPTER }, optional = false, nullable = false),
            Field("on_exists", { opt(OnExists.ADAPTER) }, optional = true, nullable = true),
            Field("decide", { opt(dict(Decide.ADAPTER)) }, optional = true, nullable = true),
            Field("ticket", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> TransferCopyReq(a[0] as String, a[1] as String, a[2] as List<CopyFrom>, a[3] as WirePath, a[4] as OnExists?, a[5] as Map<String, Decide>?, a[6] as String?) },
            { v -> arrayOf(v.from, v.to, v.items, v.toDir, v.onExists, v.decide, v.ticket) },
        )
    }
}

sealed interface WirePath {
    data class Text(
        val value: String,
    ) : WirePath
    data class Obj(
        val value: WirePathObjValue,
    ) : WirePath

    companion object {
        val ADAPTER: JsonAdapter<WirePath> =
            byToken<WirePath>(
                listOf(
                Tok(JsonReader.Token.STRING, WirePath.Text::class.java, { Str }, { WirePath.Text(it as String) }, { (it as WirePath.Text).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, WirePath.Obj::class.java, { WirePathObjValue.ADAPTER }, { WirePath.Obj(it as WirePathObjValue) }, { (it as WirePath.Obj).value }),
                ),
            )
    }
}
