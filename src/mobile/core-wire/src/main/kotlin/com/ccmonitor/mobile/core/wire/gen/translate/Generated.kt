// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedTranslateKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

enum class Lang(val wire: String) {
    ZH("zh"),
    EN("en"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Lang> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LangChoice(
    val lang: Lang,
    val label: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LangChoice> = obj(
            listOf(
            Field("lang", { Lang.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            ),
            { a -> LangChoice(a[0] as Lang, a[1] as String) },
            { v -> arrayOf(v.lang, v.label) },
        )
    }
}

data object TranslateLangRead {
    val ADAPTER: JsonAdapter<TranslateLangRead> = obj(emptyList(), { TranslateLangRead }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class TranslateLangSet(
    val lang: Lang,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateLangSet> = obj(
            listOf(
            Field("lang", { Lang.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TranslateLangSet(a[0] as Lang) },
            { v -> arrayOf(v.lang) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateLangs(
    val lang: Lang,
    val choices: List<LangChoice>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateLangs> = obj(
            listOf(
            Field("lang", { Lang.ADAPTER }, optional = false, nullable = false),
            Field("choices", { arr(LangChoice.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> TranslateLangs(a[0] as Lang, a[1] as List<LangChoice>) },
            { v -> arrayOf(v.lang, v.choices) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateNow(
    val on: Boolean,
    val lang: Lang,
    val cells: List<TranslateCell>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateNow> = obj(
            listOf(
            Field("on", { Bool }, optional = false, nullable = false),
            Field("lang", { Lang.ADAPTER }, optional = false, nullable = false),
            Field("cells", { arr(TranslateCell.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> TranslateNow(a[0] as Boolean, a[1] as Lang, a[2] as List<TranslateCell>) },
            { v -> arrayOf(v.on, v.lang, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateSet(
    val sid: String,
    val on: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateSet> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("on", { Bool }, optional = false, nullable = false),
            ),
            { a -> TranslateSet(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.sid, v.on) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateUnit(
    val id: String,
    val at: TranslateAt,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateUnit> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("at", { TranslateAt.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TranslateUnit(a[0] as String, a[1] as TranslateAt) },
            { v -> arrayOf(v.id, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateWant(
    val sid: String,
    val units: List<TranslateUnit>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateWant> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("units", { arr(TranslateUnit.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> TranslateWant(a[0] as String, a[1] as List<TranslateUnit>) },
            { v -> arrayOf(v.sid, v.units) },
        )
    }
}
