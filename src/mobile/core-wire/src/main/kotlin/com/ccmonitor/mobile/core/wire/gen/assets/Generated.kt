// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedAssetsKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

@Suppress("UNCHECKED_CAST")
data class AssetsCatalogMergeReq(
    val catalog: CatalogIn,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AssetsCatalogMergeReq> = obj(
            listOf(
            Field("catalog", { CatalogIn.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> AssetsCatalogMergeReq(a[0] as CatalogIn) },
            { v -> arrayOf(v.catalog) },
        )
    }
}

data object AssetsCatalogReq {
    val ADAPTER: JsonAdapter<AssetsCatalogReq> = obj(emptyList(), { AssetsCatalogReq }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class AssetsSyncReq(
    val origin: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AssetsSyncReq> = obj(
            listOf(
            Field("origin", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AssetsSyncReq(a[0] as String?) },
            { v -> arrayOf(v.origin) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AssetsSyncRow(
    val origin: String,
    val peer: String?,
    val changed: Boolean,
    val pushed: Long,
    val error: String?,
    val unsure: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AssetsSyncRow> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("peer", { opt(Str) }, optional = false, nullable = true),
            Field("changed", { Bool }, optional = false, nullable = false),
            Field("pushed", { Lng }, optional = false, nullable = false),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("unsure", { Bool }, optional = false, nullable = false),
            ),
            { a -> AssetsSyncRow(a[0] as String, a[1] as String?, a[2] as Boolean, a[3] as Long, a[4] as String?, a[5] as Boolean) },
            { v -> arrayOf(v.origin, v.peer, v.changed, v.pushed, v.error, v.unsure) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AssetsSynced(
    val self: String,
    val synced: List<AssetsSyncRow>,
    val reach: List<ReachRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AssetsSynced> = obj(
            listOf(
            Field("self", { Str }, optional = false, nullable = false),
            Field("synced", { arr(AssetsSyncRow.ADAPTER) }, optional = false, nullable = false),
            Field("reach", { arr(ReachRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AssetsSynced(a[0] as String, a[1] as List<AssetsSyncRow>, a[2] as List<ReachRow>) },
            { v -> arrayOf(v.self, v.synced, v.reach) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogAsset(
    val agent: String? = null,
    val kind: ExtKind,
    val name: String,
    val project: String? = null,
    val dir: String? = null,
    val digest: String,
    val summary: Raw,
    val off: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogAsset> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("project", { opt(Str) }, optional = true, nullable = true),
            Field("dir", { opt(Str) }, optional = true, nullable = true),
            Field("digest", { Str }, optional = false, nullable = false),
            Field("summary", { RawJson }, optional = false, nullable = false),
            Field("off", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> CatalogAsset(a[0] as String?, a[1] as ExtKind, a[2] as String, a[3] as String?, a[4] as String?, a[5] as String, a[6] as Raw, a[7] as Boolean?) },
            { v -> arrayOf(v.agent, v.kind, v.name, v.project, v.dir, v.digest, v.summary, v.off) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogFrom(
    val machine: String,
    val project: String?,
    val digest: String,
    val summary: Raw,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogFrom> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("project", { opt(Str) }, optional = false, nullable = true),
            Field("digest", { Str }, optional = false, nullable = false),
            Field("summary", { RawJson }, optional = false, nullable = false),
            ),
            { a -> CatalogFrom(a[0] as String, a[1] as String?, a[2] as String, a[3] as Raw) },
            { v -> arrayOf(v.machine, v.project, v.digest, v.summary) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogIn(
    val machines: List<CatalogMachine>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogIn> = obj(
            listOf(
            Field("machines", { arr(CatalogMachine.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> CatalogIn(a[0] as List<CatalogMachine>) },
            { v -> arrayOf(v.machines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogMachine(
    val id: String,
    val label: String,
    val gen: Long,
    val seenAt: Long,
    val assets: List<CatalogAsset>,
    val projectDirs: List<String>,
    val notes: Map<String, CatalogNote>,
    val sharedMcp: Boolean,
    val ccm: OwnSet? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogMachine> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("gen", { U64 }, optional = false, nullable = false),
            Field("seenAt", { U64 }, optional = false, nullable = false),
            Field("assets", { arr(CatalogAsset.ADAPTER) }, optional = false, nullable = false),
            Field("projectDirs", { arr(Str) }, optional = false, nullable = false),
            Field("notes", { dict(CatalogNote.ADAPTER) }, optional = false, nullable = false),
            Field("sharedMcp", { Bool }, optional = false, nullable = false),
            Field("ccm", { opt(OwnSet.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> CatalogMachine(a[0] as String, a[1] as String, a[2] as Long, a[3] as Long, a[4] as List<CatalogAsset>, a[5] as List<String>, a[6] as Map<String, CatalogNote>, a[7] as Boolean, a[8] as OwnSet?) },
            { v -> arrayOf(v.id, v.label, v.gen, v.seenAt, v.assets, v.projectDirs, v.notes, v.sharedMcp, v.ccm) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogNote(
    val text: String,
    val rev: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogNote> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("rev", { U64 }, optional = false, nullable = false),
            ),
            { a -> CatalogNote(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.text, v.rev) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogReply(
    val self: String,
    val machines: List<CatalogMachine>,
    val rows: List<CatalogRow>,
    val problems: List<String>,
    val changed: Boolean,
    val path: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogReply> = obj(
            listOf(
            Field("self", { Str }, optional = false, nullable = false),
            Field("machines", { arr(CatalogMachine.ADAPTER) }, optional = false, nullable = false),
            Field("rows", { arr(CatalogRow.ADAPTER) }, optional = false, nullable = false),
            Field("problems", { arr(Str) }, optional = false, nullable = false),
            Field("changed", { Bool }, optional = false, nullable = false),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> CatalogReply(a[0] as String, a[1] as List<CatalogMachine>, a[2] as List<CatalogRow>, a[3] as List<String>, a[4] as Boolean, a[5] as String?) },
            { v -> arrayOf(v.self, v.machines, v.rows, v.problems, v.changed, v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class CatalogRow(
    val agent: String? = null,
    val kind: ExtKind,
    val name: String,
    val state: String,
    val from: List<CatalogFrom>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CatalogRow> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("state", { Str }, optional = false, nullable = false),
            Field("from", { arr(CatalogFrom.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> CatalogRow(a[0] as String?, a[1] as ExtKind, a[2] as String, a[3] as String, a[4] as List<CatalogFrom>) },
            { v -> arrayOf(v.agent, v.kind, v.name, v.state, v.from) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtBring(
    val from: String?,
    val scope: ExtScope,
    val targets: List<ExtTarget>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtBring> = obj(
            listOf(
            Field("from", { opt(Str) }, optional = false, nullable = true),
            Field("scope", { ExtScope.ADAPTER }, optional = false, nullable = false),
            Field("targets", { arr(ExtTarget.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ExtBring(a[0] as String?, a[1] as ExtScope, a[2] as List<ExtTarget>) },
            { v -> arrayOf(v.from, v.scope, v.targets) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtCard(
    val kind: ExtKind,
    val name: String,
    val path: String,
    val writes: List<String>,
    val unchanged: Boolean,
    val suspects: List<String>,
    val stop: String?,
    val config: String?,
    val slots: List<ExtSlot>,
    val tokens: ExtTokens,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtCard> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("writes", { arr(Str) }, optional = false, nullable = false),
            Field("unchanged", { Bool }, optional = false, nullable = false),
            Field("suspects", { arr(Str) }, optional = false, nullable = false),
            Field("stop", { opt(Str) }, optional = false, nullable = true),
            Field("config", { opt(Str) }, optional = false, nullable = true),
            Field("slots", { arr(ExtSlot.ADAPTER) }, optional = false, nullable = false),
            Field("tokens", { ExtTokens.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ExtCard(a[0] as ExtKind, a[1] as String, a[2] as String, a[3] as List<String>, a[4] as Boolean, a[5] as List<String>, a[6] as String?, a[7] as String?, a[8] as List<ExtSlot>, a[9] as ExtTokens) },
            { v -> arrayOf(v.kind, v.name, v.path, v.writes, v.unchanged, v.suspects, v.stop, v.config, v.slots, v.tokens) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtCell(
    val state: ExtState,
    val said: String,
    val places: List<ExtPlace>,
    val bring: ExtBring?,
    val note: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtCell> = obj(
            listOf(
            Field("state", { ExtState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("places", { arr(ExtPlace.ADAPTER) }, optional = false, nullable = false),
            Field("bring", { opt(ExtBring.ADAPTER) }, optional = false, nullable = true),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ExtCell(a[0] as ExtState, a[1] as String, a[2] as List<ExtPlace>, a[3] as ExtBring?, a[4] as String?) },
            { v -> arrayOf(v.state, v.said, v.places, v.bring, v.note) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtDetail(
    val label: String,
    val value: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtDetail> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("value", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtDetail(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.label, v.value) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtDone(
    val path: String,
    val changed: List<String>,
    val note: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtDone> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("changed", { arr(Str) }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ExtDone(a[0] as String, a[1] as List<String>, a[2] as String?) },
            { v -> arrayOf(v.path, v.changed, v.note) },
        )
    }
}

enum class ExtKind(val wire: String) {
    SKILL("skill"),
    MCP("mcp"),
    PLUGIN("plugin"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ExtKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtKnown(
    val from: String,
    val note: String?,
    val hooks: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtKnown> = obj(
            listOf(
            Field("from", { Str }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            Field("hooks", { Bool }, optional = false, nullable = false),
            ),
            { a -> ExtKnown(a[0] as String, a[1] as String?, a[2] as Boolean) },
            { v -> arrayOf(v.from, v.note, v.hooks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtLegend(
    val state: ExtState,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtLegend> = obj(
            listOf(
            Field("state", { ExtState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtLegend(a[0] as ExtState, a[1] as String) },
            { v -> arrayOf(v.state, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtList(
    val machines: List<ExtMachine>,
    val rows: List<ExtRow>,
    val problems: List<String>,
    val legend: List<ExtLegend>,
    val knownTitle: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtList> = obj(
            listOf(
            Field("machines", { arr(ExtMachine.ADAPTER) }, optional = false, nullable = false),
            Field("rows", { arr(ExtRow.ADAPTER) }, optional = false, nullable = false),
            Field("problems", { arr(Str) }, optional = false, nullable = false),
            Field("legend", { arr(ExtLegend.ADAPTER) }, optional = false, nullable = false),
            Field("knownTitle", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtList(a[0] as List<ExtMachine>, a[1] as List<ExtRow>, a[2] as List<String>, a[3] as List<ExtLegend>, a[4] as String) },
            { v -> arrayOf(v.machines, v.rows, v.problems, v.legend, v.knownTitle) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtListReq(
    val visit: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtListReq> = obj(
            listOf(
            Field("visit", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> ExtListReq(a[0] as Boolean?) },
            { v -> arrayOf(v.visit) },
        )
    }
}

sealed interface ExtLoc {
    /** 判别格（`level`）那个词。 */
    val level: String

    data object User : ExtLoc {
        override val level: String get() = "user"
    }
    @Suppress("UNCHECKED_CAST")
    data class Project(
        val dir: String,
    ) : ExtLoc, Ordered {
        override val level: String get() = "project"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ExtLoc> =
            tagged<ExtLoc>(
                "level",
                listOf(
                Variant("user", ExtLoc.User::class.java, obj(
                        listOf(
                        Field("level", { tag("user") }, optional = false, nullable = false),
                        ),
                        { ExtLoc.User },
                        { arrayOf("user") },
                    )),
                Variant("project", ExtLoc.Project::class.java, obj(
                        listOf(
                        Field("level", { tag("project") }, optional = false, nullable = false),
                        Field("dir", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ExtLoc.Project(a[1] as String) },
                        { v -> arrayOf("project", v.dir) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtMachine(
    val key: String?,
    val here: Boolean,
    val reachable: Boolean,
    val name: String,
    val mcp: Raw? = null,
    val offlineSaid: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtMachine> = obj(
            listOf(
            Field("key", { opt(Str) }, optional = false, nullable = true),
            Field("here", { Bool }, optional = false, nullable = false),
            Field("reachable", { Bool }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("mcp", { opt(RawJson) }, optional = true, nullable = true),
            Field("offlineSaid", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ExtMachine(a[0] as String?, a[1] as Boolean, a[2] as Boolean, a[3] as String, a[4] as Raw?, a[5] as String?) },
            { v -> arrayOf(v.key, v.here, v.reachable, v.name, v.mcp, v.offlineSaid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtNote(
    val note: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtNote> = obj(
            listOf(
            Field("note", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ExtNote(a[0] as String?) },
            { v -> arrayOf(v.note) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtNoteReq(
    val kind: ExtKind,
    val name: String,
    val agent: String? = null,
    val source: String? = null,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtNoteReq> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("source", { opt(Str) }, optional = true, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtNoteReq(a[0] as ExtKind, a[1] as String, a[2] as String?, a[3] as String?, a[4] as String) },
            { v -> arrayOf(v.kind, v.name, v.agent, v.source, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtPlace(
    val at: ExtLoc,
    val state: ExtState,
    val said: String,
    val dir: String?,
    val uninstall: Boolean,
    val note: String?,
    val line: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtPlace> = obj(
            listOf(
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("state", { ExtState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("dir", { opt(Str) }, optional = false, nullable = true),
            Field("uninstall", { Bool }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            Field("line", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ExtPlace(a[0] as ExtLoc, a[1] as ExtState, a[2] as String, a[3] as String?, a[4] as Boolean, a[5] as String?, a[6] as String?) },
            { v -> arrayOf(v.at, v.state, v.said, v.dir, v.uninstall, v.note, v.line) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtRow(
    val agent: String? = null,
    val agentSaid: String? = null,
    val kind: ExtKind,
    val kindSaid: String,
    val name: String,
    val about: String?,
    val detail: List<ExtDetail>,
    val new: Boolean,
    val known: ExtKnown?,
    val note: String?,
    val cells: List<ExtCell>,
    val variant: Int? = null,
    val picks: List<Long?>? = null,
    val heldSaid: String? = null,
    val source: ExtSource? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtRow> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("agentSaid", { opt(Str) }, optional = true, nullable = true),
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("kindSaid", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("about", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { arr(ExtDetail.ADAPTER) }, optional = false, nullable = false),
            Field("new", { Bool }, optional = false, nullable = false),
            Field("known", { opt(ExtKnown.ADAPTER) }, optional = false, nullable = true),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            Field("cells", { arr(ExtCell.ADAPTER) }, optional = false, nullable = false),
            Field("variant", { opt(Int32) }, optional = true, nullable = true),
            Field("picks", { opt(arr(opt(Lng))) }, optional = true, nullable = true),
            Field("heldSaid", { opt(Str) }, optional = true, nullable = true),
            Field("source", { opt(ExtSource.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> ExtRow(a[0] as String?, a[1] as String?, a[2] as ExtKind, a[3] as String, a[4] as String, a[5] as String?, a[6] as List<ExtDetail>, a[7] as Boolean, a[8] as ExtKnown?, a[9] as String?, a[10] as List<ExtCell>, a[11] as Int?, a[12] as List<Long?>?, a[13] as String?, a[14] as ExtSource?) },
            { v -> arrayOf(v.agent, v.agentSaid, v.kind, v.kindSaid, v.name, v.about, v.detail, v.new, v.known, v.note, v.cells, v.variant, v.picks, v.heldSaid, v.source) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtScope(
    val from: ExtLoc,
    val to: ExtLoc,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtScope> = obj(
            listOf(
            Field("from", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("to", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ExtScope(a[0] as ExtLoc, a[1] as ExtLoc) },
            { v -> arrayOf(v.from, v.to) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtSlot(
    val field: String,
    val key: String,
    val kept: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtSlot> = obj(
            listOf(
            Field("field", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            Field("kept", { Bool }, optional = false, nullable = false),
            ),
            { a -> ExtSlot(a[0] as String, a[1] as String, a[2] as Boolean) },
            { v -> arrayOf(v.field, v.key, v.kept) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtSource(
    val key: String? = null,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtSource> = obj(
            listOf(
            Field("key", { opt(Str) }, optional = true, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtSource(a[0] as String?, a[1] as String) },
            { v -> arrayOf(v.key, v.said) },
        )
    }
}

enum class ExtState(val wire: String) {
    SAME("same"),
    DIFFERS("differs"),
    MISSING("missing"),
    PROJECT("project"),
    OFF("off"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ExtState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtTarget(
    val at: ExtLoc,
    val ok: Boolean,
    val note: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtTarget> = obj(
            listOf(
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("ok", { Bool }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ExtTarget(a[0] as ExtLoc, a[1] as Boolean, a[2] as String?) },
            { v -> arrayOf(v.at, v.ok, v.note) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtTokens(
    val source: String,
    val target: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtTokens> = obj(
            listOf(
            Field("source", { Str }, optional = false, nullable = false),
            Field("target", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ExtTokens(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.source, v.target) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtUninstallApplyReq(
    val kind: ExtKind,
    val name: String,
    val agent: String? = null,
    val source: String? = null,
    val at: ExtLoc,
    val token: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtUninstallApplyReq> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("source", { opt(Str) }, optional = true, nullable = true),
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("token", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtUninstallApplyReq(a[0] as ExtKind, a[1] as String, a[2] as String?, a[3] as String?, a[4] as ExtLoc, a[5] as String) },
            { v -> arrayOf(v.kind, v.name, v.agent, v.source, v.at, v.token) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtUninstallCard(
    val kind: ExtKind,
    val name: String,
    val agent: String? = null,
    val path: String,
    val recorded: Boolean,
    val files: List<String>,
    val backup: String?,
    val said: String,
    val token: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtUninstallCard> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("path", { Str }, optional = false, nullable = false),
            Field("recorded", { Bool }, optional = false, nullable = false),
            Field("files", { arr(Str) }, optional = false, nullable = false),
            Field("backup", { opt(Str) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            Field("token", { Str }, optional = false, nullable = false),
            ),
            { a -> ExtUninstallCard(a[0] as ExtKind, a[1] as String, a[2] as String?, a[3] as String, a[4] as Boolean, a[5] as List<String>, a[6] as String?, a[7] as String, a[8] as String) },
            { v -> arrayOf(v.kind, v.name, v.agent, v.path, v.recorded, v.files, v.backup, v.said, v.token) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ExtUninstallReq(
    val kind: ExtKind,
    val name: String,
    val agent: String? = null,
    val source: String? = null,
    val at: ExtLoc,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ExtUninstallReq> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("source", { opt(Str) }, optional = true, nullable = true),
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ExtUninstallReq(a[0] as ExtKind, a[1] as String, a[2] as String?, a[3] as String?, a[4] as ExtLoc) },
            { v -> arrayOf(v.kind, v.name, v.agent, v.source, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubApplied(
    val machines: List<HubMachineDone>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubApplied> = obj(
            listOf(
            Field("machines", { arr(HubMachineDone.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> HubApplied(a[0] as List<HubMachineDone>) },
            { v -> arrayOf(v.machines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubApplyReq(
    val kind: ExtKind,
    val name: String,
    val to: List<String?>,
    val place: ExtLoc?,
    val tokens: Map<String, ExtTokens>,
    val fill: Map<String, Map<String, String>>,
    val agent: String? = null,
    val source: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubApplyReq> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("to", { arr(opt(Str)) }, optional = false, nullable = false),
            Field("place", { opt(ExtLoc.ADAPTER) }, optional = false, nullable = true),
            Field("tokens", { dict(ExtTokens.ADAPTER) }, optional = false, nullable = false),
            Field("fill", { dict(dict(Str)) }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("source", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> HubApplyReq(a[0] as ExtKind, a[1] as String, a[2] as List<String?>, a[3] as ExtLoc?, a[4] as Map<String, ExtTokens>, a[5] as Map<String, Map<String, String>>, a[6] as String?, a[7] as String?) },
            { v -> arrayOf(v.kind, v.name, v.to, v.place, v.tokens, v.fill, v.agent, v.source) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubMachineCard(
    val to: String?,
    val name: String,
    val card: ExtCard?,
    val files: List<String>,
    val error: String?,
    val detail: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubMachineCard> = obj(
            listOf(
            Field("to", { opt(Str) }, optional = false, nullable = true),
            Field("name", { Str }, optional = false, nullable = false),
            Field("card", { opt(ExtCard.ADAPTER) }, optional = false, nullable = true),
            Field("files", { arr(Str) }, optional = false, nullable = false),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> HubMachineCard(a[0] as String?, a[1] as String, a[2] as ExtCard?, a[3] as List<String>, a[4] as String?, a[5] as String?) },
            { v -> arrayOf(v.to, v.name, v.card, v.files, v.error, v.detail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubMachineDone(
    val to: String?,
    val name: String,
    val done: ExtDone?,
    val error: String?,
    val detail: String?,
    val unsure: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubMachineDone> = obj(
            listOf(
            Field("to", { opt(Str) }, optional = false, nullable = true),
            Field("name", { Str }, optional = false, nullable = false),
            Field("done", { opt(ExtDone.ADAPTER) }, optional = false, nullable = true),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("unsure", { Bool }, optional = false, nullable = false),
            ),
            { a -> HubMachineDone(a[0] as String?, a[1] as String, a[2] as ExtDone?, a[3] as String?, a[4] as String?, a[5] as Boolean) },
            { v -> arrayOf(v.to, v.name, v.done, v.error, v.detail, v.unsure) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubPreview(
    val places: List<ExtTarget>,
    val place: ExtLoc?,
    val slots: List<HubSlot>,
    val machines: List<HubMachineCard>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubPreview> = obj(
            listOf(
            Field("places", { arr(ExtTarget.ADAPTER) }, optional = false, nullable = false),
            Field("place", { opt(ExtLoc.ADAPTER) }, optional = false, nullable = true),
            Field("slots", { arr(HubSlot.ADAPTER) }, optional = false, nullable = false),
            Field("machines", { arr(HubMachineCard.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> HubPreview(a[0] as List<ExtTarget>, a[1] as ExtLoc?, a[2] as List<HubSlot>, a[3] as List<HubMachineCard>) },
            { v -> arrayOf(v.places, v.place, v.slots, v.machines) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubReq(
    val kind: ExtKind,
    val name: String,
    val to: List<String?>,
    val place: ExtLoc?,
    val agent: String? = null,
    val source: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubReq> = obj(
            listOf(
            Field("kind", { ExtKind.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("to", { arr(opt(Str)) }, optional = false, nullable = false),
            Field("place", { opt(ExtLoc.ADAPTER) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("source", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> HubReq(a[0] as ExtKind, a[1] as String, a[2] as List<String?>, a[3] as ExtLoc?, a[4] as String?, a[5] as String?) },
            { v -> arrayOf(v.kind, v.name, v.to, v.place, v.agent, v.source) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HubSlot(
    val field: String,
    val key: String,
    val kept: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HubSlot> = obj(
            listOf(
            Field("field", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            Field("kept", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> HubSlot(a[0] as String, a[1] as String, a[2] as List<String>) },
            { v -> arrayOf(v.field, v.key, v.kept) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpApplied(
    val path: String,
    val written: Boolean,
    val recordFailed: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpApplied> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("written", { Bool }, optional = false, nullable = false),
            Field("recordFailed", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> McpApplied(a[0] as String, a[1] as Boolean, a[2] as String?) },
            { v -> arrayOf(v.path, v.written, v.recordFailed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpApplyReq(
    val name: String,
    val at: ExtLoc,
    val def: Raw,
    val fill: Map<String, Map<String, String>>?,
    val target: String?,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpApplyReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("def", { RawJson }, optional = false, nullable = false),
            Field("fill", { opt(dict(dict(Str))) }, optional = false, nullable = true),
            Field("target", { opt(Str) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> McpApplyReq(a[0] as String, a[1] as ExtLoc, a[2] as Raw, a[3] as Map<String, Map<String, String>>?, a[4] as String?, a[5] as String?) },
            { v -> arrayOf(v.name, v.at, v.def, v.fill, v.target, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpFailedMark(
    val said: String,
    val tip: String,
    val detail: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpFailedMark> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            Field("tip", { Str }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> McpFailedMark(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.said, v.tip, v.detail) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpForgetReq(
    val file: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpForgetReq> = obj(
            listOf(
            Field("file", { Str }, optional = false, nullable = false),
            ),
            { a -> McpForgetReq(a[0] as String) },
            { v -> arrayOf(v.file) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpForgotten(
    val path: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpForgotten> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            ),
            { a -> McpForgotten(a[0] as String) },
            { v -> arrayOf(v.path) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpHeldMark(
    val said: String,
    val tip: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpHeldMark> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            Field("tip", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> McpHeldMark(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.said, v.tip) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpLoginFix(
    val account: String?,
    val fix: ManualFix?,
    val why: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpLoginFix> = obj(
            listOf(
            Field("account", { opt(Str) }, optional = false, nullable = true),
            Field("fix", { opt(ManualFix.ADAPTER) }, optional = false, nullable = true),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> McpLoginFix(a[0] as String?, a[1] as ManualFix?, a[2] as String?) },
            { v -> arrayOf(v.account, v.fix, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpLoginMark(
    val said: String,
    val tip: String,
    val fix: List<McpLoginFix>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpLoginMark> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            Field("tip", { Str }, optional = false, nullable = false),
            Field("fix", { arr(McpLoginFix.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> McpLoginMark(a[0] as String, a[1] as String, a[2] as List<McpLoginFix>) },
            { v -> arrayOf(v.said, v.tip, v.fix) },
        )
    }
}

enum class McpMark(val wire: String) {
    NEEDS_LOGIN("needsLogin"),
    FAILED("failed"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<McpMark> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class McpPreview(
    val path: String,
    val state: String,
    val def: Raw,
    val slots: List<ExtSlot>,
    val suspects: List<McpSuspect>,
    val target: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpPreview> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("state", { Str }, optional = false, nullable = false),
            Field("def", { RawJson }, optional = false, nullable = false),
            Field("slots", { arr(ExtSlot.ADAPTER) }, optional = false, nullable = false),
            Field("suspects", { arr(McpSuspect.ADAPTER) }, optional = false, nullable = false),
            Field("target", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> McpPreview(a[0] as String, a[1] as String, a[2] as Raw, a[3] as List<ExtSlot>, a[4] as List<McpSuspect>, a[5] as String?) },
            { v -> arrayOf(v.path, v.state, v.def, v.slots, v.suspects, v.target) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpPreviewReq(
    val name: String,
    val at: ExtLoc,
    val def: Raw,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpPreviewReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("def", { RawJson }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> McpPreviewReq(a[0] as String, a[1] as ExtLoc, a[2] as Raw, a[3] as String?) },
            { v -> arrayOf(v.name, v.at, v.def, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpReadEntry(
    val agent: String? = null,
    val scope: McpReadEntryScope,
    val name: String,
    val server: Raw,
    val sourcePath: String,
    val accounts: List<String>? = null,
    val mismatch: Boolean? = null,
    val held: McpHeldMark? = null,
    val status: McpReadEntryStatus,
    val mark: McpMark?,
    val login: McpLoginMark?,
    val failed: McpFailedMark?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpReadEntry> = obj(
            listOf(
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("scope", { McpReadEntryScope.ADAPTER }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("server", { RawJson }, optional = false, nullable = false),
            Field("sourcePath", { Str }, optional = false, nullable = false),
            Field("accounts", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("mismatch", { opt(Bool) }, optional = true, nullable = true),
            Field("held", { opt(McpHeldMark.ADAPTER) }, optional = true, nullable = true),
            Field("status", { McpReadEntryStatus.ADAPTER }, optional = false, nullable = false),
            Field("mark", { opt(McpMark.ADAPTER) }, optional = false, nullable = true),
            Field("login", { opt(McpLoginMark.ADAPTER) }, optional = false, nullable = true),
            Field("failed", { opt(McpFailedMark.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> McpReadEntry(a[0] as String?, a[1] as McpReadEntryScope, a[2] as String, a[3] as Raw, a[4] as String, a[5] as List<String>?, a[6] as Boolean?, a[7] as McpHeldMark?, a[8] as McpReadEntryStatus, a[9] as McpMark?, a[10] as McpLoginMark?, a[11] as McpFailedMark?) },
            { v -> arrayOf(v.agent, v.scope, v.name, v.server, v.sourcePath, v.accounts, v.mismatch, v.held, v.status, v.mark, v.login, v.failed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpReadReply(
    val entries: List<McpReadEntry>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpReadReply> = obj(
            listOf(
            Field("entries", { arr(McpReadEntry.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> McpReadReply(a[0] as List<McpReadEntry>) },
            { v -> arrayOf(v.entries) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpReadReq(
    val projectDir: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpReadReq> = obj(
            listOf(
            Field("projectDir", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> McpReadReq(a[0] as String?) },
            { v -> arrayOf(v.projectDir) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpRevertReq(
    val file: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpRevertReq> = obj(
            listOf(
            Field("file", { Str }, optional = false, nullable = false),
            ),
            { a -> McpRevertReq(a[0] as String) },
            { v -> arrayOf(v.file) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpReverted(
    val path: String,
    val removed: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpReverted> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("removed", { Bool }, optional = false, nullable = false),
            ),
            { a -> McpReverted(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.path, v.removed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpSource(
    val path: String,
    val def: Raw,
    val slots: List<McpSourceSlot>,
    val token: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpSource> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("def", { RawJson }, optional = false, nullable = false),
            Field("slots", { arr(McpSourceSlot.ADAPTER) }, optional = false, nullable = false),
            Field("token", { Str }, optional = false, nullable = false),
            ),
            { a -> McpSource(a[0] as String, a[1] as Raw, a[2] as List<McpSourceSlot>, a[3] as String) },
            { v -> arrayOf(v.path, v.def, v.slots, v.token) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpSourceReq(
    val name: String,
    val at: ExtLoc,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpSourceReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("at", { ExtLoc.ADAPTER }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> McpSourceReq(a[0] as String, a[1] as ExtLoc, a[2] as String?) },
            { v -> arrayOf(v.name, v.at, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpSourceSlot(
    val field: String,
    val key: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpSourceSlot> = obj(
            listOf(
            Field("field", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            ),
            { a -> McpSourceSlot(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.field, v.key) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class McpSuspect(
    val kind: String,
    val field: String,
    val value: String,
    val there: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<McpSuspect> = obj(
            listOf(
            Field("kind", { Str }, optional = false, nullable = false),
            Field("field", { Str }, optional = false, nullable = false),
            Field("value", { Str }, optional = false, nullable = false),
            Field("there", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> McpSuspect(a[0] as String, a[1] as String, a[2] as String, a[3] as String?) },
            { v -> arrayOf(v.kind, v.field, v.value, v.there) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OwnSet(
    val names: List<String>,
    val digest: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OwnSet> = obj(
            listOf(
            Field("names", { arr(Str) }, optional = false, nullable = false),
            Field("digest", { Str }, optional = false, nullable = false),
            ),
            { a -> OwnSet(a[0] as List<String>, a[1] as String) },
            { v -> arrayOf(v.names, v.digest) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PluginInstallReq(
    val name: String,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PluginInstallReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PluginInstallReq(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.name, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ReachRow(
    val origin: String,
    val machine: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ReachRow> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("machine", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ReachRow(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.origin, v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillApplied(
    val dir: String,
    val written: List<String>,
    val chmodFailed: List<String>,
    val recordFailed: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillApplied> = obj(
            listOf(
            Field("dir", { Str }, optional = false, nullable = false),
            Field("written", { arr(Str) }, optional = false, nullable = false),
            Field("chmodFailed", { arr(Str) }, optional = false, nullable = false),
            Field("recordFailed", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SkillApplied(a[0] as String, a[1] as List<String>, a[2] as List<String>, a[3] as String?) },
            { v -> arrayOf(v.dir, v.written, v.chmodFailed, v.recordFailed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillApplyReq(
    val name: String,
    val project: String?,
    val source: List<SkillSourceFile>,
    val target: List<SkillTargetFile>,
    val take: List<String>?,
    val overwrite: List<String>?,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillApplyReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("project", { opt(Str) }, optional = false, nullable = true),
            Field("source", { arr(SkillSourceFile.ADAPTER) }, optional = false, nullable = false),
            Field("target", { arr(SkillTargetFile.ADAPTER) }, optional = false, nullable = false),
            Field("take", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("overwrite", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SkillApplyReq(a[0] as String, a[1] as String?, a[2] as List<SkillSourceFile>, a[3] as List<SkillTargetFile>, a[4] as List<String>?, a[5] as List<String>?, a[6] as String?) },
            { v -> arrayOf(v.name, v.project, v.source, v.target, v.take, v.overwrite, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillLedgerFile(
    val digest: String,
    val created: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillLedgerFile> = obj(
            listOf(
            Field("digest", { Str }, optional = false, nullable = false),
            Field("created", { Bool }, optional = false, nullable = false),
            ),
            { a -> SkillLedgerFile(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.digest, v.created) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillPlan(
    val root: String,
    val dir: String,
    val base: String,
    val prefix: String,
    val rows: List<SkillPlanRow>,
    val target: List<SkillTargetFile>,
    val write: List<String>?,
    val ledger: Map<String, SkillLedgerFile>?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillPlan> = obj(
            listOf(
            Field("root", { Str }, optional = false, nullable = false),
            Field("dir", { Str }, optional = false, nullable = false),
            Field("base", { Str }, optional = false, nullable = false),
            Field("prefix", { Str }, optional = false, nullable = false),
            Field("rows", { arr(SkillPlanRow.ADAPTER) }, optional = false, nullable = false),
            Field("target", { arr(SkillTargetFile.ADAPTER) }, optional = false, nullable = false),
            Field("write", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("ledger", { opt(dict(SkillLedgerFile.ADAPTER)) }, optional = false, nullable = true),
            ),
            { a -> SkillPlan(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as List<SkillPlanRow>, a[5] as List<SkillTargetFile>, a[6] as List<String>?, a[7] as Map<String, SkillLedgerFile>?) },
            { v -> arrayOf(v.root, v.dir, v.base, v.prefix, v.rows, v.target, v.write, v.ledger) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillPlanReq(
    val name: String,
    val source: List<SkillSourceFile>,
    val project: String?,
    val take: List<String>?,
    val overwrite: List<String>?,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillPlanReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("source", { arr(SkillSourceFile.ADAPTER) }, optional = false, nullable = false),
            Field("project", { opt(Str) }, optional = false, nullable = true),
            Field("take", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("overwrite", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SkillPlanReq(a[0] as String, a[1] as List<SkillSourceFile>, a[2] as String?, a[3] as List<String>?, a[4] as List<String>?, a[5] as String?) },
            { v -> arrayOf(v.name, v.source, v.project, v.take, v.overwrite, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillPlanRow(
    val path: String,
    val state: String,
    val suspects: List<SkillSuspect>,
    val blocked: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillPlanRow> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("state", { Str }, optional = false, nullable = false),
            Field("suspects", { arr(SkillSuspect.ADAPTER) }, optional = false, nullable = false),
            Field("blocked", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SkillPlanRow(a[0] as String, a[1] as String, a[2] as List<SkillSuspect>, a[3] as String?) },
            { v -> arrayOf(v.path, v.state, v.suspects, v.blocked) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillRead(
    val root: String,
    val dir: String,
    val files: List<SkillReadFile>,
    val skipped: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillRead> = obj(
            listOf(
            Field("root", { Str }, optional = false, nullable = false),
            Field("dir", { Str }, optional = false, nullable = false),
            Field("files", { arr(SkillReadFile.ADAPTER) }, optional = false, nullable = false),
            Field("skipped", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> SkillRead(a[0] as String, a[1] as String, a[2] as List<SkillReadFile>, a[3] as List<String>) },
            { v -> arrayOf(v.root, v.dir, v.files, v.skipped) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillReadFile(
    val path: String,
    val text: String?,
    val bytes: Long,
    val exec: Boolean,
    val why: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillReadFile> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("exec", { Bool }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SkillReadFile(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Boolean, a[4] as String?) },
            { v -> arrayOf(v.path, v.text, v.bytes, v.exec, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillReadReq(
    val name: String,
    val project: String?,
    val agent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillReadReq> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("project", { opt(Str) }, optional = false, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SkillReadReq(a[0] as String, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.name, v.project, v.agent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillSourceFile(
    val path: String,
    val text: String?,
    val exec: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillSourceFile> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("text", { opt(Str) }, optional = false, nullable = true),
            Field("exec", { Bool }, optional = false, nullable = false),
            ),
            { a -> SkillSourceFile(a[0] as String, a[1] as String?, a[2] as Boolean) },
            { v -> arrayOf(v.path, v.text, v.exec) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillSuspect(
    val kind: String,
    val value: String,
    val there: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillSuspect> = obj(
            listOf(
            Field("kind", { Str }, optional = false, nullable = false),
            Field("value", { Str }, optional = false, nullable = false),
            Field("there", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> SkillSuspect(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.kind, v.value, v.there) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SkillTargetFile(
    val path: String,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SkillTargetFile> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> SkillTargetFile(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.path, v.text) },
        )
    }
}
