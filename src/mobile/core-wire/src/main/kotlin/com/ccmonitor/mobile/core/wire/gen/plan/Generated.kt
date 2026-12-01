// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedPlanKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

@Suppress("UNCHECKED_CAST")
data class PlanAckReply(
    val key: String,
    val needCount: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAckReply> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("needCount", { Int32 }, optional = false, nullable = false),
            ),
            { a -> PlanAckReply(a[0] as String, a[1] as Int) },
            { v -> arrayOf(v.key, v.needCount) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanAckReq(
    val workspace: String,
    val slice: String,
    val key: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAckReq> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("slice", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanAckReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.workspace, v.slice, v.key) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanAdopted(
    val slice: String,
    val path: String,
    val switched: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAdopted> = obj(
            listOf(
            Field("slice", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("switched", { Bool }, optional = false, nullable = false),
            ),
            { a -> PlanAdopted(a[0] as String, a[1] as String, a[2] as Boolean) },
            { v -> arrayOf(v.slice, v.path, v.switched) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanAsk(
    val title: String,
    val alias: String?,
    val line: String,
    val runs: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAsk> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("alias", { opt(Str) }, optional = false, nullable = true),
            Field("line", { Str }, optional = false, nullable = false),
            Field("runs", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanAsk(a[0] as String, a[1] as String?, a[2] as String, a[3] as String?) },
            { v -> arrayOf(v.title, v.alias, v.line, v.runs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanAskReq(
    val workspace: String,
    val slice: String,
    val id: String,
    val alias: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAskReq> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("slice", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("alias", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PlanAskReq(a[0] as String, a[1] as String, a[2] as String, a[3] as String?) },
            { v -> arrayOf(v.workspace, v.slice, v.id, v.alias) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanAudit(
    val file: String,
    val by: PlanAuditBy?,
    val who: PlanWho?,
    val startedAt: String?,
    val tree: String?,
    val due: Int,
    val nodes: List<String>,
    val status: PlanAuditStatus?,
    val check: Int,
    val said: PlanAuditSaid,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAudit> = obj(
            listOf(
            Field("file", { Str }, optional = false, nullable = false),
            Field("by", { opt(PlanAuditBy.ADAPTER) }, optional = false, nullable = true),
            Field("who", { opt(PlanWho.ADAPTER) }, optional = false, nullable = true),
            Field("startedAt", { opt(Str) }, optional = false, nullable = true),
            Field("tree", { opt(Str) }, optional = false, nullable = true),
            Field("due", { Int32 }, optional = false, nullable = false),
            Field("nodes", { arr(Str) }, optional = false, nullable = false),
            Field("status", { opt(PlanAuditStatus.ADAPTER) }, optional = false, nullable = true),
            Field("check", { Int32 }, optional = false, nullable = false),
            Field("said", { PlanAuditSaid.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanAudit(a[0] as String, a[1] as PlanAuditBy?, a[2] as PlanWho?, a[3] as String?, a[4] as String?, a[5] as Int, a[6] as List<String>, a[7] as PlanAuditStatus?, a[8] as Int, a[9] as PlanAuditSaid) },
            { v -> arrayOf(v.file, v.by, v.who, v.startedAt, v.tree, v.due, v.nodes, v.status, v.check, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanAuditSaid(
    val what: String,
    val by: String?,
    val result: String,
    val at: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanAuditSaid> = obj(
            listOf(
            Field("what", { Str }, optional = false, nullable = false),
            Field("by", { opt(Str) }, optional = false, nullable = true),
            Field("result", { Str }, optional = false, nullable = false),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanAuditSaid(a[0] as String, a[1] as String?, a[2] as String, a[3] as String?) },
            { v -> arrayOf(v.what, v.by, v.result, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanBlock(
    val id: String,
    val cells: List<String>,
    val inside: PlanKids?,
    val dir: String?,
    val owner: PlanWho?,
    val phase: String?,
    val at: String?,
    val listed: Boolean,
    val handoff: String?,
    val handoffError: String?,
    val takeover: PlanTakeover,
    val groups: PlanBlockGroups,
    val said: PlanBlockSaid,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanBlock> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("cells", { arr(Str) }, optional = false, nullable = false),
            Field("inside", { opt(PlanKids.ADAPTER) }, optional = false, nullable = true),
            Field("dir", { opt(Str) }, optional = false, nullable = true),
            Field("owner", { opt(PlanWho.ADAPTER) }, optional = false, nullable = true),
            Field("phase", { opt(Str) }, optional = false, nullable = true),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            Field("listed", { Bool }, optional = false, nullable = false),
            Field("handoff", { opt(Str) }, optional = false, nullable = true),
            Field("handoffError", { opt(Str) }, optional = false, nullable = true),
            Field("takeover", { PlanTakeover.ADAPTER }, optional = false, nullable = false),
            Field("groups", { PlanBlockGroups.ADAPTER }, optional = false, nullable = false),
            Field("said", { PlanBlockSaid.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanBlock(a[0] as String, a[1] as List<String>, a[2] as PlanKids?, a[3] as String?, a[4] as PlanWho?, a[5] as String?, a[6] as String?, a[7] as Boolean, a[8] as String?, a[9] as String?, a[10] as PlanTakeover, a[11] as PlanBlockGroups, a[12] as PlanBlockSaid) },
            { v -> arrayOf(v.id, v.cells, v.inside, v.dir, v.owner, v.phase, v.at, v.listed, v.handoff, v.handoffError, v.takeover, v.groups, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanBlockGroups(
    val groups: List<PlanGroup>,
    val text: String,
    val unread: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanBlockGroups> = obj(
            listOf(
            Field("groups", { arr(PlanGroup.ADAPTER) }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("unread", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanBlockGroups(a[0] as List<PlanGroup>, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.groups, v.text, v.unread) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanBlockSaid(
    val name: String,
    val inside: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanBlockSaid> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("inside", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanBlockSaid(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.name, v.inside) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCell(
    val id: String,
    val title: String?,
    val kind: String?,
    val body: String?,
    val parent: String?,
    val children: List<String>,
    val edges: PlanEdges,
    val pointedBy: PlanEdges,
    val files: List<PlanFile>,
    val state: List<PlanState>,
    val stateLine: String?,
    val evidencedBy: List<String>,
    val statusCode: PlanCellStatusCode?,
    val undecided: Boolean,
    val look: PlanLook,
    val end: String?,
    val quiet: String?,
    val whyShort: PlanWhyShort?,
    val sets: List<PlanSetsTo>,
    val block: String?,
    val rootOf: String?,
    val owner: PlanWho?,
    val signer: PlanWho?,
    val covers: List<String>,
    val coveredBy: List<String>,
    val refs: PlanRefs,
    val returned: PlanReturned?,
    val said: PlanCellSaid,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCell> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("title", { opt(Str) }, optional = false, nullable = true),
            Field("kind", { opt(Str) }, optional = false, nullable = true),
            Field("body", { opt(Str) }, optional = false, nullable = true),
            Field("parent", { opt(Str) }, optional = false, nullable = true),
            Field("children", { arr(Str) }, optional = false, nullable = false),
            Field("edges", { PlanEdges.ADAPTER }, optional = false, nullable = false),
            Field("pointedBy", { PlanEdges.ADAPTER }, optional = false, nullable = false),
            Field("files", { arr(PlanFile.ADAPTER) }, optional = false, nullable = false),
            Field("state", { arr(PlanState.ADAPTER) }, optional = false, nullable = false),
            Field("stateLine", { opt(Str) }, optional = false, nullable = true),
            Field("evidencedBy", { arr(Str) }, optional = false, nullable = false),
            Field("statusCode", { opt(PlanCellStatusCode.ADAPTER) }, optional = false, nullable = true),
            Field("undecided", { Bool }, optional = false, nullable = false),
            Field("look", { PlanLook.ADAPTER }, optional = false, nullable = false),
            Field("end", { opt(Str) }, optional = false, nullable = true),
            Field("quiet", { opt(Str) }, optional = false, nullable = true),
            Field("whyShort", { opt(PlanWhyShort.ADAPTER) }, optional = false, nullable = true),
            Field("sets", { arr(PlanSetsTo.ADAPTER) }, optional = false, nullable = false),
            Field("block", { opt(Str) }, optional = false, nullable = true),
            Field("rootOf", { opt(Str) }, optional = false, nullable = true),
            Field("owner", { opt(PlanWho.ADAPTER) }, optional = false, nullable = true),
            Field("signer", { opt(PlanWho.ADAPTER) }, optional = false, nullable = true),
            Field("covers", { arr(Str) }, optional = false, nullable = false),
            Field("coveredBy", { arr(Str) }, optional = false, nullable = false),
            Field("refs", { PlanRefs.ADAPTER }, optional = false, nullable = false),
            Field("returned", { opt(PlanReturned.ADAPTER) }, optional = false, nullable = true),
            Field("said", { PlanCellSaid.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanCell(a[0] as String, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as List<String>, a[6] as PlanEdges, a[7] as PlanEdges, a[8] as List<PlanFile>, a[9] as List<PlanState>, a[10] as String?, a[11] as List<String>, a[12] as PlanCellStatusCode?, a[13] as Boolean, a[14] as PlanLook, a[15] as String?, a[16] as String?, a[17] as PlanWhyShort?, a[18] as List<PlanSetsTo>, a[19] as String?, a[20] as String?, a[21] as PlanWho?, a[22] as PlanWho?, a[23] as List<String>, a[24] as List<String>, a[25] as PlanRefs, a[26] as PlanReturned?, a[27] as PlanCellSaid) },
            { v -> arrayOf(v.id, v.title, v.kind, v.body, v.parent, v.children, v.edges, v.pointedBy, v.files, v.state, v.stateLine, v.evidencedBy, v.statusCode, v.undecided, v.look, v.end, v.quiet, v.whyShort, v.sets, v.block, v.rootOf, v.owner, v.signer, v.covers, v.coveredBy, v.refs, v.returned, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCellSaid(
    val trail: String?,
    val blockRoot: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCellSaid> = obj(
            listOf(
            Field("trail", { opt(Str) }, optional = false, nullable = true),
            Field("blockRoot", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanCellSaid(a[0] as String?, a[1] as String?) },
            { v -> arrayOf(v.trail, v.blockRoot) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCellView(
    val view: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCellView> = obj(
            listOf(
            Field("view", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanCellView(a[0] as String) },
            { v -> arrayOf(v.view) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCellViewReq(
    val workspace: String,
    val slice: String,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCellViewReq> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("slice", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanCellViewReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.workspace, v.slice, v.id) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCheck(
    val unreadable: List<PlanReadError>,
    val unparsed: List<String>,
    val red: List<PlanRed>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCheck> = obj(
            listOf(
            Field("unreadable", { arr(PlanReadError.ADAPTER) }, optional = false, nullable = false),
            Field("unparsed", { arr(Str) }, optional = false, nullable = false),
            Field("red", { arr(PlanRed.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanCheck(a[0] as List<PlanReadError>, a[1] as List<String>, a[2] as List<PlanRed>) },
            { v -> arrayOf(v.unreadable, v.unparsed, v.red) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCmdReply(
    val rc: Int,
    val said: String?,
    val path: String?,
    val adopted: PlanAdopted?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCmdReply> = obj(
            listOf(
            Field("rc", { Int32 }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("adopted", { opt(PlanAdopted.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> PlanCmdReply(a[0] as Int, a[1] as String?, a[2] as String?, a[3] as PlanAdopted?) },
            { v -> arrayOf(v.rc, v.said, v.path, v.adopted) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanCommandReq(
    val workspace: String,
    val cmd: PlanCommandReqCmd,
    val slice: String? = null,
    val path: String? = null,
    val domain: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanCommandReq> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("cmd", { PlanCommandReqCmd.ADAPTER }, optional = false, nullable = false),
            Field("slice", { opt(Str) }, optional = true, nullable = true),
            Field("path", { opt(Str) }, optional = true, nullable = true),
            Field("domain", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PlanCommandReq(a[0] as String, a[1] as PlanCommandReqCmd, a[2] as String?, a[3] as String?, a[4] as String?) },
            { v -> arrayOf(v.workspace, v.cmd, v.slice, v.path, v.domain) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanDomain(
    val name: String?,
    val error: String?,
    val kinds: List<PlanKind>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanDomain> = obj(
            listOf(
            Field("name", { opt(Str) }, optional = false, nullable = true),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("kinds", { arr(PlanKind.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanDomain(a[0] as String?, a[1] as String?, a[2] as List<PlanKind>) },
            { v -> arrayOf(v.name, v.error, v.kinds) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanEdgeWords(
    val to: String?,
    val with: String?,
    val after: String?,
    val replaces: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanEdgeWords> = obj(
            listOf(
            Field("to", { opt(Str) }, optional = false, nullable = true),
            Field("with", { opt(Str) }, optional = false, nullable = true),
            Field("after", { opt(Str) }, optional = false, nullable = true),
            Field("replaces", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanEdgeWords(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.to, v.with, v.after, v.replaces) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanEdges(
    val to: List<String>,
    val with: List<String>,
    val after: List<String>,
    val replaces: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanEdges> = obj(
            listOf(
            Field("to", { arr(Str) }, optional = false, nullable = false),
            Field("with", { arr(Str) }, optional = false, nullable = false),
            Field("after", { arr(Str) }, optional = false, nullable = false),
            Field("replaces", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> PlanEdges(a[0] as List<String>, a[1] as List<String>, a[2] as List<String>, a[3] as List<String>) },
            { v -> arrayOf(v.to, v.with, v.after, v.replaces) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanFile(
    val path: String,
    val stateCode: PlanFileStateCode?,
    val note: String?,
    val checkText: String?,
    val alsoBy: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanFile> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("stateCode", { opt(PlanFileStateCode.ADAPTER) }, optional = false, nullable = true),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            Field("checkText", { opt(Str) }, optional = false, nullable = true),
            Field("alsoBy", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> PlanFile(a[0] as String, a[1] as PlanFileStateCode?, a[2] as String?, a[3] as String?, a[4] as List<String>) },
            { v -> arrayOf(v.path, v.stateCode, v.note, v.checkText, v.alsoBy) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanFileDup(
    val id: String,
    val label: String,
    val title: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanFileDup> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("title", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanFileDup(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.id, v.label, v.title) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanFileOwner(
    val name: String,
    val id: String,
    val label: String,
    val title: String?,
    val statusCode: PlanFileOwnerStatusCode?,
    val status: String?,
    val block: String?,
    val fileState: PlanFileOwnerFileState?,
    val fileNote: String?,
    val dup: List<PlanFileDup>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanFileOwner> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("title", { opt(Str) }, optional = false, nullable = true),
            Field("statusCode", { opt(PlanFileOwnerStatusCode.ADAPTER) }, optional = false, nullable = true),
            Field("status", { opt(Str) }, optional = false, nullable = true),
            Field("block", { opt(Str) }, optional = false, nullable = true),
            Field("fileState", { opt(PlanFileOwnerFileState.ADAPTER) }, optional = false, nullable = true),
            Field("fileNote", { opt(Str) }, optional = false, nullable = true),
            Field("dup", { arr(PlanFileDup.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanFileOwner(a[0] as String, a[1] as String, a[2] as String, a[3] as String?, a[4] as PlanFileOwnerStatusCode?, a[5] as String?, a[6] as String?, a[7] as PlanFileOwnerFileState?, a[8] as String?, a[9] as List<PlanFileDup>) },
            { v -> arrayOf(v.name, v.id, v.label, v.title, v.statusCode, v.status, v.block, v.fileState, v.fileNote, v.dup) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanFiles(
    val workspace: String?,
    val slice: String?,
    val unreadable: String?,
    val entries: List<PlanFileOwner>,
    val unowned: List<String>?,
    val unownedWhy: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanFiles> = obj(
            listOf(
            Field("workspace", { opt(Str) }, optional = false, nullable = true),
            Field("slice", { opt(Str) }, optional = false, nullable = true),
            Field("unreadable", { opt(Str) }, optional = false, nullable = true),
            Field("entries", { arr(PlanFileOwner.ADAPTER) }, optional = false, nullable = false),
            Field("unowned", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("unownedWhy", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanFiles(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as List<PlanFileOwner>, a[4] as List<String>?, a[5] as String?) },
            { v -> arrayOf(v.workspace, v.slice, v.unreadable, v.entries, v.unowned, v.unownedWhy) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanFilesReq(
    val dir: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanFilesReq> = obj(
            listOf(
            Field("dir", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanFilesReq(a[0] as String) },
            { v -> arrayOf(v.dir) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanGroup(
    val id: String,
    val title: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanGroup> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanGroup(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.title) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanKids(
    val done: Int,
    val of: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanKids> = obj(
            listOf(
            Field("done", { Int32 }, optional = false, nullable = false),
            Field("of", { Int32 }, optional = false, nullable = false),
            ),
            { a -> PlanKids(a[0] as Int, a[1] as Int) },
            { v -> arrayOf(v.done, v.of) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanKind(
    val name: String?,
    val edgeWords: PlanEdgeWords,
    val values: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanKind> = obj(
            listOf(
            Field("name", { opt(Str) }, optional = false, nullable = true),
            Field("edgeWords", { PlanEdgeWords.ADAPTER }, optional = false, nullable = false),
            Field("values", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> PlanKind(a[0] as String?, a[1] as PlanEdgeWords, a[2] as List<String>) },
            { v -> arrayOf(v.name, v.edgeWords, v.values) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanList(
    val pb: PlanPb,
    val workspaces: List<PlanListWorkspace>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanList> = obj(
            listOf(
            Field("pb", { PlanPb.ADAPTER }, optional = false, nullable = false),
            Field("workspaces", { arr(PlanListWorkspace.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanList(a[0] as PlanPb, a[1] as List<PlanListWorkspace>) },
            { v -> arrayOf(v.pb, v.workspaces) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanListReq(
    val fresh: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanListReq> = obj(
            listOf(
            Field("fresh", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> PlanListReq(a[0] as Boolean?) },
            { v -> arrayOf(v.fresh) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanListSlice(
    val name: String,
    val domain: String?,
    val current: Boolean,
    val progress: PlanProgress?,
    val needCount: Int,
    val error: String?,
    val stale: PlanStale?,
    val said: PlanSliceSaid,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanListSlice> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("domain", { opt(Str) }, optional = false, nullable = true),
            Field("current", { Bool }, optional = false, nullable = false),
            Field("progress", { opt(PlanProgress.ADAPTER) }, optional = false, nullable = true),
            Field("needCount", { Int32 }, optional = false, nullable = false),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("stale", { opt(PlanStale.ADAPTER) }, optional = false, nullable = true),
            Field("said", { PlanSliceSaid.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanListSlice(a[0] as String, a[1] as String?, a[2] as Boolean, a[3] as PlanProgress?, a[4] as Int, a[5] as String?, a[6] as PlanStale?, a[7] as PlanSliceSaid) },
            { v -> arrayOf(v.name, v.domain, v.current, v.progress, v.needCount, v.error, v.stale, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanListWorkspace(
    val workspace: String,
    val repo: String?,
    val auto: Boolean,
    val rev: String,
    val stale: PlanStale?,
    val needCount: Int,
    val bySession: Map<String, PlanSessionBlock>,
    val slices: List<PlanListSlice>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanListWorkspace> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("repo", { opt(Str) }, optional = false, nullable = true),
            Field("auto", { Bool }, optional = false, nullable = false),
            Field("rev", { Str }, optional = false, nullable = false),
            Field("stale", { opt(PlanStale.ADAPTER) }, optional = false, nullable = true),
            Field("needCount", { Int32 }, optional = false, nullable = false),
            Field("bySession", { dict(PlanSessionBlock.ADAPTER) }, optional = false, nullable = false),
            Field("slices", { arr(PlanListSlice.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanListWorkspace(a[0] as String, a[1] as String?, a[2] as Boolean, a[3] as String, a[4] as PlanStale?, a[5] as Int, a[6] as Map<String, PlanSessionBlock>, a[7] as List<PlanListSlice>) },
            { v -> arrayOf(v.workspace, v.repo, v.auto, v.rev, v.stale, v.needCount, v.bySession, v.slices) },
        )
    }
}

enum class PlanLook(val wire: String) {
    DONE("done"),
    OPEN("open"),
    UNDECIDED("undecided"),
    NONE("none"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanLook> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanMsgRef(
    val start: Int,
    val end: Int,
    val ids: List<String>,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanMsgRef> = obj(
            listOf(
            Field("start", { Int32 }, optional = false, nullable = false),
            Field("end", { Int32 }, optional = false, nullable = false),
            Field("ids", { arr(Str) }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanMsgRef(a[0] as Int, a[1] as Int, a[2] as List<String>, a[3] as String) },
            { v -> arrayOf(v.start, v.end, v.ids, v.label) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanMsgRefs(
    val workspace: String?,
    val slice: String?,
    val refs: List<List<PlanMsgRef>>,
    val docs: List<Doc?>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanMsgRefs> = obj(
            listOf(
            Field("workspace", { opt(Str) }, optional = false, nullable = true),
            Field("slice", { opt(Str) }, optional = false, nullable = true),
            Field("refs", { arr(arr(PlanMsgRef.ADAPTER)) }, optional = false, nullable = false),
            Field("docs", { arr(opt(Doc.ADAPTER)) }, optional = false, nullable = false),
            ),
            { a -> PlanMsgRefs(a[0] as String?, a[1] as String?, a[2] as List<List<PlanMsgRef>>, a[3] as List<Doc?>) },
            { v -> arrayOf(v.workspace, v.slice, v.refs, v.docs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanNeed(
    val key: String,
    val kind: PlanNeedKind,
    val block: String?,
    val cell: String?,
    val sid: String?,
    val red: Int? = null,
    val title: String,
    val lines: List<String>,
    val pos: String?,
    val who: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanNeed> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("kind", { PlanNeedKind.ADAPTER }, optional = false, nullable = false),
            Field("block", { opt(Str) }, optional = false, nullable = true),
            Field("cell", { opt(Str) }, optional = false, nullable = true),
            Field("sid", { opt(Str) }, optional = false, nullable = true),
            Field("red", { opt(Int32) }, optional = true, nullable = true),
            Field("title", { Str }, optional = false, nullable = false),
            Field("lines", { arr(Str) }, optional = false, nullable = false),
            Field("pos", { opt(Str) }, optional = false, nullable = true),
            Field("who", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanNeed(a[0] as String, a[1] as PlanNeedKind, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as Int?, a[6] as String, a[7] as List<String>, a[8] as String?, a[9] as String?) },
            { v -> arrayOf(v.key, v.kind, v.block, v.cell, v.sid, v.red, v.title, v.lines, v.pos, v.who) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanNewExisting(
    val slice: String,
    val domain: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanNewExisting> = obj(
            listOf(
            Field("slice", { Str }, optional = false, nullable = false),
            Field("domain", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanNewExisting(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.slice, v.domain) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanNewForm(
    val pb: PlanPb,
    val workspace: String?,
    val root: String,
    val slice: String?,
    val domains: List<PlanDomain>,
    val existing: PlanNewExisting?,
    val repoDir: String?,
    val note: String?,
    val line: String?,
    val failed: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanNewForm> = obj(
            listOf(
            Field("pb", { PlanPb.ADAPTER }, optional = false, nullable = false),
            Field("workspace", { opt(Str) }, optional = false, nullable = true),
            Field("root", { Str }, optional = false, nullable = false),
            Field("slice", { opt(Str) }, optional = false, nullable = true),
            Field("domains", { arr(PlanDomain.ADAPTER) }, optional = false, nullable = false),
            Field("existing", { opt(PlanNewExisting.ADAPTER) }, optional = false, nullable = true),
            Field("repoDir", { opt(Str) }, optional = false, nullable = true),
            Field("note", { opt(Str) }, optional = false, nullable = true),
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("failed", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanNewForm(a[0] as PlanPb, a[1] as String?, a[2] as String, a[3] as String?, a[4] as List<PlanDomain>, a[5] as PlanNewExisting?, a[6] as String?, a[7] as String?, a[8] as String?, a[9] as String?) },
            { v -> arrayOf(v.pb, v.workspace, v.root, v.slice, v.domains, v.existing, v.repoDir, v.note, v.line, v.failed) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanNewReq(
    val dir: String,
    val path: String,
    val domain: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanNewReq> = obj(
            listOf(
            Field("dir", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("domain", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PlanNewReq(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.dir, v.path, v.domain) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanPb(
    val state: PlanPbState,
    val said: String?,
    val hint: String? = null,
    val version: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanPb> = obj(
            listOf(
            Field("state", { PlanPbState.ADAPTER }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("hint", { opt(Str) }, optional = true, nullable = true),
            Field("version", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> PlanPb(a[0] as PlanPbState, a[1] as String?, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.state, v.said, v.hint, v.version) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanPbCheck(
    val state: PlanPbCheckState,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanPbCheck> = obj(
            listOf(
            Field("state", { PlanPbCheckState.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanPbCheck(a[0] as PlanPbCheckState, a[1] as String) },
            { v -> arrayOf(v.state, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanPbCheckReq(
    val dir: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanPbCheckReq> = obj(
            listOf(
            Field("dir", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanPbCheckReq(a[0] as String) },
            { v -> arrayOf(v.dir) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanPendingSet(
    val source: String?,
    val target: String?,
    val said: String?,
    val blockedReason: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanPendingSet> = obj(
            listOf(
            Field("source", { opt(Str) }, optional = false, nullable = true),
            Field("target", { opt(Str) }, optional = false, nullable = true),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("blockedReason", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanPendingSet(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.source, v.target, v.said, v.blockedReason) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanProgress(
    val done: Int,
    val of: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanProgress> = obj(
            listOf(
            Field("done", { Int32 }, optional = false, nullable = false),
            Field("of", { Int32 }, optional = false, nullable = false),
            ),
            { a -> PlanProgress(a[0] as Int, a[1] as Int) },
            { v -> arrayOf(v.done, v.of) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanRead(
    val pb: String?,
    val workspace: String,
    val repo: String?,
    val auto: Boolean,
    val domains: List<PlanDomain>,
    val slices: List<PlanSlice>,
    val bySession: Map<String, PlanSessionBlock>,
    val rev: String,
    val readAt: Long,
    val seen: SeenAt? = null,
    val stale: PlanStale?,
    val needCount: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanRead> = obj(
            listOf(
            Field("pb", { opt(Str) }, optional = false, nullable = true),
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("repo", { opt(Str) }, optional = false, nullable = true),
            Field("auto", { Bool }, optional = false, nullable = false),
            Field("domains", { arr(PlanDomain.ADAPTER) }, optional = false, nullable = false),
            Field("slices", { arr(PlanSlice.ADAPTER) }, optional = false, nullable = false),
            Field("bySession", { dict(PlanSessionBlock.ADAPTER) }, optional = false, nullable = false),
            Field("rev", { Str }, optional = false, nullable = false),
            Field("readAt", { U64 }, optional = false, nullable = false),
            Field("seen", { opt(SeenAt.ADAPTER) }, optional = true, nullable = true),
            Field("stale", { opt(PlanStale.ADAPTER) }, optional = false, nullable = true),
            Field("needCount", { Int32 }, optional = false, nullable = false),
            ),
            { a -> PlanRead(a[0] as String?, a[1] as String, a[2] as String?, a[3] as Boolean, a[4] as List<PlanDomain>, a[5] as List<PlanSlice>, a[6] as Map<String, PlanSessionBlock>, a[7] as String, a[8] as Long, a[9] as SeenAt?, a[10] as PlanStale?, a[11] as Int) },
            { v -> arrayOf(v.pb, v.workspace, v.repo, v.auto, v.domains, v.slices, v.bySession, v.rev, v.readAt, v.seen, v.stale, v.needCount) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanReadError(
    val file: String?,
    val line: Long?,
    val message: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanReadError> = obj(
            listOf(
            Field("file", { opt(Str) }, optional = false, nullable = true),
            Field("line", { opt(U64) }, optional = false, nullable = true),
            Field("message", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanReadError(a[0] as String?, a[1] as Long?, a[2] as String?) },
            { v -> arrayOf(v.file, v.line, v.message) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanReadReq(
    val workspace: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanReadReq> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanReadReq(a[0] as String) },
            { v -> arrayOf(v.workspace) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanRed(
    val rule: String?,
    val what: String?,
    val block: String?,
    val fix: String?,
    val refs: List<PlanRef>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanRed> = obj(
            listOf(
            Field("rule", { opt(Str) }, optional = false, nullable = true),
            Field("what", { opt(Str) }, optional = false, nullable = true),
            Field("block", { opt(Str) }, optional = false, nullable = true),
            Field("fix", { opt(Str) }, optional = false, nullable = true),
            Field("refs", { arr(PlanRef.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanRed(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as List<PlanRef>) },
            { v -> arrayOf(v.rule, v.what, v.block, v.fix, v.refs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanRefs(
    val title: List<PlanRef>,
    val body: List<PlanRef>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanRefs> = obj(
            listOf(
            Field("title", { arr(PlanRef.ADAPTER) }, optional = false, nullable = false),
            Field("body", { arr(PlanRef.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanRefs(a[0] as List<PlanRef>, a[1] as List<PlanRef>) },
            { v -> arrayOf(v.title, v.body) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanRefsReq(
    val sid: String,
    val texts: List<String>,
    val docs: List<Doc>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanRefsReq> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("texts", { arr(Str) }, optional = false, nullable = false),
            Field("docs", { arr(Doc.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> PlanRefsReq(a[0] as String, a[1] as List<String>, a[2] as List<Doc>) },
            { v -> arrayOf(v.sid, v.texts, v.docs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanReturnReply(
    val line: String,
    val to: PlanWho?,
    val result: PlanReturnReplyResult,
    val why: String?,
    val said: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnReply> = obj(
            listOf(
            Field("line", { Str }, optional = false, nullable = false),
            Field("to", { opt(PlanWho.ADAPTER) }, optional = false, nullable = true),
            Field("result", { PlanReturnReplyResult.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanReturnReply(a[0] as String, a[1] as PlanWho?, a[2] as PlanReturnReplyResult, a[3] as String?, a[4] as String?) },
            { v -> arrayOf(v.line, v.to, v.result, v.why, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanReturnReq(
    val workspace: String,
    val slice: String,
    val id: String,
    val text: String,
    val key: String,
    val to: PlanReturnReqTo? = null,
    val client: String? = null,
    val resume: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnReq> = obj(
            listOf(
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("slice", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("key", { Str }, optional = false, nullable = false),
            Field("to", { opt(PlanReturnReqTo.ADAPTER) }, optional = true, nullable = true),
            Field("client", { opt(Str) }, optional = true, nullable = true),
            Field("resume", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> PlanReturnReq(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as PlanReturnReqTo?, a[6] as String?, a[7] as Boolean?) },
            { v -> arrayOf(v.workspace, v.slice, v.id, v.text, v.key, v.to, v.client, v.resume) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanReturned(
    val at: Long,
    val atText: String? = null,
    val to: PlanWho?,
    val state: PlanReturnedState,
    val by: PlanReturnedBy?,
    val child: PlanReturnedChild?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanReturned> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("atText", { opt(Str) }, optional = true, nullable = true),
            Field("to", { opt(PlanWho.ADAPTER) }, optional = false, nullable = true),
            Field("state", { PlanReturnedState.ADAPTER }, optional = false, nullable = false),
            Field("by", { opt(PlanReturnedBy.ADAPTER) }, optional = false, nullable = true),
            Field("child", { opt(PlanReturnedChild.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> PlanReturned(a[0] as Long, a[1] as String?, a[2] as PlanWho?, a[3] as PlanReturnedState, a[4] as PlanReturnedBy?, a[5] as PlanReturnedChild?) },
            { v -> arrayOf(v.at, v.atText, v.to, v.state, v.by, v.child) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanReturnedChild(
    val id: String,
    val title: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnedChild> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("title", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanReturnedChild(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.id, v.title) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanSessionBlock(
    val slice: String,
    val block: String,
    val cell: String?,
    val title: String?,
    val top: Boolean,
    val phase: String?,
    val at: String?,
    val via: PlanSessionBlockVia,
    val said: PlanSessionSaid,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanSessionBlock> = obj(
            listOf(
            Field("slice", { Str }, optional = false, nullable = false),
            Field("block", { Str }, optional = false, nullable = false),
            Field("cell", { opt(Str) }, optional = false, nullable = true),
            Field("title", { opt(Str) }, optional = false, nullable = true),
            Field("top", { Bool }, optional = false, nullable = false),
            Field("phase", { opt(Str) }, optional = false, nullable = true),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            Field("via", { PlanSessionBlockVia.ADAPTER }, optional = false, nullable = false),
            Field("said", { PlanSessionSaid.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanSessionBlock(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as Boolean, a[5] as String?, a[6] as String?, a[7] as PlanSessionBlockVia, a[8] as PlanSessionSaid) },
            { v -> arrayOf(v.slice, v.block, v.cell, v.title, v.top, v.phase, v.at, v.via, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanSessionSaid(
    val name: String,
    val mark: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanSessionSaid> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("mark", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanSessionSaid(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.name, v.mark) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanSetsTo(
    val target: String?,
    val value: String?,
    val op: PlanSetsToOp,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanSetsTo> = obj(
            listOf(
            Field("target", { opt(Str) }, optional = false, nullable = true),
            Field("value", { opt(Str) }, optional = false, nullable = true),
            Field("op", { PlanSetsToOp.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanSetsTo(a[0] as String?, a[1] as String?, a[2] as PlanSetsToOp) },
            { v -> arrayOf(v.target, v.value, v.op) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanSlice(
    val name: String,
    val domain: String?,
    val path: String?,
    val current: Boolean,
    val docsOnly: Boolean,
    val error: String?,
    val stale: PlanStale?,
    val bare: Boolean,
    val kinds: List<PlanKind>,
    val top: List<String>,
    val progress: PlanProgress?,
    val openCells: Int,
    val blocks: List<PlanBlock>,
    val unbuiltBlocks: List<PlanUnbuilt>,
    val unowned: PlanUnowned,
    val pendingSets: List<PlanPendingSet>,
    val check: PlanCheck,
    val labels: Map<String, String>,
    val cells: List<PlanCell>,
    val audits: List<PlanAudit>,
    val needs: List<PlanNeed>,
    val needCount: Int,
    val returned: PlanReturned?,
    val said: PlanSliceSaid,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanSlice> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("domain", { opt(Str) }, optional = false, nullable = true),
            Field("path", { opt(Str) }, optional = false, nullable = true),
            Field("current", { Bool }, optional = false, nullable = false),
            Field("docsOnly", { Bool }, optional = false, nullable = false),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("stale", { opt(PlanStale.ADAPTER) }, optional = false, nullable = true),
            Field("bare", { Bool }, optional = false, nullable = false),
            Field("kinds", { arr(PlanKind.ADAPTER) }, optional = false, nullable = false),
            Field("top", { arr(Str) }, optional = false, nullable = false),
            Field("progress", { opt(PlanProgress.ADAPTER) }, optional = false, nullable = true),
            Field("openCells", { Int32 }, optional = false, nullable = false),
            Field("blocks", { arr(PlanBlock.ADAPTER) }, optional = false, nullable = false),
            Field("unbuiltBlocks", { arr(PlanUnbuilt.ADAPTER) }, optional = false, nullable = false),
            Field("unowned", { PlanUnowned.ADAPTER }, optional = false, nullable = false),
            Field("pendingSets", { arr(PlanPendingSet.ADAPTER) }, optional = false, nullable = false),
            Field("check", { PlanCheck.ADAPTER }, optional = false, nullable = false),
            Field("labels", { dict(Str) }, optional = false, nullable = false),
            Field("cells", { arr(PlanCell.ADAPTER) }, optional = false, nullable = false),
            Field("audits", { arr(PlanAudit.ADAPTER) }, optional = false, nullable = false),
            Field("needs", { arr(PlanNeed.ADAPTER) }, optional = false, nullable = false),
            Field("needCount", { Int32 }, optional = false, nullable = false),
            Field("returned", { opt(PlanReturned.ADAPTER) }, optional = false, nullable = true),
            Field("said", { PlanSliceSaid.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> PlanSlice(a[0] as String, a[1] as String?, a[2] as String?, a[3] as Boolean, a[4] as Boolean, a[5] as String?, a[6] as PlanStale?, a[7] as Boolean, a[8] as List<PlanKind>, a[9] as List<String>, a[10] as PlanProgress?, a[11] as Int, a[12] as List<PlanBlock>, a[13] as List<PlanUnbuilt>, a[14] as PlanUnowned, a[15] as List<PlanPendingSet>, a[16] as PlanCheck, a[17] as Map<String, String>, a[18] as List<PlanCell>, a[19] as List<PlanAudit>, a[20] as List<PlanNeed>, a[21] as Int, a[22] as PlanReturned?, a[23] as PlanSliceSaid) },
            { v -> arrayOf(v.name, v.domain, v.path, v.current, v.docsOnly, v.error, v.stale, v.bare, v.kinds, v.top, v.progress, v.openCells, v.blocks, v.unbuiltBlocks, v.unowned, v.pendingSets, v.check, v.labels, v.cells, v.audits, v.needs, v.needCount, v.returned, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanSliceSaid(
    val strip: String?,
    val bare: String?,
    val readAt: String?,
    val top: String?,
    val root: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanSliceSaid> = obj(
            listOf(
            Field("strip", { opt(Str) }, optional = false, nullable = true),
            Field("bare", { opt(Str) }, optional = false, nullable = true),
            Field("readAt", { opt(Str) }, optional = false, nullable = true),
            Field("top", { opt(Str) }, optional = false, nullable = true),
            Field("root", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanSliceSaid(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String?) },
            { v -> arrayOf(v.strip, v.bare, v.readAt, v.top, v.root) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanStale(
    val said: String?,
    val raw: String?,
    val since: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanStale> = obj(
            listOf(
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("raw", { opt(Str) }, optional = false, nullable = true),
            Field("since", { U64 }, optional = false, nullable = false),
            ),
            { a -> PlanStale(a[0] as String?, a[1] as String?, a[2] as Long) },
            { v -> arrayOf(v.said, v.raw, v.since) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanState(
    val value: String,
    val count: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanState> = obj(
            listOf(
            Field("value", { Str }, optional = false, nullable = false),
            Field("count", { Int32 }, optional = false, nullable = false),
            ),
            { a -> PlanState(a[0] as String, a[1] as Int) },
            { v -> arrayOf(v.value, v.count) },
        )
    }
}

enum class PlanTakeover(val wire: String) {
    OPEN("open"),
    NO_LINE("no_line"),
    RUNNING("running"),
    UNSURE("unsure"),
    MERGING("merging"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanTakeover> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanUnbuilt(
    val id: String?,
    val cells: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanUnbuilt> = obj(
            listOf(
            Field("id", { opt(Str) }, optional = false, nullable = true),
            Field("cells", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> PlanUnbuilt(a[0] as String?, a[1] as List<String>) },
            { v -> arrayOf(v.id, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanUnowned(
    val paths: List<String>?,
    val why: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanUnowned> = obj(
            listOf(
            Field("paths", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PlanUnowned(a[0] as List<String>?, a[1] as String?) },
            { v -> arrayOf(v.paths, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanWho(
    val id: String,
    val kind: PlanWhoKind,
    val sid: String?,
    val needs: String?,
    val face: SessionFace,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanWho> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("kind", { PlanWhoKind.ADAPTER }, optional = false, nullable = false),
            Field("sid", { opt(Str) }, optional = false, nullable = true),
            Field("needs", { opt(Str) }, optional = false, nullable = true),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanWho(a[0] as String, a[1] as PlanWhoKind, a[2] as String?, a[3] as String?, a[4] as SessionFace, a[5] as String) },
            { v -> arrayOf(v.id, v.kind, v.sid, v.needs, v.face, v.label) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanWhyShort(
    val text: String,
    val wait: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanWhyShort> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("wait", { Bool }, optional = false, nullable = false),
            ),
            { a -> PlanWhyShort(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.text, v.wait) },
        )
    }
}
