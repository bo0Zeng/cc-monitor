package com.ccmonitor.mobile.core.claude.link

import java.io.File

/**
 * 读本仓的跨语言金样（`tests/__fixtures__/`，后端真序列化器写的 · 生成器出的结构夹具）。手机的解码读同一份，不另抄一份样本。
 * 测试的工作目录是模块目录（`src/mobile/<模块>`）。
 */
internal object Fixtures {
    val repoRoot: File =
        generateSequence(File("").absoluteFile) { it.parentFile }
            .firstOrNull { File(it, "tests/__fixtures__").isDirectory && File(it, "src/backend/lib.rs").isFile }
            ?: error("从 ${File("").absolutePath} 往上找不到仓根（tests/__fixtures__ ＋ src/backend/lib.rs）")

    fun text(name: String): String = File(repoRoot, "tests/__fixtures__/$name").readText()

    fun json(name: String): Map<String, Any?> = Json.obj(text(name)) ?: error("$name 不是 JSON 对象")

    /**
     * `history-facts` 的回包：后端真序列化器写的那一份（`session-reads.golden.json` 的 `history-facts`），[set] 盖上要测的那几格。
     * 不手写字段表：线上加 · 减一格，夹具跟着金样走。
     */
    fun facts(vararg set: Pair<String, Any?>): Map<String, Any?> = json("session-reads.golden.json").obj("history-facts").need() + set

    /**
     * `history-list` 的一行：生成器 `--samples` 出的结构夹具（`wire-replies.golden.json` 里 `history-list` 那一条 `sample` 的那一行），
     * [set] 盖上要测的那几格。每格都填、可空的也填了值：要测「没有」的那一格自己盖成 null。
     */
    fun historyRow(vararg set: Pair<String, Any?>): Map<String, Any?> {
        val up =
            json("wire-replies.golden.json")
                .obj("cases")
                ?.obj("history-list")
                ?.obj("sample")
                ?.obj("up")
                .need()

        @Suppress("UNCHECKED_CAST")
        val row = up.values.single() as? Map<String, Any?>
        return row.need() + set
    }

    /** 整份脸金样（后端 `SessionFace::of` 每一形一份）里 [key] 那一形，原样（`Map` 形）。 */
    @Suppress("UNCHECKED_CAST")
    fun face(key: String): Map<String, Any?> = json("session-face.golden.json")[key] as? Map<String, Any?> ?: error("整份脸金样里没有 $key")
}

// 金样是 `Any` 形读进来的（[Json.obj]）：判据里往下取一格用这几样（生产代码照线上类型解，不手取）。

fun Map<String, Any?>.str(key: String): String? = this[key] as? String

fun Map<String, Any?>.num(key: String): Long? = (this[key] as? Number)?.toLong()

@Suppress("UNCHECKED_CAST")
fun Map<String, Any?>.obj(key: String): Map<String, Any?>? = this[key] as? Map<String, Any?>

@Suppress("UNCHECKED_CAST")
fun Map<String, Any?>.objs(key: String): List<Map<String, Any?>>? = (this[key] as? List<*>)?.map { it as Map<String, Any?> }

/** 金样里该有的那一格没有 ⇒ 判据当场红。 */
fun <T> T?.need(): T = this ?: error("金样里缺这一格")
