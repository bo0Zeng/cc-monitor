// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

import com.squareup.moshi.JsonDataException
import com.squareup.moshi.JsonReader
import com.squareup.moshi.JsonWriter

/** 线上原样的一段 JSON（声明里认不出的那几形）：读进来什么、写回去就是什么。 */
@JvmInline
value class Raw(val json: String) {
    /** 那一段读成 JSON 值（串 · 数 · 真假 · null · 列表 · 键值）。 */
    val value: Any? get() = JsonReader.of(okio.Buffer().writeUtf8(json)).readJsonValue()
}

/**
 * 一条命令（[Commands] 里每条一个，照 TypedCommands 生成）：线上名 · 入参类怎么写 · 回包类怎么解。
 * 手机发命令只经它取名字、出入参、解回包，不手写名字与键。
 */
abstract class Command<Q, R>(val name: String, req: () -> JsonAdapter<Q>, reply: () -> JsonAdapter<R>) {
    private val reqAd: JsonAdapter<Q> by lazy(req)
    private val replyAd: JsonAdapter<R> by lazy(reply)

    /** 入参出成交 CoreLink.call 的那一份：可缺的格（Rust 那头 skip_serializing_if）缺着就不交，可空的照写 null。 */
    @Suppress("UNCHECKED_CAST")
    fun args(req: Q): Map<String, Any?> = reqAd.serializeNulls().toJsonValue(req) as Map<String, Any?>

    /** 回包（核心交来的 data）照回包类解；缺格 · 型不对 · 认不出的词 ⇒ null（两端契约对不上，不补默认值）。 */
    fun reply(data: Any?): R? =
        try {
            replyAd.fromJsonValue(data)
        } catch (_: JsonDataException) {
            null
        }
}

/**
 * 对象的一格：线上键 · 它的编解码（头一回用到才取：各类的编解码互相引用，不按初始化先后）·
 * 可缺（写回时值为 null 就不写，Rust 那头 skip_serializing_if）· 可空（缺席照 null 读）。
 */
class Field(val key: String, ad: () -> JsonAdapter<*>, val optional: Boolean, val nullable: Boolean) {
    val ad: JsonAdapter<*> by lazy(ad)
}

/** 两端契约对不上（缺格 · 型不对 · 认不出的词）：说出是哪一格。 */
fun mismatch(what: String): JsonDataException = JsonDataException("wire contract mismatch: " + what)

private fun JsonReader.notNull(what: String) {
    if (peek() == JsonReader.Token.NULL) throw mismatch(what + " must not be null (at " + path + ")")
}

private inline fun <T> prim(
    crossinline read: (JsonReader) -> T,
    crossinline write: (JsonWriter, T) -> Unit,
    what: String,
): JsonAdapter<T> =
    object : JsonAdapter<T>() {
        override fun fromJson(reader: JsonReader): T {
            reader.notNull(what)
            return read(reader)
        }

        override fun toJson(writer: JsonWriter, value: T?) {
            write(writer, value ?: throw mismatch(what + " must not be null"))
        }
    }

val Str: JsonAdapter<String> = prim({ it.nextString() }, { w, v -> w.value(v) }, "string")
val Bool: JsonAdapter<Boolean> = prim({ it.nextBoolean() }, { w, v -> w.value(v) }, "boolean")
val Lng: JsonAdapter<Long> = prim({ it.nextLong() }, { w, v -> w.value(v) }, "integer")
val Int32: JsonAdapter<Int> = prim({ it.nextInt() }, { w, v -> w.value(v) }, "integer")
/** 无符号 64 位：照位存进 Long；读的时候不管它过没过 JSON 数（大于 Long 的照无符号读），写回照无符号的字。 */
val U64: JsonAdapter<Long> =
    prim({ it.nextString().toBigDecimal().toBigInteger().toLong() }, { w, v -> if (v >= 0) w.value(v) else w.valueSink().use { s -> s.writeUtf8(java.lang.Long.toUnsignedString(v)) } }, "integer")
val Dbl: JsonAdapter<Double> = prim({ it.nextDouble() }, { w, v -> w.value(v) }, "number")
/** 那一段原样（null 也是一段）。 */
val RawJson: JsonAdapter<Raw> =
    object : JsonAdapter<Raw>() {
        override fun fromJson(reader: JsonReader): Raw = reader.nextSource().use { Raw(it.readUtf8()) }

        override fun toJson(writer: JsonWriter, value: Raw?) {
            writer.valueSink().use { it.writeUtf8((value ?: throw mismatch("raw json must not be null")).json) }
        }
    }

/** 照原样留着、还没装进线上类型的那一段（带键集合手上那一份逐项存盘 · 用时才各按自己的类型解）。 */
val JsonValue: JsonAdapter<Any> =
    prim({ r -> r.readJsonValue() ?: throw mismatch("value must not be null (at " + r.path + ")") }, { w, v -> w.jsonValue(v) }, "value")

fun <T> opt(ad: JsonAdapter<T>): JsonAdapter<T?> =
    object : JsonAdapter<T?>() {
        override fun fromJson(reader: JsonReader): T? = if (reader.peek() == JsonReader.Token.NULL) reader.nextNull() else ad.fromJson(reader)

        override fun toJson(writer: JsonWriter, value: T?) {
            if (value == null) {
                val was = writer.serializeNulls
                writer.serializeNulls = true
                writer.nullValue()
                writer.serializeNulls = was
            } else {
                ad.toJson(writer, value)
            }
        }
    }

@Suppress("UNCHECKED_CAST")
fun <T> arr(ad: JsonAdapter<T>): JsonAdapter<List<T>> =
    prim({ r ->
        val out = ArrayList<T>()
        r.beginArray()
        while (r.hasNext()) out.add(ad.fromJson(r) as T)
        r.endArray()
        out
    }, { w, v ->
        w.beginArray()
        v.forEach { ad.toJson(w, it) }
        w.endArray()
    }, "array")

@Suppress("UNCHECKED_CAST")
fun <T> dict(ad: JsonAdapter<T>): JsonAdapter<Map<String, T>> =
    prim({ r ->
        val out = LinkedHashMap<String, T>()
        r.beginObject()
        while (r.hasNext()) out[r.nextName()] = ad.fromJson(r) as T
        r.endObject()
        out
    }, { w, v ->
        w.beginObject()
        v.forEach { (k, x) ->
            w.name(k)
            ad.toJson(w, x)
        }
        w.endObject()
    }, "map")

fun <E : Enum<E>> enumOf(all: List<E>, wire: (E) -> String): JsonAdapter<E> =
    prim({ r ->
        val s = r.nextString()
        all.firstOrNull { wire(it) == s } ?: throw mismatch("unknown word \"" + s + "\" (at " + r.path + ")")
    }, { w, v -> w.value(wire(v)) }, "enum word")

/**
 * 读进来的那一份记着各格到的先后，写回照它（ts-rs 导出时把 serde flatten 进来的格挪到了最后，声明里的先后不是 Rust 写的先后）；
 * 自己造的照声明的先后写（读的那一头不看先后）。不进 equals。
 */
interface Ordered {
    var wireOrder: IntArray?
}

/** 一个对象：读时认不得的格跳过，缺了非可空的格是契约对不上。 */
class ObjAd<T>(
    private val fields: List<Field>,
    private val build: (Array<Any?>) -> T,
    private val get: (T) -> Array<Any?>,
) : JsonAdapter<T>() {
    private val index = fields.withIndex().associate { (i, f) -> f.key to i }

    override fun fromJson(reader: JsonReader): T {
        reader.notNull("object")
        val a = arrayOfNulls<Any?>(fields.size)
        val seen = BooleanArray(fields.size)
        val order = ArrayList<Int>(fields.size)
        reader.beginObject()
        while (reader.hasNext()) {
            val i = index[reader.nextName()]
            if (i == null) {
                reader.skipValue()
            } else {
                a[i] = fields[i].ad.fromJson(reader)
                if (!seen[i]) order.add(i)
                seen[i] = true
            }
        }
        reader.endObject()
        fields.forEachIndexed { i, f ->
            if (!seen[i] && !f.nullable) throw mismatch("missing field \"" + f.key + "\" (at " + reader.path + ")")
        }
        val built = build(a)
        (built as? Ordered)?.wireOrder = order.toIntArray()
        return built
    }

    override fun toJson(writer: JsonWriter, value: T?) {
        writer.beginObject()
        writeFields(writer, value ?: throw mismatch("object must not be null"))
        writer.endObject()
    }

    @Suppress("UNCHECKED_CAST")
    fun writeFields(writer: JsonWriter, value: T) {
        val v = get(value)
        val read = (value as? Ordered)?.wireOrder
        val order = if (read == null) fields.indices.toList() else read.toList() + fields.indices.filter { it !in read }
        for (i in order) {
            val f = fields[i]
            if (v[i] == null && (f.optional || read != null && i !in read)) continue
            writer.name(f.key)
            (f.ad as JsonAdapter<Any?>).toJson(writer, v[i])
        }
    }
}

fun <T> obj(fields: List<Field>, build: (Array<Any?>) -> T, get: (T) -> Array<Any?>): ObjAd<T> = ObjAd(fields, build, get)

/** 判别格那一格：读时只认那一个词，写时写它。 */
fun tag(word: String): JsonAdapter<String> =
    prim({ r ->
        val s = r.nextString()
        if (s != word) throw mismatch("tag should be \"" + word + "\", got \"" + s + "\" (at " + r.path + ")")
        s
    }, { w, _ -> w.value(word) }, "tag")

/** 带判别格的并集的一形：判别格的那个词 · 它的类 · 其余各格。 */
class Variant<T : Any>(val tag: String, val cls: Class<out T>, val ad: ObjAd<out T>)

/** 带判别格的并集（serde 的 internally tagged）：判别格是各形里的一格（位置照读进来的 · 照声明）。 */
fun <T : Any> tagged(disc: String, variants: List<Variant<T>>): JsonAdapter<T> =
    object : JsonAdapter<T>() {
        override fun fromJson(reader: JsonReader): T {
            reader.notNull("union")
            val tag =
                reader.peekJson().use { p ->
                    p.beginObject()
                    var t: String? = null
                    while (p.hasNext()) {
                        if (p.nextName() == disc) {
                            t = p.nextString()
                            break
                        }
                        p.skipValue()
                    }
                    t
                } ?: throw mismatch("missing tag \"" + disc + "\" (at " + reader.path + ")")
            val v = variants.firstOrNull { it.tag == tag } ?: throw mismatch("unknown variant \"" + tag + "\" (at " + reader.path + ")")
            return v.ad.fromJson(reader) as T
        }

        @Suppress("UNCHECKED_CAST")
        override fun toJson(writer: JsonWriter, value: T?) {
            val x = value ?: throw mismatch("union must not be null")
            val v = variants.first { it.cls.isInstance(x) }
            (v.ad as ObjAd<T>).toJson(writer, x)
        }
    }

/** 每一形一个键的并集（serde 的 externally tagged）：{"那个键": 值}。 */
class Ext<T : Any>(val key: String, val cls: Class<out T>, ad: () -> JsonAdapter<*>, val wrap: (Any?) -> T, val unwrap: (T) -> Any?) {
    val ad: JsonAdapter<*> by lazy(ad)
}

fun <T : Any> external(variants: List<Ext<T>>): JsonAdapter<T> =
    object : JsonAdapter<T>() {
        override fun fromJson(reader: JsonReader): T {
            reader.notNull("union")
            reader.beginObject()
            val key = reader.nextName()
            val v = variants.firstOrNull { it.key == key } ?: throw mismatch("unknown variant \"" + key + "\" (at " + reader.path + ")")
            val x = v.wrap(v.ad.fromJson(reader))
            reader.endObject()
            return x
        }

        @Suppress("UNCHECKED_CAST")
        override fun toJson(writer: JsonWriter, value: T?) {
            val x = value ?: throw mismatch("union must not be null")
            val v = variants.first { it.cls.isInstance(x) }
            writer.beginObject()
            writer.name(v.key)
            (v.ad as JsonAdapter<Any?>).toJson(writer, v.unwrap(x))
            writer.endObject()
        }
    }

/** 各形按 JSON 记号分得开的并集（serde 的 untagged：串 · 数 · 真假 · 对象 · 数组各至多一形）。 */
class Tok<T : Any>(val token: JsonReader.Token, val cls: Class<out T>, ad: () -> JsonAdapter<*>, val wrap: (Any?) -> T, val unwrap: (T) -> Any?) {
    val ad: JsonAdapter<*> by lazy(ad)
}

fun <T : Any> byToken(variants: List<Tok<T>>): JsonAdapter<T> =
    object : JsonAdapter<T>() {
        override fun fromJson(reader: JsonReader): T {
            val tok = reader.peek()
            val v = variants.firstOrNull { it.token == tok } ?: throw mismatch("unexpected " + tok + " (at " + reader.path + ")")
            return v.wrap(v.ad.fromJson(reader))
        }

        @Suppress("UNCHECKED_CAST")
        override fun toJson(writer: JsonWriter, value: T?) {
            val x = value ?: throw mismatch("union must not be null")
            val v = variants.first { it.cls.isInstance(x) }
            (v.ad as JsonAdapter<Any?>).toJson(writer, v.unwrap(x))
        }
    }

/** 定长数组（Rust 的元组）。 */
fun <T> tuple(lazyAds: List<() -> JsonAdapter<*>>, build: (Array<Any?>) -> T, get: (T) -> Array<Any?>): JsonAdapter<T> =
    prim({ r ->
        val ads = lazyAds.map { it() }
        val a = arrayOfNulls<Any?>(ads.size)
        r.beginArray()
        ads.forEachIndexed { i, ad -> a[i] = ad.fromJson(r) }
        r.endArray()
        build(a)
    }, { w, v ->
        val a = get(v)
        val ads = lazyAds.map { it() }
        w.beginArray()
        @Suppress("UNCHECKED_CAST")
        ads.forEachIndexed { i, ad -> (ad as JsonAdapter<Any?>).toJson(w, a[i]) }
        w.endArray()
    }, "tuple")

/** 本机那台的机器键（`cmd_wire::machine::LOCAL`）。 */
const val LOCAL: String = "<local>"

/** 那台记见过 · 撤过的编号多久（毫秒）；待发的寿命：挂过的不照原编号重交（`cmd_wire::sessions::record::queue::SEEN_KEEP_MS`）。 */
const val SEEN_KEEP_MS: Long = 2592000000L

/** 投一句那台回的码里算没回执的：留在待发、接上照原编号再交（`cmd_wire::sessions::record::queue::PUT_NO_RECEIPT`）。 */
val PUT_NO_RECEIPT: List<String> = listOf("offline", "unsure", "doing")

/** 投一句那台回的码里要去读那台名单才定的：不重交、不标拒（`cmd_wire::sessions::record::queue::PUT_READ_LIST`）。 */
val PUT_READ_LIST: List<String> = listOf("cut")

/** 投一句等那台答复多久（毫秒）（`cmd_wire::sessions::record::queue::PUT_WAIT_MS`）。 */
const val PUT_WAIT_MS: Long = 20000L

@Suppress("UNCHECKED_CAST")
data class AccountRow(
    val configDirShown: String?,
    val keyMasked: String?,
    val endpointHost: String?,
    val authStyle: AuthStyle? = null,
    val models: KeyModels? = null,
    val modelSlots: List<String>? = null,
    val badge: Badge,
    val plate: String,
    val kindLine: String,
    val slots: List<SlotShow>,
    val quota: List<List<QuotaCell>>? = null,
    val unselectable: String?,
    val mcpLogins: String? = null,
    val login: Boolean,
    val signOut: Boolean? = null,
    val status: Boolean? = null,
    val newSession: Boolean,
    val commands: List<String>? = null,
    val removeAsk: RemoveAsk? = null,
    val name: String,
    val label: String,
    val email: String,
    val configDir: String?,
    val isDefault: Boolean,
    val mode: String,
    val exists: Boolean,
    val loggedIn: Boolean,
    val authKind: String,
    val authReady: Boolean,
    val selectable: Boolean,
    val color: Int? = null,
    val agent: String? = null,
    val unknownAgent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountRow> = obj(
            listOf(
            Field("configDirShown", { opt(Str) }, optional = false, nullable = true),
            Field("keyMasked", { opt(Str) }, optional = false, nullable = true),
            Field("endpointHost", { opt(Str) }, optional = false, nullable = true),
            Field("authStyle", { opt(AuthStyle.ADAPTER) }, optional = true, nullable = true),
            Field("models", { opt(KeyModels.ADAPTER) }, optional = true, nullable = true),
            Field("modelSlots", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("badge", { Badge.ADAPTER }, optional = false, nullable = false),
            Field("plate", { Str }, optional = false, nullable = false),
            Field("kindLine", { Str }, optional = false, nullable = false),
            Field("slots", { arr(SlotShow.ADAPTER) }, optional = false, nullable = false),
            Field("quota", { opt(arr(arr(QuotaCell.ADAPTER))) }, optional = true, nullable = true),
            Field("unselectable", { opt(Str) }, optional = false, nullable = true),
            Field("mcpLogins", { opt(Str) }, optional = true, nullable = true),
            Field("login", { Bool }, optional = false, nullable = false),
            Field("signOut", { opt(Bool) }, optional = true, nullable = true),
            Field("status", { opt(Bool) }, optional = true, nullable = true),
            Field("newSession", { Bool }, optional = false, nullable = false),
            Field("commands", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("removeAsk", { opt(RemoveAsk.ADAPTER) }, optional = true, nullable = true),
            Field("name", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("email", { Str }, optional = false, nullable = false),
            Field("configDir", { opt(Str) }, optional = false, nullable = true),
            Field("isDefault", { Bool }, optional = false, nullable = false),
            Field("mode", { Str }, optional = false, nullable = false),
            Field("exists", { Bool }, optional = false, nullable = false),
            Field("loggedIn", { Bool }, optional = false, nullable = false),
            Field("authKind", { Str }, optional = false, nullable = false),
            Field("authReady", { Bool }, optional = false, nullable = false),
            Field("selectable", { Bool }, optional = false, nullable = false),
            Field("color", { opt(Int32) }, optional = true, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("unknownAgent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> AccountRow(a[0] as String?, a[1] as String?, a[2] as String?, a[3] as AuthStyle?, a[4] as KeyModels?, a[5] as List<String>?, a[6] as Badge, a[7] as String, a[8] as String, a[9] as List<SlotShow>, a[10] as List<List<QuotaCell>>?, a[11] as String?, a[12] as String?, a[13] as Boolean, a[14] as Boolean?, a[15] as Boolean?, a[16] as Boolean, a[17] as List<String>?, a[18] as RemoveAsk?, a[19] as String, a[20] as String, a[21] as String, a[22] as String?, a[23] as Boolean, a[24] as String, a[25] as Boolean, a[26] as Boolean, a[27] as String, a[28] as Boolean, a[29] as Boolean, a[30] as Int?, a[31] as String?, a[32] as String?) },
            { v -> arrayOf(v.configDirShown, v.keyMasked, v.endpointHost, v.authStyle, v.models, v.modelSlots, v.badge, v.plate, v.kindLine, v.slots, v.quota, v.unselectable, v.mcpLogins, v.login, v.signOut, v.status, v.newSession, v.commands, v.removeAsk, v.name, v.label, v.email, v.configDir, v.isDefault, v.mode, v.exists, v.loggedIn, v.authKind, v.authReady, v.selectable, v.color, v.agent, v.unknownAgent) },
        )
    }
}

enum class AccountsFace(val wire: String) {
    READY("ready"),
    NOT_ENABLED("notEnabled"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AccountsFace> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AccountsList(
    val meta: ListMeta,
    val accounts: List<AccountRow>,
    val notice: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AccountsList> = obj(
            listOf(
            Field("meta", { ListMeta.ADAPTER }, optional = false, nullable = false),
            Field("accounts", { arr(AccountRow.ADAPTER) }, optional = false, nullable = false),
            Field("notice", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> AccountsList(a[0] as ListMeta, a[1] as List<AccountRow>, a[2] as String?) },
            { v -> arrayOf(v.meta, v.accounts, v.notice) },
        )
    }
}

typealias AgentKind = String

enum class AlertKind(val wire: String) {
    NOTE("note"),
    TIP("tip"),
    IMPORTANT("important"),
    WARNING("warning"),
    CAUTION("caution"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AlertKind> = enumOf(entries) { it.wire }
    }
}

sealed interface Allow {
    /** 判别格（`can`）那个词。 */
    val can: String

    data object Yes : Allow {
        override val can: String get() = "yes"
    }
    @Suppress("UNCHECKED_CAST")
    data class No(
        val why: String,
    ) : Allow, Ordered {
        override val can: String get() = "no"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<Allow> =
            tagged<Allow>(
                "can",
                listOf(
                Variant("yes", Allow.Yes::class.java, obj(
                        listOf(
                        Field("can", { tag("yes") }, optional = false, nullable = false),
                        ),
                        { Allow.Yes },
                        { arrayOf("yes") },
                    )),
                Variant("no", Allow.No::class.java, obj(
                        listOf(
                        Field("can", { tag("no") }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Allow.No(a[1] as String) },
                        { v -> arrayOf("no", v.why) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class Alt(
    val t: AltT,
    val blocks: List<MdBlock>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Alt> = obj(
            listOf(
            Field("t", { AltT.ADAPTER }, optional = false, nullable = false),
            Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> Alt(a[0] as AltT, a[1] as List<MdBlock>) },
            { v -> arrayOf(v.t, v.blocks) },
        )
    }
}

enum class AltT(val wire: String) {
    PROSE("prose"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AltT> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AndroidNodeBounds(
    val p0: Long,
    val p1: Long,
    val p2: Long,
    val p3: Long,
) {
    companion object {
        val ADAPTER: JsonAdapter<AndroidNodeBounds> = tuple(
            listOf({ Lng }, { Lng }, { Lng }, { Lng }),
            { a -> AndroidNodeBounds(a[0] as Long, a[1] as Long, a[2] as Long, a[3] as Long) },
            { v -> arrayOf(v.p0, v.p1, v.p2, v.p3) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AskEnd(
    val id: String,
    val said: String,
    val stays: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskEnd> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("stays", { Bool }, optional = false, nullable = false),
            ),
            { a -> AskEnd(a[0] as String, a[1] as String, a[2] as Boolean) },
            { v -> arrayOf(v.id, v.said, v.stays) },
        )
    }
}

enum class AskKind(val wire: String) {
    APPROVE("approve"),
    ANSWER("answer"),
    PLAN("plan"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AskKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AskRow(
    val key: String,
    val name: String,
    val dir: Boolean,
    val meta: String,
    val choices: List<ClashChoice>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AskRow> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("dir", { Bool }, optional = false, nullable = false),
            Field("meta", { Str }, optional = false, nullable = false),
            Field("choices", { arr(ClashChoice.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AskRow(a[0] as String, a[1] as String, a[2] as Boolean, a[3] as String, a[4] as List<ClashChoice>) },
            { v -> arrayOf(v.key, v.name, v.dir, v.meta, v.choices) },
        )
    }
}

sealed interface AttachDo {
    /** 判别格（`op`）那个词。 */
    val op: String

    @Suppress("UNCHECKED_CAST")
    data class Open(
        val sid: String,
        val cards: List<AttachKept>,
    ) : AttachDo, Ordered {
        override val op: String get() = "open"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Add(
        val tray: Long,
        val card: AttachKept,
    ) : AttachDo, Ordered {
        override val op: String get() = "add"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Remove(
        val tray: Long,
        val key: String,
    ) : AttachDo, Ordered {
        override val op: String get() = "remove"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Retry(
        val tray: Long,
        val cards: List<AttachKept>,
    ) : AttachDo, Ordered {
        override val op: String get() = "retry"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Up(
        val tray: Long,
    ) : AttachDo, Ordered {
        override val op: String get() = "up"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Local(
        val tray: Long,
        val why: AttachLocal?,
    ) : AttachDo, Ordered {
        override val op: String get() = "local"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Take(
        val tray: Long,
    ) : AttachDo, Ordered {
        override val op: String get() = "take"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Close(
        val tray: Long,
    ) : AttachDo, Ordered {
        override val op: String get() = "close"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<AttachDo> =
            tagged<AttachDo>(
                "op",
                listOf(
                Variant("open", AttachDo.Open::class.java, obj(
                        listOf(
                        Field("op", { tag("open") }, optional = false, nullable = false),
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("cards", { arr(AttachKept.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Open(a[1] as String, a[2] as List<AttachKept>) },
                        { v -> arrayOf("open", v.sid, v.cards) },
                    )),
                Variant("add", AttachDo.Add::class.java, obj(
                        listOf(
                        Field("op", { tag("add") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        Field("card", { AttachKept.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Add(a[1] as Long, a[2] as AttachKept) },
                        { v -> arrayOf("add", v.tray, v.card) },
                    )),
                Variant("remove", AttachDo.Remove::class.java, obj(
                        listOf(
                        Field("op", { tag("remove") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Remove(a[1] as Long, a[2] as String) },
                        { v -> arrayOf("remove", v.tray, v.key) },
                    )),
                Variant("retry", AttachDo.Retry::class.java, obj(
                        listOf(
                        Field("op", { tag("retry") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        Field("cards", { arr(AttachKept.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Retry(a[1] as Long, a[2] as List<AttachKept>) },
                        { v -> arrayOf("retry", v.tray, v.cards) },
                    )),
                Variant("up", AttachDo.Up::class.java, obj(
                        listOf(
                        Field("op", { tag("up") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Up(a[1] as Long) },
                        { v -> arrayOf("up", v.tray) },
                    )),
                Variant("local", AttachDo.Local::class.java, obj(
                        listOf(
                        Field("op", { tag("local") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        Field("why", { opt(AttachLocal.ADAPTER) }, optional = false, nullable = true),
                        ),
                        { a -> AttachDo.Local(a[1] as Long, a[2] as AttachLocal?) },
                        { v -> arrayOf("local", v.tray, v.why) },
                    )),
                Variant("take", AttachDo.Take::class.java, obj(
                        listOf(
                        Field("op", { tag("take") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Take(a[1] as Long) },
                        { v -> arrayOf("take", v.tray) },
                    )),
                Variant("close", AttachDo.Close::class.java, obj(
                        listOf(
                        Field("op", { tag("close") }, optional = false, nullable = false),
                        Field("tray", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> AttachDo.Close(a[1] as Long) },
                        { v -> arrayOf("close", v.tray) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachDone(
    val tray: Long,
    val ids: List<String>?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachDone> = obj(
            listOf(
            Field("tray", { Lng }, optional = false, nullable = false),
            Field("ids", { opt(arr(Str)) }, optional = false, nullable = true),
            ),
            { a -> AttachDone(a[0] as Long, a[1] as List<String>?) },
            { v -> arrayOf(v.tray, v.ids) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachFace(
    val cards: List<AttachFaceCard>,
    val note: AttachFaceNote?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachFace> = obj(
            listOf(
            Field("cards", { arr(AttachFaceCard.ADAPTER) }, optional = false, nullable = false),
            Field("note", { opt(AttachFaceNote.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> AttachFace(a[0] as List<AttachFaceCard>, a[1] as AttachFaceNote?) },
            { v -> arrayOf(v.cards, v.note) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachFaceCard(
    val line: String?,
    val remove: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachFaceCard> = obj(
            listOf(
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("remove", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachFaceCard(a[0] as String?, a[1] as String) },
            { v -> arrayOf(v.line, v.remove) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachKept(
    val key: String,
    val name: String,
    val bytes: Long,
    val id: String?,
    val fd: Int?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachKept> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("id", { opt(Str) }, optional = false, nullable = true),
            Field("fd", { opt(Int32) }, optional = false, nullable = true),
            ),
            { a -> AttachKept(a[0] as String, a[1] as String, a[2] as Long, a[3] as String?, a[4] as Int?) },
            { v -> arrayOf(v.key, v.name, v.bytes, v.id, v.fd) },
        )
    }
}

enum class AttachLocal(val wire: String) {
    NO_ROOM("no_room"),
    NO_CAMERA("no_camera"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AttachLocal> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachShown(
    val tray: Long,
    val cards: List<AttachShownCard>,
    val note: AttachFaceNote?,
    val offline: Boolean,
    val ready: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachShown> = obj(
            listOf(
            Field("tray", { Lng }, optional = false, nullable = false),
            Field("cards", { arr(AttachShownCard.ADAPTER) }, optional = false, nullable = false),
            Field("note", { opt(AttachFaceNote.ADAPTER) }, optional = false, nullable = true),
            Field("offline", { Bool }, optional = false, nullable = false),
            Field("ready", { Bool }, optional = false, nullable = false),
            ),
            { a -> AttachShown(a[0] as Long, a[1] as List<AttachShownCard>, a[2] as AttachFaceNote?, a[3] as Boolean, a[4] as Boolean) },
            { v -> arrayOf(v.tray, v.cards, v.note, v.offline, v.ready) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachShownCard(
    val key: String,
    val phase: AttachCardPhase,
    val done: Long,
    val id: String?,
    val line: String?,
    val remove: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachShownCard> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("phase", { AttachCardPhase.ADAPTER }, optional = false, nullable = false),
            Field("done", { U64 }, optional = false, nullable = false),
            Field("id", { opt(Str) }, optional = false, nullable = true),
            Field("line", { opt(Str) }, optional = false, nullable = true),
            Field("remove", { Str }, optional = false, nullable = false),
            ),
            { a -> AttachShownCard(a[0] as String, a[1] as AttachCardPhase, a[2] as Long, a[3] as String?, a[4] as String?, a[5] as String) },
            { v -> arrayOf(v.key, v.phase, v.done, v.id, v.line, v.remove) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachWant(
    val cards: List<AttachWantCard>,
    val offline: String?,
    val local: AttachLocal?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachWant> = obj(
            listOf(
            Field("cards", { arr(AttachWantCard.ADAPTER) }, optional = false, nullable = false),
            Field("offline", { opt(Str) }, optional = false, nullable = true),
            Field("local", { opt(AttachLocal.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> AttachWant(a[0] as List<AttachWantCard>, a[1] as String?, a[2] as AttachLocal?) },
            { v -> arrayOf(v.cards, v.offline, v.local) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AttachWantCard(
    val name: String,
    val phase: AttachCardPhase,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AttachWantCard> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("phase", { AttachCardPhase.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> AttachWantCard(a[0] as String, a[1] as AttachCardPhase) },
            { v -> arrayOf(v.name, v.phase) },
        )
    }
}

enum class AttachedKind(val wire: String) {
    TERMINAL_WINDOW("terminal-window"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AttachedKind> = enumOf(entries) { it.wire }
    }
}

enum class AuthStyle(val wire: String) {
    BEARER("bearer"),
    X_API_KEY("x-api-key"),
    NONE("none"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<AuthStyle> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class AutoLaunchConfig(
    val autoLaunchEnabled: Boolean,
    val monitorExePath: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AutoLaunchConfig> = obj(
            listOf(
            Field("auto_launch_enabled", { Bool }, optional = false, nullable = false),
            Field("monitor_exe_path", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> AutoLaunchConfig(a[0] as Boolean, a[1] as String?) },
            { v -> arrayOf(v.autoLaunchEnabled, v.monitorExePath) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BackendStatus(
    val local: LocalBackend?,
    val origin: String,
    val channel: Boolean?,
    val pid: Long?,
    val attempts: Long?,
    val detached: Boolean?,
    val health: HealthFace,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BackendStatus> = obj(
            listOf(
            Field("local", { opt(LocalBackend.ADAPTER) }, optional = false, nullable = true),
            Field("origin", { Str }, optional = false, nullable = false),
            Field("channel", { opt(Bool) }, optional = false, nullable = true),
            Field("pid", { opt(Lng) }, optional = false, nullable = true),
            Field("attempts", { opt(Lng) }, optional = false, nullable = true),
            Field("detached", { opt(Bool) }, optional = false, nullable = true),
            Field("health", { HealthFace.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> BackendStatus(a[0] as LocalBackend?, a[1] as String, a[2] as Boolean?, a[3] as Long?, a[4] as Long?, a[5] as Boolean?, a[6] as HealthFace) },
            { v -> arrayOf(v.local, v.origin, v.channel, v.pid, v.attempts, v.detached, v.health) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Badge(
    val text: String,
    val warn: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Badge> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("warn", { Bool }, optional = false, nullable = false),
            ),
            { a -> Badge(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.text, v.warn) },
        )
    }
}

sealed interface BatchAnswer {
    data class All(
        val value: Decide,
    ) : BatchAnswer
    data class Each(
        val value: Map<String, Decide>,
    ) : BatchAnswer

    companion object {
        val ADAPTER: JsonAdapter<BatchAnswer> =
            external<BatchAnswer>(
                listOf(
                Ext("all", BatchAnswer.All::class.java, { Decide.ADAPTER }, { BatchAnswer.All(it as Decide) }, { (it as BatchAnswer.All).value }),
                Ext("each", BatchAnswer.Each::class.java, { dict(Decide.ADAPTER) }, { BatchAnswer.Each(it as Map<String, Decide>) }, { (it as BatchAnswer.Each).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchAsk(
    val title: String,
    val count: String,
    val rows: List<AskRow>,
    val whole: List<ClashChoice>,
    val act: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchAsk> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("count", { Str }, optional = false, nullable = false),
            Field("rows", { arr(AskRow.ADAPTER) }, optional = false, nullable = false),
            Field("whole", { arr(ClashChoice.ADAPTER) }, optional = false, nullable = false),
            Field("act", { Str }, optional = false, nullable = false),
            ),
            { a -> BatchAsk(a[0] as String, a[1] as String, a[2] as List<AskRow>, a[3] as List<ClashChoice>, a[4] as String) },
            { v -> arrayOf(v.title, v.count, v.rows, v.whole, v.act) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchDress(
    val title: String,
    val cut: String? = null,
    val ask: BatchAsk? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchDress> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("cut", { opt(Str) }, optional = true, nullable = true),
            Field("ask", { opt(BatchAsk.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> BatchDress(a[0] as String, a[1] as String?, a[2] as BatchAsk?) },
            { v -> arrayOf(v.title, v.cut, v.ask) },
        )
    }
}

enum class BatchEdge(val wire: String) {
    START("start"),
    END("end"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<BatchEdge> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class BatchKeep(
    val ticket: String,
    val plan: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BatchKeep> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("plan", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> BatchKeep(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.ticket, v.plan) },
        )
    }
}

sealed interface BatchLine {
    /** 判别格（`phase`）那个词。 */
    val phase: String

    val id: Long

    val title: String

    val kept: Boolean

    @Suppress("UNCHECKED_CAST")
    data class Running(
        override val id: Long,
        override val title: String,
        override val kept: Boolean,
        val current: String?,
        val frac: Double?,
    ) : BatchLine, Ordered {
        override val phase: String get() = "running"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Asking(
        override val id: Long,
        override val title: String,
        override val kept: Boolean,
        val conflicts: List<ClashRow>,
        val whole: List<ClashChoice>,
        val go: String,
    ) : BatchLine, Ordered {
        override val phase: String get() = "asking"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Cut(
        override val id: Long,
        override val title: String,
        override val kept: Boolean,
        val line: String,
    ) : BatchLine, Ordered {
        override val phase: String get() = "cut"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Ended(
        override val id: Long,
        override val title: String,
        override val kept: Boolean,
        val said: String,
        val failedTitle: String,
        val failed: List<String>,
        val details: String?,
        val retry: Boolean,
        val undo: Boolean,
    ) : BatchLine, Ordered {
        override val phase: String get() = "ended"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        override val id: Long,
        override val title: String,
        override val kept: Boolean,
        val said: String,
        val details: String?,
    ) : BatchLine, Ordered {
        override val phase: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Dropped(
        override val id: Long,
        override val title: String,
        override val kept: Boolean,
    ) : BatchLine, Ordered {
        override val phase: String get() = "dropped"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<BatchLine> =
            tagged<BatchLine>(
                "phase",
                listOf(
                Variant("running", BatchLine.Running::class.java, obj(
                        listOf(
                        Field("phase", { tag("running") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("kept", { Bool }, optional = false, nullable = false),
                        Field("current", { opt(Str) }, optional = false, nullable = true),
                        Field("frac", { opt(Dbl) }, optional = false, nullable = true),
                        ),
                        { a -> BatchLine.Running(a[1] as Long, a[2] as String, a[3] as Boolean, a[4] as String?, a[5] as Double?) },
                        { v -> arrayOf("running", v.id, v.title, v.kept, v.current, v.frac) },
                    )),
                Variant("asking", BatchLine.Asking::class.java, obj(
                        listOf(
                        Field("phase", { tag("asking") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("kept", { Bool }, optional = false, nullable = false),
                        Field("conflicts", { arr(ClashRow.ADAPTER) }, optional = false, nullable = false),
                        Field("whole", { arr(ClashChoice.ADAPTER) }, optional = false, nullable = false),
                        Field("go", { Str }, optional = false, nullable = false),
                        ),
                        { a -> BatchLine.Asking(a[1] as Long, a[2] as String, a[3] as Boolean, a[4] as List<ClashRow>, a[5] as List<ClashChoice>, a[6] as String) },
                        { v -> arrayOf("asking", v.id, v.title, v.kept, v.conflicts, v.whole, v.go) },
                    )),
                Variant("cut", BatchLine.Cut::class.java, obj(
                        listOf(
                        Field("phase", { tag("cut") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("kept", { Bool }, optional = false, nullable = false),
                        Field("line", { Str }, optional = false, nullable = false),
                        ),
                        { a -> BatchLine.Cut(a[1] as Long, a[2] as String, a[3] as Boolean, a[4] as String) },
                        { v -> arrayOf("cut", v.id, v.title, v.kept, v.line) },
                    )),
                Variant("ended", BatchLine.Ended::class.java, obj(
                        listOf(
                        Field("phase", { tag("ended") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("kept", { Bool }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("failed_title", { Str }, optional = false, nullable = false),
                        Field("failed", { arr(Str) }, optional = false, nullable = false),
                        Field("details", { opt(Str) }, optional = false, nullable = true),
                        Field("retry", { Bool }, optional = false, nullable = false),
                        Field("undo", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> BatchLine.Ended(a[1] as Long, a[2] as String, a[3] as Boolean, a[4] as String, a[5] as String, a[6] as List<String>, a[7] as String?, a[8] as Boolean, a[9] as Boolean) },
                        { v -> arrayOf("ended", v.id, v.title, v.kept, v.said, v.failedTitle, v.failed, v.details, v.retry, v.undo) },
                    )),
                Variant("failed", BatchLine.Failed::class.java, obj(
                        listOf(
                        Field("phase", { tag("failed") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("kept", { Bool }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("details", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> BatchLine.Failed(a[1] as Long, a[2] as String, a[3] as Boolean, a[4] as String, a[5] as String?) },
                        { v -> arrayOf("failed", v.id, v.title, v.kept, v.said, v.details) },
                    )),
                Variant("dropped", BatchLine.Dropped::class.java, obj(
                        listOf(
                        Field("phase", { tag("dropped") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("kept", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> BatchLine.Dropped(a[1] as Long, a[2] as String, a[3] as Boolean) },
                        { v -> arrayOf("dropped", v.id, v.title, v.kept) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class BgTask(
    val call: String,
    val task: String?,
    val cmd: String?,
    val at: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BgTask> = obj(
            listOf(
            Field("call", { Str }, optional = false, nullable = false),
            Field("task", { opt(Str) }, optional = false, nullable = true),
            Field("cmd", { opt(Str) }, optional = false, nullable = true),
            Field("at", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> BgTask(a[0] as String, a[1] as String?, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.call, v.task, v.cmd, v.at) },
        )
    }
}

enum class BlockKind(val wire: String) {
    TEXT("text"),
    THINKING("thinking"),
    TOOL("tool"),
    OTHER("other"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<BlockKind> = enumOf(entries) { it.wire }
    }
}

sealed interface BoardRowCanEnd {
    data class Flag(
        val value: Boolean,
    ) : BoardRowCanEnd
    data class Obj(
        val value: BoardRowCanEndObjValue,
    ) : BoardRowCanEnd

    companion object {
        val ADAPTER: JsonAdapter<BoardRowCanEnd> =
            byToken<BoardRowCanEnd>(
                listOf(
                Tok(JsonReader.Token.BOOLEAN, BoardRowCanEnd.Flag::class.java, { Bool }, { BoardRowCanEnd.Flag(it as Boolean) }, { (it as BoardRowCanEnd.Flag).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, BoardRowCanEnd.Obj::class.java, { BoardRowCanEndObjValue.ADAPTER }, { BoardRowCanEnd.Obj(it as BoardRowCanEndObjValue) }, { (it as BoardRowCanEnd.Obj).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class BoardRowCanEndObjValue(
    val no: Refused,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BoardRowCanEndObjValue> = obj(
            listOf(
            Field("no", { Refused.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> BoardRowCanEndObjValue(a[0] as Refused, a[1] as String) },
            { v -> arrayOf(v.no, v.said) },
        )
    }
}

enum class BookmarksEditReqOp(val wire: String) {
    TOGGLE("toggle"),
    REMOVE("remove"),
    ADD("add"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<BookmarksEditReqOp> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class BusEnvelope(
    val id: String,
    val ts: String,
    val from: String,
    val to: String,
    val tier: Int,
    val act: BusAct,
    val title: String,
    val re: String?,
    val refs: List<String>,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<BusEnvelope> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("ts", { Str }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("tier", { Int32 }, optional = false, nullable = false),
            Field("act", { BusAct.ADAPTER }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            Field("re", { opt(Str) }, optional = false, nullable = true),
            Field("refs", { arr(Str) }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> BusEnvelope(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as Int, a[5] as BusAct, a[6] as String, a[7] as String?, a[8] as List<String>, a[9] as String) },
            { v -> arrayOf(v.id, v.ts, v.from, v.to, v.tier, v.act, v.title, v.re, v.refs, v.text) },
        )
    }
}

sealed interface CallEnd {
    /** 判别格（`end`）那个词。 */
    val end: String

    val call: Long

    @Suppress("UNCHECKED_CAST")
    data class Ok(
        override val call: Long,
        val data: Raw,
    ) : CallEnd, Ordered {
        override val end: String get() = "ok"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        override val call: Long,
        val code: String,
        val said: String,
        val detail: String,
        val data: Raw,
    ) : CallEnd, Ordered {
        override val end: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Timeout(
        override val call: Long,
        val said: String,
        val detail: String,
    ) : CallEnd, Ordered {
        override val end: String get() = "timeout"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Cancelled(
        override val call: Long,
        val said: String,
        val detail: String,
    ) : CallEnd, Ordered {
        override val end: String get() = "cancelled"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Down(
        override val call: Long,
    ) : CallEnd, Ordered {
        override val end: String get() = "down"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unsure(
        override val call: Long,
        val said: String,
        val detail: String,
    ) : CallEnd, Ordered {
        override val end: String get() = "unsure"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unreadable(
        override val call: Long,
        val detail: String,
    ) : CallEnd, Ordered {
        override val end: String get() = "unreadable"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<CallEnd> =
            tagged<CallEnd>(
                "end",
                listOf(
                Variant("ok", CallEnd.Ok::class.java, obj(
                        listOf(
                        Field("end", { tag("ok") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        Field("data", { RawJson }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Ok(a[1] as Long, a[2] as Raw) },
                        { v -> arrayOf("ok", v.call, v.data) },
                    )),
                Variant("failed", CallEnd.Failed::class.java, obj(
                        listOf(
                        Field("end", { tag("failed") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        Field("code", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        Field("data", { RawJson }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Failed(a[1] as Long, a[2] as String, a[3] as String, a[4] as String, a[5] as Raw) },
                        { v -> arrayOf("failed", v.call, v.code, v.said, v.detail, v.data) },
                    )),
                Variant("timeout", CallEnd.Timeout::class.java, obj(
                        listOf(
                        Field("end", { tag("timeout") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Timeout(a[1] as Long, a[2] as String, a[3] as String) },
                        { v -> arrayOf("timeout", v.call, v.said, v.detail) },
                    )),
                Variant("cancelled", CallEnd.Cancelled::class.java, obj(
                        listOf(
                        Field("end", { tag("cancelled") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Cancelled(a[1] as Long, a[2] as String, a[3] as String) },
                        { v -> arrayOf("cancelled", v.call, v.said, v.detail) },
                    )),
                Variant("down", CallEnd.Down::class.java, obj(
                        listOf(
                        Field("end", { tag("down") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Down(a[1] as Long) },
                        { v -> arrayOf("down", v.call) },
                    )),
                Variant("unsure", CallEnd.Unsure::class.java, obj(
                        listOf(
                        Field("end", { tag("unsure") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Unsure(a[1] as Long, a[2] as String, a[3] as String) },
                        { v -> arrayOf("unsure", v.call, v.said, v.detail) },
                    )),
                Variant("unreadable", CallEnd.Unreadable::class.java, obj(
                        listOf(
                        Field("end", { tag("unreadable") }, optional = false, nullable = false),
                        Field("call", { Lng }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CallEnd.Unreadable(a[1] as Long, a[2] as String) },
                        { v -> arrayOf("unreadable", v.call, v.detail) },
                    )),
                ),
            )
    }
}

sealed interface CanClose {
    /** 判别格（`can`）那个词。 */
    val can: String

    data object Quiet : CanClose {
        override val can: String get() = "quiet"
    }
    data object Menu : CanClose {
        override val can: String get() = "menu"
    }
    @Suppress("UNCHECKED_CAST")
    data class No(
        val why: String,
    ) : CanClose, Ordered {
        override val can: String get() = "no"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<CanClose> =
            tagged<CanClose>(
                "can",
                listOf(
                Variant("quiet", CanClose.Quiet::class.java, obj(
                        listOf(
                        Field("can", { tag("quiet") }, optional = false, nullable = false),
                        ),
                        { CanClose.Quiet },
                        { arrayOf("quiet") },
                    )),
                Variant("menu", CanClose.Menu::class.java, obj(
                        listOf(
                        Field("can", { tag("menu") }, optional = false, nullable = false),
                        ),
                        { CanClose.Menu },
                        { arrayOf("menu") },
                    )),
                Variant("no", CanClose.No::class.java, obj(
                        listOf(
                        Field("can", { tag("no") }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CanClose.No(a[1] as String) },
                        { v -> arrayOf("no", v.why) },
                    )),
                ),
            )
    }
}

sealed interface CanSay {
    /** 判别格（`can`）那个词。 */
    val can: String

    @Suppress("UNCHECKED_CAST")
    data class Yes(
        val hint: String,
    ) : CanSay, Ordered {
        override val can: String get() = "yes"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class No(
        val why: String,
    ) : CanSay, Ordered {
        override val can: String get() = "no"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<CanSay> =
            tagged<CanSay>(
                "can",
                listOf(
                Variant("yes", CanSay.Yes::class.java, obj(
                        listOf(
                        Field("can", { tag("yes") }, optional = false, nullable = false),
                        Field("hint", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CanSay.Yes(a[1] as String) },
                        { v -> arrayOf("yes", v.hint) },
                    )),
                Variant("no", CanSay.No::class.java, obj(
                        listOf(
                        Field("can", { tag("no") }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CanSay.No(a[1] as String) },
                        { v -> arrayOf("no", v.why) },
                    )),
                ),
            )
    }
}

sealed interface CanView {
    /** 判别格（`can`）那个词。 */
    val can: String

    @Suppress("UNCHECKED_CAST")
    data class Yes(
        val said: String,
        val open: TermOpen,
    ) : CanView, Ordered {
        override val can: String get() = "yes"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class No(
        val why: String,
    ) : CanView, Ordered {
        override val can: String get() = "no"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<CanView> =
            tagged<CanView>(
                "can",
                listOf(
                Variant("yes", CanView.Yes::class.java, obj(
                        listOf(
                        Field("can", { tag("yes") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("open", { TermOpen.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> CanView.Yes(a[1] as String, a[2] as TermOpen) },
                        { v -> arrayOf("yes", v.said, v.open) },
                    )),
                Variant("no", CanView.No::class.java, obj(
                        listOf(
                        Field("can", { tag("no") }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CanView.No(a[1] as String) },
                        { v -> arrayOf("no", v.why) },
                    )),
                ),
            )
    }
}

sealed interface CaptureEnd {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Exited(
        val code: Int,
    ) : CaptureEnd, Ordered {
        override val kind: String get() = "exited"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Signaled(
        val signal: String,
    ) : CaptureEnd, Ordered {
        override val kind: String get() = "signaled"
        override var wireOrder: IntArray? = null
    }
    data object ClosedBare : CaptureEnd {
        override val kind: String get() = "closed_bare"
    }
    data object Dropped : CaptureEnd {
        override val kind: String get() = "dropped"
    }

    companion object {
        val ADAPTER: JsonAdapter<CaptureEnd> =
            tagged<CaptureEnd>(
                "kind",
                listOf(
                Variant("exited", CaptureEnd.Exited::class.java, obj(
                        listOf(
                        Field("kind", { tag("exited") }, optional = false, nullable = false),
                        Field("code", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> CaptureEnd.Exited(a[1] as Int) },
                        { v -> arrayOf("exited", v.code) },
                    )),
                Variant("signaled", CaptureEnd.Signaled::class.java, obj(
                        listOf(
                        Field("kind", { tag("signaled") }, optional = false, nullable = false),
                        Field("signal", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CaptureEnd.Signaled(a[1] as String) },
                        { v -> arrayOf("signaled", v.signal) },
                    )),
                Variant("closed_bare", CaptureEnd.ClosedBare::class.java, obj(
                        listOf(
                        Field("kind", { tag("closed_bare") }, optional = false, nullable = false),
                        ),
                        { CaptureEnd.ClosedBare },
                        { arrayOf("closed_bare") },
                    )),
                Variant("dropped", CaptureEnd.Dropped::class.java, obj(
                        listOf(
                        Field("kind", { tag("dropped") }, optional = false, nullable = false),
                        ),
                        { CaptureEnd.Dropped },
                        { arrayOf("dropped") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class CaptureOpts(
    val maxBytes: Long,
    val abortMarker: String?,
    val stdin: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<CaptureOpts> = obj(
            listOf(
            Field("max_bytes", { Lng }, optional = false, nullable = false),
            Field("abort_marker", { opt(Str) }, optional = false, nullable = true),
            Field("stdin", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> CaptureOpts(a[0] as Long, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.maxBytes, v.abortMarker, v.stdin) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Captured(
    val stdout: String,
    val stderr: String,
    val ended: CaptureEnd,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Captured> = obj(
            listOf(
            Field("stdout", { Str }, optional = false, nullable = false),
            Field("stderr", { Str }, optional = false, nullable = false),
            Field("ended", { CaptureEnd.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Captured(a[0] as String, a[1] as String, a[2] as CaptureEnd) },
            { v -> arrayOf(v.stdout, v.stderr, v.ended) },
        )
    }
}

sealed interface CellState {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class Ready(
        val alt: Alt,
    ) : CellState, Ordered {
        override val t: String get() = "ready"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Pending(
        val note: String,
    ) : CellState, Ordered {
        override val t: String get() = "pending"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val said: com.ccmonitor.mobile.core.wire.gen.Failed,
        val note: String,
    ) : CellState, Ordered {
        override val t: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    data object Same : CellState {
        override val t: String get() = "same"
    }

    companion object {
        val ADAPTER: JsonAdapter<CellState> =
            tagged<CellState>(
                "t",
                listOf(
                Variant("ready", CellState.Ready::class.java, obj(
                        listOf(
                        Field("t", { tag("ready") }, optional = false, nullable = false),
                        Field("alt", { Alt.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> CellState.Ready(a[1] as Alt) },
                        { v -> arrayOf("ready", v.alt) },
                    )),
                Variant("pending", CellState.Pending::class.java, obj(
                        listOf(
                        Field("t", { tag("pending") }, optional = false, nullable = false),
                        Field("note", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CellState.Pending(a[1] as String) },
                        { v -> arrayOf("pending", v.note) },
                    )),
                Variant("failed", CellState.Failed::class.java, obj(
                        listOf(
                        Field("t", { tag("failed") }, optional = false, nullable = false),
                        Field("said", { com.ccmonitor.mobile.core.wire.gen.Failed.ADAPTER }, optional = false, nullable = false),
                        Field("note", { Str }, optional = false, nullable = false),
                        ),
                        { a -> CellState.Failed(a[1] as com.ccmonitor.mobile.core.wire.gen.Failed, a[2] as String) },
                        { v -> arrayOf("failed", v.said, v.note) },
                    )),
                Variant("same", CellState.Same::class.java, obj(
                        listOf(
                        Field("t", { tag("same") }, optional = false, nullable = false),
                        ),
                        { CellState.Same },
                        { arrayOf("same") },
                    )),
                ),
            )
    }
}

sealed interface Changed {
    /** 判别格（`topic`）那个词。 */
    val topic: String

    data object Accounts : Changed {
        override val topic: String get() = "accounts"
    }
    data object Profiles : Changed {
        override val topic: String get() = "profiles"
    }
    @Suppress("UNCHECKED_CAST")
    data class Quota(
        val body: QuotaRead? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "quota"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Rotation(
        val key: String,
    ) : Changed, Ordered {
        override val topic: String get() = "rotation"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class RotationStrategies(
        val body: RotationStrategiesReply? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "rotation_strategies"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Plan(
        val key: String,
        val rev: String? = null,
        val body: PlanNeeds? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "plan"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Tasks(
        val key: String,
        val body: TasksList? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "tasks"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Needs(
        val key: String? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "needs"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Login(
        val key: String,
        val body: SignInState? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "login"
        override var wireOrder: IntArray? = null
    }
    data object Machines : Changed {
        override val topic: String get() = "machines"
    }
    @Suppress("UNCHECKED_CAST")
    data class Machine(
        val key: String,
        val body: MachineState? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "machine"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Empty(
        val body: FleetLines? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "empty"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class SessionHidden(
        val key: String,
        val body: HiddenNow? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "session_hidden"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class FilesDir(
        val key: String,
    ) : Changed, Ordered {
        override val topic: String get() = "files_dir"
        override var wireOrder: IntArray? = null
    }
    data object HistoryList : Changed {
        override val topic: String get() = "history_list"
    }
    data object Groups : Changed {
        override val topic: String get() = "groups"
    }
    @Suppress("UNCHECKED_CAST")
    data class SessionQueue(
        val key: String,
        val body: QueueList? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "session_queue"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Attach(
        val key: String,
        val body: AttachDraftShown? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "attach"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Outbox(
        val key: String,
        val body: OutboxShown? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "outbox"
        override var wireOrder: IntArray? = null
    }
    data object Screens : Changed {
        override val topic: String get() = "screens"
    }
    @Suppress("UNCHECKED_CAST")
    data class Translate(
        val key: String,
        val body: TranslateNow? = null,
    ) : Changed, Ordered {
        override val topic: String get() = "translate"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<Changed> =
            tagged<Changed>(
                "topic",
                listOf(
                Variant("accounts", Changed.Accounts::class.java, obj(
                        listOf(
                        Field("topic", { tag("accounts") }, optional = false, nullable = false),
                        ),
                        { Changed.Accounts },
                        { arrayOf("accounts") },
                    )),
                Variant("profiles", Changed.Profiles::class.java, obj(
                        listOf(
                        Field("topic", { tag("profiles") }, optional = false, nullable = false),
                        ),
                        { Changed.Profiles },
                        { arrayOf("profiles") },
                    )),
                Variant("quota", Changed.Quota::class.java, obj(
                        listOf(
                        Field("topic", { tag("quota") }, optional = false, nullable = false),
                        Field("body", { opt(QuotaRead.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Quota(a[1] as QuotaRead?) },
                        { v -> arrayOf("quota", v.body) },
                    )),
                Variant("rotation", Changed.Rotation::class.java, obj(
                        listOf(
                        Field("topic", { tag("rotation") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Changed.Rotation(a[1] as String) },
                        { v -> arrayOf("rotation", v.key) },
                    )),
                Variant("rotation_strategies", Changed.RotationStrategies::class.java, obj(
                        listOf(
                        Field("topic", { tag("rotation_strategies") }, optional = false, nullable = false),
                        Field("body", { opt(RotationStrategiesReply.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.RotationStrategies(a[1] as RotationStrategiesReply?) },
                        { v -> arrayOf("rotation_strategies", v.body) },
                    )),
                Variant("plan", Changed.Plan::class.java, obj(
                        listOf(
                        Field("topic", { tag("plan") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("rev", { opt(Str) }, optional = true, nullable = true),
                        Field("body", { opt(PlanNeeds.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Plan(a[1] as String, a[2] as String?, a[3] as PlanNeeds?) },
                        { v -> arrayOf("plan", v.key, v.rev, v.body) },
                    )),
                Variant("tasks", Changed.Tasks::class.java, obj(
                        listOf(
                        Field("topic", { tag("tasks") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(TasksList.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Tasks(a[1] as String, a[2] as TasksList?) },
                        { v -> arrayOf("tasks", v.key, v.body) },
                    )),
                Variant("needs", Changed.Needs::class.java, obj(
                        listOf(
                        Field("topic", { tag("needs") }, optional = false, nullable = false),
                        Field("key", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Needs(a[1] as String?) },
                        { v -> arrayOf("needs", v.key) },
                    )),
                Variant("login", Changed.Login::class.java, obj(
                        listOf(
                        Field("topic", { tag("login") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(SignInState.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Login(a[1] as String, a[2] as SignInState?) },
                        { v -> arrayOf("login", v.key, v.body) },
                    )),
                Variant("machines", Changed.Machines::class.java, obj(
                        listOf(
                        Field("topic", { tag("machines") }, optional = false, nullable = false),
                        ),
                        { Changed.Machines },
                        { arrayOf("machines") },
                    )),
                Variant("machine", Changed.Machine::class.java, obj(
                        listOf(
                        Field("topic", { tag("machine") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(MachineState.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Machine(a[1] as String, a[2] as MachineState?) },
                        { v -> arrayOf("machine", v.key, v.body) },
                    )),
                Variant("empty", Changed.Empty::class.java, obj(
                        listOf(
                        Field("topic", { tag("empty") }, optional = false, nullable = false),
                        Field("body", { opt(FleetLines.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Empty(a[1] as FleetLines?) },
                        { v -> arrayOf("empty", v.body) },
                    )),
                Variant("session_hidden", Changed.SessionHidden::class.java, obj(
                        listOf(
                        Field("topic", { tag("session_hidden") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(HiddenNow.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.SessionHidden(a[1] as String, a[2] as HiddenNow?) },
                        { v -> arrayOf("session_hidden", v.key, v.body) },
                    )),
                Variant("files_dir", Changed.FilesDir::class.java, obj(
                        listOf(
                        Field("topic", { tag("files_dir") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Changed.FilesDir(a[1] as String) },
                        { v -> arrayOf("files_dir", v.key) },
                    )),
                Variant("history_list", Changed.HistoryList::class.java, obj(
                        listOf(
                        Field("topic", { tag("history_list") }, optional = false, nullable = false),
                        ),
                        { Changed.HistoryList },
                        { arrayOf("history_list") },
                    )),
                Variant("groups", Changed.Groups::class.java, obj(
                        listOf(
                        Field("topic", { tag("groups") }, optional = false, nullable = false),
                        ),
                        { Changed.Groups },
                        { arrayOf("groups") },
                    )),
                Variant("session_queue", Changed.SessionQueue::class.java, obj(
                        listOf(
                        Field("topic", { tag("session_queue") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(QueueList.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.SessionQueue(a[1] as String, a[2] as QueueList?) },
                        { v -> arrayOf("session_queue", v.key, v.body) },
                    )),
                Variant("attach", Changed.Attach::class.java, obj(
                        listOf(
                        Field("topic", { tag("attach") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(AttachDraftShown.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Attach(a[1] as String, a[2] as AttachDraftShown?) },
                        { v -> arrayOf("attach", v.key, v.body) },
                    )),
                Variant("outbox", Changed.Outbox::class.java, obj(
                        listOf(
                        Field("topic", { tag("outbox") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(OutboxShown.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Outbox(a[1] as String, a[2] as OutboxShown?) },
                        { v -> arrayOf("outbox", v.key, v.body) },
                    )),
                Variant("screens", Changed.Screens::class.java, obj(
                        listOf(
                        Field("topic", { tag("screens") }, optional = false, nullable = false),
                        ),
                        { Changed.Screens },
                        { arrayOf("screens") },
                    )),
                Variant("translate", Changed.Translate::class.java, obj(
                        listOf(
                        Field("topic", { tag("translate") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("body", { opt(TranslateNow.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Changed.Translate(a[1] as String, a[2] as TranslateNow?) },
                        { v -> arrayOf("translate", v.key, v.body) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChatsColumn(
    val sections: List<ColumnSection>,
    val groups: List<ColumnAt>,
    val asks: List<ColumnAsks>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChatsColumn> = obj(
            listOf(
            Field("sections", { arr(ColumnSection.ADAPTER) }, optional = false, nullable = false),
            Field("groups", { arr(ColumnAt.ADAPTER) }, optional = false, nullable = false),
            Field("asks", { arr(ColumnAsks.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ChatsColumn(a[0] as List<ColumnSection>, a[1] as List<ColumnAt>, a[2] as List<ColumnAsks>) },
            { v -> arrayOf(v.sections, v.groups, v.asks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ChatsColumnAsk(
    val hosts: List<ColumnHost>,
    val forks: List<ColumnFork>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ChatsColumnAsk> = obj(
            listOf(
            Field("hosts", { arr(ColumnHost.ADAPTER) }, optional = false, nullable = false),
            Field("forks", { arr(ColumnFork.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ChatsColumnAsk(a[0] as List<ColumnHost>, a[1] as List<ColumnFork>) },
            { v -> arrayOf(v.hosts, v.forks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ClashChoice(
    val decide: Decide,
    val label: String,
    val pick: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ClashChoice> = obj(
            listOf(
            Field("decide", { Decide.ADAPTER }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("pick", { Str }, optional = false, nullable = false),
            ),
            { a -> ClashChoice(a[0] as Decide, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.decide, v.label, v.pick) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ClashRow(
    val key: String,
    val name: String,
    val meta: String,
    val choices: List<ClashChoice>,
    val there: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ClashRow> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("meta", { Str }, optional = false, nullable = false),
            Field("choices", { arr(ClashChoice.ADAPTER) }, optional = false, nullable = false),
            Field("there", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ClashRow(a[0] as String, a[1] as String, a[2] as String, a[3] as List<ClashChoice>, a[4] as String?) },
            { v -> arrayOf(v.key, v.name, v.meta, v.choices, v.there) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnAsks(
    val rows: List<String>,
    val unlisted: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnAsks> = obj(
            listOf(
            Field("rows", { arr(Str) }, optional = false, nullable = false),
            Field("unlisted", { Str }, optional = false, nullable = false),
            ),
            { a -> ColumnAsks(a[0] as List<String>, a[1] as String) },
            { v -> arrayOf(v.rows, v.unlisted) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnAt(
    val host: Int,
    val at: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnAt> = obj(
            listOf(
            Field("host", { Int32 }, optional = false, nullable = false),
            Field("at", { Int32 }, optional = false, nullable = false),
            ),
            { a -> ColumnAt(a[0] as Int, a[1] as Int) },
            { v -> arrayOf(v.host, v.at) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnFork(
    val host: Int,
    val sid: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnFork> = obj(
            listOf(
            Field("host", { Int32 }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            ),
            { a -> ColumnFork(a[0] as Int, a[1] as String) },
            { v -> arrayOf(v.host, v.sid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnHost(
    val label: String,
    val rows: List<ColumnRow>,
    val groups: List<Long>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnHost> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("rows", { arr(ColumnRow.ADAPTER) }, optional = false, nullable = false),
            Field("groups", { arr(Lng) }, optional = false, nullable = false),
            ),
            { a -> ColumnHost(a[0] as String, a[1] as List<ColumnRow>, a[2] as List<Long>) },
            { v -> arrayOf(v.label, v.rows, v.groups) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnLine(
    val host: Int,
    val at: Int,
    val child: Boolean,
    val forks: Int,
    val forksOpen: Boolean,
    val orphan: Boolean,
    val forksText: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnLine> = obj(
            listOf(
            Field("host", { Int32 }, optional = false, nullable = false),
            Field("at", { Int32 }, optional = false, nullable = false),
            Field("child", { Bool }, optional = false, nullable = false),
            Field("forks", { Int32 }, optional = false, nullable = false),
            Field("forksOpen", { Bool }, optional = false, nullable = false),
            Field("orphan", { Bool }, optional = false, nullable = false),
            Field("forksText", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ColumnLine(a[0] as Int, a[1] as Int, a[2] as Boolean, a[3] as Int, a[4] as Boolean, a[5] as Boolean, a[6] as String?) },
            { v -> arrayOf(v.host, v.at, v.child, v.forks, v.forksOpen, v.orphan, v.forksText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnRow(
    val at: Long,
    val section: String?,
    val placed: Boolean,
    val sid: String,
    val parent: String?,
    val delete: CanDelete,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnRow> = obj(
            listOf(
            Field("at", { Lng }, optional = false, nullable = false),
            Field("section", { opt(Str) }, optional = false, nullable = true),
            Field("placed", { Bool }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("parent", { opt(Str) }, optional = false, nullable = true),
            Field("delete", { CanDelete.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ColumnRow(a[0] as Long, a[1] as String?, a[2] as Boolean, a[3] as String, a[4] as String?, a[5] as CanDelete) },
            { v -> arrayOf(v.at, v.section, v.placed, v.sid, v.parent, v.delete) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ColumnSection(
    val title: String?,
    val rows: List<ColumnLine>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ColumnSection> = obj(
            listOf(
            Field("title", { opt(Str) }, optional = false, nullable = true),
            Field("rows", { arr(ColumnLine.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ColumnSection(a[0] as String?, a[1] as List<ColumnLine>) },
            { v -> arrayOf(v.title, v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ComposeRowHit(
    val p0: Long,
    val p1: Long,
) {
    companion object {
        val ADAPTER: JsonAdapter<ComposeRowHit> = tuple(
            listOf({ Lng }, { Lng }),
            { a -> ComposeRowHit(a[0] as Long, a[1] as Long) },
            { v -> arrayOf(v.p0, v.p1) },
        )
    }
}

sealed interface ConfigEdit {
    /** 判别格（`op`）那个词。 */
    val op: String

    val path: List<String>

    @Suppress("UNCHECKED_CAST")
    data class Set(
        override val path: List<String>,
        val value: Raw,
    ) : ConfigEdit, Ordered {
        override val op: String get() = "set"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Remove(
        override val path: List<String>,
    ) : ConfigEdit, Ordered {
        override val op: String get() = "remove"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ConfigEdit> =
            tagged<ConfigEdit>(
                "op",
                listOf(
                Variant("set", ConfigEdit.Set::class.java, obj(
                        listOf(
                        Field("op", { tag("set") }, optional = false, nullable = false),
                        Field("path", { arr(Str) }, optional = false, nullable = false),
                        Field("value", { RawJson }, optional = false, nullable = false),
                        ),
                        { a -> ConfigEdit.Set(a[1] as List<String>, a[2] as Raw) },
                        { v -> arrayOf("set", v.path, v.value) },
                    )),
                Variant("remove", ConfigEdit.Remove::class.java, obj(
                        listOf(
                        Field("op", { tag("remove") }, optional = false, nullable = false),
                        Field("path", { arr(Str) }, optional = false, nullable = false),
                        ),
                        { a -> ConfigEdit.Remove(a[1] as List<String>) },
                        { v -> arrayOf("remove", v.path) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ConfigHost(
    val alias: String,
    val hostName: String,
    val port: Int?,
    val user: String?,
    val identityFile: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ConfigHost> = obj(
            listOf(
            Field("alias", { Str }, optional = false, nullable = false),
            Field("host_name", { Str }, optional = false, nullable = false),
            Field("port", { opt(Int32) }, optional = false, nullable = true),
            Field("user", { opt(Str) }, optional = false, nullable = true),
            Field("identity_file", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ConfigHost(a[0] as String, a[1] as String, a[2] as Int?, a[3] as String?, a[4] as String?) },
            { v -> arrayOf(v.alias, v.hostName, v.port, v.user, v.identityFile) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ConnTestResult(
    val backendHello: String?,
    val backendGaps: List<GapCount>,
    val detail: String?,
    val hostKeyUnknown: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ConnTestResult> = obj(
            listOf(
            Field("backendHello", { opt(Str) }, optional = false, nullable = true),
            Field("backendGaps", { arr(GapCount.ADAPTER) }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            Field("hostKeyUnknown", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ConnTestResult(a[0] as String?, a[1] as List<GapCount>, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.backendHello, v.backendGaps, v.detail, v.hostKeyUnknown) },
        )
    }
}

sealed interface DeployEnd {
    /** 判别格（`end`）那个词。 */
    val end: String

    @Suppress("UNCHECKED_CAST")
    data class Done(
        val text: String,
    ) : DeployEnd, Ordered {
        override val end: String get() = "done"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val code: String,
        val said: String,
        val detail: String,
        val data: Raw? = null,
    ) : DeployEnd, Ordered {
        override val end: String get() = "failed"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<DeployEnd> =
            tagged<DeployEnd>(
                "end",
                listOf(
                Variant("done", DeployEnd.Done::class.java, obj(
                        listOf(
                        Field("end", { tag("done") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        ),
                        { a -> DeployEnd.Done(a[1] as String) },
                        { v -> arrayOf("done", v.text) },
                    )),
                Variant("failed", DeployEnd.Failed::class.java, obj(
                        listOf(
                        Field("end", { tag("failed") }, optional = false, nullable = false),
                        Field("code", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        Field("data", { opt(RawJson) }, optional = true, nullable = true),
                        ),
                        { a -> DeployEnd.Failed(a[1] as String, a[2] as String, a[3] as String, a[4] as Raw?) },
                        { v -> arrayOf("failed", v.code, v.said, v.detail, v.data) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class DiagnosticsConfig(
    val logEnabled: Boolean,
    val logLevel: String,
    val errorToast: Boolean,
    val maxFiles: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DiagnosticsConfig> = obj(
            listOf(
            Field("log_enabled", { Bool }, optional = false, nullable = false),
            Field("log_level", { Str }, optional = false, nullable = false),
            Field("error_toast", { Bool }, optional = false, nullable = false),
            Field("max_files", { Lng }, optional = false, nullable = false),
            ),
            { a -> DiagnosticsConfig(a[0] as Boolean, a[1] as String, a[2] as Boolean, a[3] as Long) },
            { v -> arrayOf(v.logEnabled, v.logLevel, v.errorToast, v.maxFiles) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class DialAck(
    val ok: Boolean,
    val said: String?,
    val detail: String? = null,
    val fingerprint: String?,
    val keyType: String? = null,
    val expectedFingerprint: String? = null,
    val unreached: Boolean,
    val hostKeyUnknown: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DialAck> = obj(
            listOf(
            Field("ok", { Bool }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = true, nullable = true),
            Field("fingerprint", { opt(Str) }, optional = false, nullable = true),
            Field("key_type", { opt(Str) }, optional = true, nullable = true),
            Field("expected_fingerprint", { opt(Str) }, optional = true, nullable = true),
            Field("unreached", { Bool }, optional = false, nullable = false),
            Field("host_key_unknown", { Bool }, optional = false, nullable = false),
            ),
            { a -> DialAck(a[0] as Boolean, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as String?, a[6] as Boolean, a[7] as Boolean) },
            { v -> arrayOf(v.ok, v.said, v.detail, v.fingerprint, v.keyType, v.expectedFingerprint, v.unreached, v.hostKeyUnknown) },
        )
    }
}

sealed interface DialPlan {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Ready(
        val request: DialRequest,
    ) : DialPlan, Ordered {
        override val kind: String get() = "ready"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Refused(
        val said: String,
        val detail: String?,
    ) : DialPlan, Ordered {
        override val kind: String get() = "refused"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<DialPlan> =
            tagged<DialPlan>(
                "kind",
                listOf(
                Variant("ready", DialPlan.Ready::class.java, obj(
                        listOf(
                        Field("kind", { tag("ready") }, optional = false, nullable = false),
                        Field("request", { DialRequest.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> DialPlan.Ready(a[1] as DialRequest) },
                        { v -> arrayOf("ready", v.request) },
                    )),
                Variant("refused", DialPlan.Refused::class.java, obj(
                        listOf(
                        Field("kind", { tag("refused") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> DialPlan.Refused(a[1] as String, a[2] as String?) },
                        { v -> arrayOf("refused", v.said, v.detail) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class DialRequest(
    val host: String,
    val port: Int,
    val user: String,
    val keyPath: String?,
    val command: String,
    val endpoints: List<Endpoint>,
    val jump: JumpHop?,
    val use: DialUse,
    val capture: CaptureOpts?,
    val forward: ForwardSpec?,
    val pty: PtyOpts?,
    val stages: Boolean,
    val probe: Boolean,
    val agentSock: String?,
    val progress: Boolean,
    val confirmedHostKey: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<DialRequest> = obj(
            listOf(
            Field("host", { Str }, optional = false, nullable = false),
            Field("port", { Int32 }, optional = false, nullable = false),
            Field("user", { Str }, optional = false, nullable = false),
            Field("key_path", { opt(Str) }, optional = false, nullable = true),
            Field("command", { Str }, optional = false, nullable = false),
            Field("endpoints", { arr(Endpoint.ADAPTER) }, optional = false, nullable = false),
            Field("jump", { opt(JumpHop.ADAPTER) }, optional = false, nullable = true),
            Field("use", { DialUse.ADAPTER }, optional = false, nullable = false),
            Field("capture", { opt(CaptureOpts.ADAPTER) }, optional = false, nullable = true),
            Field("forward", { opt(ForwardSpec.ADAPTER) }, optional = false, nullable = true),
            Field("pty", { opt(PtyOpts.ADAPTER) }, optional = false, nullable = true),
            Field("stages", { Bool }, optional = false, nullable = false),
            Field("probe", { Bool }, optional = false, nullable = false),
            Field("agent_sock", { opt(Str) }, optional = false, nullable = true),
            Field("progress", { Bool }, optional = false, nullable = false),
            Field("confirmed_host_key", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> DialRequest(a[0] as String, a[1] as Int, a[2] as String, a[3] as String?, a[4] as String, a[5] as List<Endpoint>, a[6] as JumpHop?, a[7] as DialUse, a[8] as CaptureOpts?, a[9] as ForwardSpec?, a[10] as PtyOpts?, a[11] as Boolean, a[12] as Boolean, a[13] as String?, a[14] as Boolean, a[15] as String?) },
            { v -> arrayOf(v.host, v.port, v.user, v.keyPath, v.command, v.endpoints, v.jump, v.use, v.capture, v.forward, v.pty, v.stages, v.probe, v.agentSock, v.progress, v.confirmedHostKey) },
        )
    }
}

enum class DialUse(val wire: String) {
    STREAM("stream"),
    CAPTURE("capture"),
    FORWARD("forward"),
    SHELL("shell"),
    HOLD("hold"),
    PICTURE("picture"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<DialUse> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Doc(
    val blocks: List<MdBlock>,
    val segs: List<Int>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Doc> = obj(
            listOf(
            Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
            Field("segs", { arr(Int32) }, optional = false, nullable = false),
            ),
            { a -> Doc(a[0] as List<MdBlock>, a[1] as List<Int>) },
            { v -> arrayOf(v.blocks, v.segs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Endpoint(
    val host: String,
    val port: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Endpoint> = obj(
            listOf(
            Field("host", { Str }, optional = false, nullable = false),
            Field("port", { Int32 }, optional = false, nullable = false),
            ),
            { a -> Endpoint(a[0] as String, a[1] as Int) },
            { v -> arrayOf(v.host, v.port) },
        )
    }
}

enum class EnvTier(val wire: String) {
    APP_INSTALLS("AppInstalls"),
    APP_SHIPS_NO_INSTALLER_YET("AppShipsNoInstallerYet"),
    USER_INSTALLS_WE_PROMPT("UserInstallsWePrompt"),
    APP_ONLY_CHECKS("AppOnlyChecks"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<EnvTier> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FactsClock(
    val text: String,
    val from: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FactsClock> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("from", { U64 }, optional = false, nullable = false),
            ),
            { a -> FactsClock(a[0] as String, a[1] as Long) },
            { v -> arrayOf(v.text, v.from) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Failed(
    val code: String,
    val said: String,
    val detail: String,
    val data: Raw? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Failed> = obj(
            listOf(
            Field("code", { Str }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("detail", { Str }, optional = false, nullable = false),
            Field("data", { opt(RawJson) }, optional = true, nullable = true),
            ),
            { a -> Failed(a[0] as String, a[1] as String, a[2] as String, a[3] as Raw?) },
            { v -> arrayOf(v.code, v.said, v.detail, v.data) },
        )
    }
}

sealed interface FeatureOn {
    /** 判别格（`state`）那个词。 */
    val state: String

    data object On : FeatureOn {
        override val state: String get() = "on"
    }
    data object Off : FeatureOn {
        override val state: String get() = "off"
    }
    @Suppress("UNCHECKED_CAST")
    data class Gap(
        val code: String,
    ) : FeatureOn, Ordered {
        override val state: String get() = "gap"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<FeatureOn> =
            tagged<FeatureOn>(
                "state",
                listOf(
                Variant("on", FeatureOn.On::class.java, obj(
                        listOf(
                        Field("state", { tag("on") }, optional = false, nullable = false),
                        ),
                        { FeatureOn.On },
                        { arrayOf("on") },
                    )),
                Variant("off", FeatureOn.Off::class.java, obj(
                        listOf(
                        Field("state", { tag("off") }, optional = false, nullable = false),
                        ),
                        { FeatureOn.Off },
                        { arrayOf("off") },
                    )),
                Variant("gap", FeatureOn.Gap::class.java, obj(
                        listOf(
                        Field("state", { tag("gap") }, optional = false, nullable = false),
                        Field("code", { Str }, optional = false, nullable = false),
                        ),
                        { a -> FeatureOn.Gap(a[1] as String) },
                        { v -> arrayOf("gap", v.code) },
                    )),
                ),
            )
    }
}

sealed interface FeatureState {
    /** 判别格（`state`）那个词。 */
    val state: String

    val name: String

    val tier: Tier

    val needs: List<String>

    val next: Boolean?

    val title: String?

    @Suppress("UNCHECKED_CAST")
    data class On(
        override val name: String,
        override val tier: Tier,
        override val needs: List<String>,
        override val next: Boolean? = null,
        override val title: String? = null,
    ) : FeatureState, Ordered {
        override val state: String get() = "on"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Off(
        override val name: String,
        override val tier: Tier,
        override val needs: List<String>,
        override val next: Boolean? = null,
        override val title: String? = null,
    ) : FeatureState, Ordered {
        override val state: String get() = "off"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Gap(
        override val name: String,
        override val tier: Tier,
        override val needs: List<String>,
        override val next: Boolean? = null,
        override val title: String? = null,
        val code: String,
    ) : FeatureState, Ordered {
        override val state: String get() = "gap"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<FeatureState> =
            tagged<FeatureState>(
                "state",
                listOf(
                Variant("on", FeatureState.On::class.java, obj(
                        listOf(
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("tier", { Tier.ADAPTER }, optional = false, nullable = false),
                        Field("needs", { arr(Str) }, optional = false, nullable = false),
                        Field("next", { opt(Bool) }, optional = true, nullable = true),
                        Field("title", { opt(Str) }, optional = true, nullable = true),
                        Field("state", { tag("on") }, optional = false, nullable = false),
                        ),
                        { a -> FeatureState.On(a[0] as String, a[1] as Tier, a[2] as List<String>, a[3] as Boolean?, a[4] as String?) },
                        { v -> arrayOf(v.name, v.tier, v.needs, v.next, v.title, "on") },
                    )),
                Variant("off", FeatureState.Off::class.java, obj(
                        listOf(
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("tier", { Tier.ADAPTER }, optional = false, nullable = false),
                        Field("needs", { arr(Str) }, optional = false, nullable = false),
                        Field("next", { opt(Bool) }, optional = true, nullable = true),
                        Field("title", { opt(Str) }, optional = true, nullable = true),
                        Field("state", { tag("off") }, optional = false, nullable = false),
                        ),
                        { a -> FeatureState.Off(a[0] as String, a[1] as Tier, a[2] as List<String>, a[3] as Boolean?, a[4] as String?) },
                        { v -> arrayOf(v.name, v.tier, v.needs, v.next, v.title, "off") },
                    )),
                Variant("gap", FeatureState.Gap::class.java, obj(
                        listOf(
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("tier", { Tier.ADAPTER }, optional = false, nullable = false),
                        Field("needs", { arr(Str) }, optional = false, nullable = false),
                        Field("next", { opt(Bool) }, optional = true, nullable = true),
                        Field("title", { opt(Str) }, optional = true, nullable = true),
                        Field("state", { tag("gap") }, optional = false, nullable = false),
                        Field("code", { Str }, optional = false, nullable = false),
                        ),
                        { a -> FeatureState.Gap(a[0] as String, a[1] as Tier, a[2] as List<String>, a[3] as Boolean?, a[4] as String?, a[6] as String) },
                        { v -> arrayOf(v.name, v.tier, v.needs, v.next, v.title, "gap", v.code) },
                    )),
                ),
            )
    }
}

enum class FileChange(val wire: String) {
    GONE("gone"),
    TRUNCATED("truncated"),
    REWRITTEN("rewritten"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FileChange> = enumOf(entries) { it.wire }
    }
}

enum class FileClass(val wire: String) {
    FOLDER("folder"),
    TEXT("text"),
    CODE("code"),
    IMAGE("image"),
    ARCHIVE("archive"),
    PDF("pdf"),
    LINK("link"),
    OTHER("other"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FileClass> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class FilesFindHitMarks(
    val p0: Long,
    val p1: Long,
) {
    companion object {
        val ADAPTER: JsonAdapter<FilesFindHitMarks> = tuple(
            listOf({ Lng }, { Lng }),
            { a -> FilesFindHitMarks(a[0] as Long, a[1] as Long) },
            { v -> arrayOf(v.p0, v.p1) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FilewinTotals(
    val windows: Long,
    val unsaved: Long,
    val running: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FilewinTotals> = obj(
            listOf(
            Field("windows", { Lng }, optional = false, nullable = false),
            Field("unsaved", { Lng }, optional = false, nullable = false),
            Field("running", { Lng }, optional = false, nullable = false),
            ),
            { a -> FilewinTotals(a[0] as Long, a[1] as Long, a[2] as Long) },
            { v -> arrayOf(v.windows, v.unsaved, v.running) },
        )
    }
}

enum class FollowEnd(val wire: String) {
    GONE("gone"),
    LOST("lost"),
    TOO_BIG("too_big"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<FollowEnd> = enumOf(entries) { it.wire }
    }
}

enum class ForwardRowState(val wire: String) {
    RUNNING("running"),
    ERROR("error"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ForwardRowState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ForwardSpec(
    val remoteHost: String,
    val remotePort: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ForwardSpec> = obj(
            listOf(
            Field("remote_host", { Str }, optional = false, nullable = false),
            Field("remote_port", { Int32 }, optional = false, nullable = false),
            ),
            { a -> ForwardSpec(a[0] as String, a[1] as Int) },
            { v -> arrayOf(v.remoteHost, v.remotePort) },
        )
    }
}

sealed interface FrontTold {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Switched : FrontTold {
        override val kind: String get() = "switched"
    }
    @Suppress("UNCHECKED_CAST")
    data class Said(
        val title: String,
        val body: String,
        val hint: String? = null,
        val tone: Tone,
        val acts: List<FrontAct>,
    ) : FrontTold, Ordered {
        override val kind: String get() = "said"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Pick(
        val face: FrontFace,
        val windows: List<FrontWindow>,
    ) : FrontTold, Ordered {
        override val kind: String get() = "pick"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<FrontTold> =
            tagged<FrontTold>(
                "kind",
                listOf(
                Variant("switched", FrontTold.Switched::class.java, obj(
                        listOf(
                        Field("kind", { tag("switched") }, optional = false, nullable = false),
                        ),
                        { FrontTold.Switched },
                        { arrayOf("switched") },
                    )),
                Variant("said", FrontTold.Said::class.java, obj(
                        listOf(
                        Field("kind", { tag("said") }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("body", { Str }, optional = false, nullable = false),
                        Field("hint", { opt(Str) }, optional = true, nullable = true),
                        Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
                        Field("acts", { arr(FrontAct.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> FrontTold.Said(a[1] as String, a[2] as String, a[3] as String?, a[4] as Tone, a[5] as List<FrontAct>) },
                        { v -> arrayOf("said", v.title, v.body, v.hint, v.tone, v.acts) },
                    )),
                Variant("pick", FrontTold.Pick::class.java, obj(
                        listOf(
                        Field("kind", { tag("pick") }, optional = false, nullable = false),
                        Field("face", { FrontFace.ADAPTER }, optional = false, nullable = false),
                        Field("windows", { arr(FrontWindow.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> FrontTold.Pick(a[1] as FrontFace, a[2] as List<FrontWindow>) },
                        { v -> arrayOf("pick", v.face, v.windows) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class FrontWindow(
    val title: String,
    val program: String,
    val hwnd: Long,
    val pid: Int,
    val start: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FrontWindow> = obj(
            listOf(
            Field("title", { Str }, optional = false, nullable = false),
            Field("program", { Str }, optional = false, nullable = false),
            Field("hwnd", { Lng }, optional = false, nullable = false),
            Field("pid", { Int32 }, optional = false, nullable = false),
            Field("start", { Str }, optional = false, nullable = false),
            ),
            { a -> FrontWindow(a[0] as String, a[1] as String, a[2] as Long, a[3] as Int, a[4] as String) },
            { v -> arrayOf(v.title, v.program, v.hwnd, v.pid, v.start) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class FrontendReadyPayload(
    val prioritySid: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<FrontendReadyPayload> = obj(
            listOf(
            Field("prioritySid", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> FrontendReadyPayload(a[0] as String?) },
            { v -> arrayOf(v.prioritySid) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GapCount(
    val code: String,
    val count: Long,
    val said: String,
    val row: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<GapCount> = obj(
            listOf(
            Field("code", { Str }, optional = false, nullable = false),
            Field("count", { Lng }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            Field("row", { Str }, optional = false, nullable = false),
            ),
            { a -> GapCount(a[0] as String, a[1] as Long, a[2] as String, a[3] as String) },
            { v -> arrayOf(v.code, v.count, v.said, v.row) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class GrepLineMarks(
    val p0: Long,
    val p1: Long,
) {
    companion object {
        val ADAPTER: JsonAdapter<GrepLineMarks> = tuple(
            listOf({ Lng }, { Lng }),
            { a -> GrepLineMarks(a[0] as Long, a[1] as Long) },
            { v -> arrayOf(v.p0, v.p1) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HealthFace(
    val state: HealthState,
    val summary: String,
    val why: String?,
    val detail: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HealthFace> = obj(
            listOf(
            Field("state", { HealthState.ADAPTER }, optional = false, nullable = false),
            Field("summary", { Str }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> HealthFace(a[0] as HealthState, a[1] as String, a[2] as String?, a[3] as String?) },
            { v -> arrayOf(v.state, v.summary, v.why, v.detail) },
        )
    }
}

enum class HealthState(val wire: String) {
    UNKNOWN("unknown"),
    CLEAN("clean"),
    CRASHED("crashed"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<HealthState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class HiddenNow(
    val hidden: Hidden?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HiddenNow> = obj(
            listOf(
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> HiddenNow(a[0] as Hidden?) },
            { v -> arrayOf(v.hidden) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class HostFacts(
    val os: String,
    val terminalFront: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<HostFacts> = obj(
            listOf(
            Field("os", { Str }, optional = false, nullable = false),
            Field("terminalFront", { Bool }, optional = false, nullable = false),
            ),
            { a -> HostFacts(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.os, v.terminalFront) },
        )
    }
}

sealed interface Inl {
    data class Text(
        val value: String,
    ) : Inl
    data class InlNode(
        val value: com.ccmonitor.mobile.core.wire.gen.InlNode,
    ) : Inl

    companion object {
        val ADAPTER: JsonAdapter<Inl> =
            byToken<Inl>(
                listOf(
                Tok(JsonReader.Token.STRING, Inl.Text::class.java, { Str }, { Inl.Text(it as String) }, { (it as Inl.Text).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, Inl.InlNode::class.java, { com.ccmonitor.mobile.core.wire.gen.InlNode.ADAPTER }, { Inl.InlNode(it as com.ccmonitor.mobile.core.wire.gen.InlNode) }, { (it as Inl.InlNode).value }),
                ),
            )
    }
}

sealed interface InlNode {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class B(
        val k: List<Inl>,
    ) : InlNode, Ordered {
        override val t: String get() = "b"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class I(
        val k: List<Inl>,
    ) : InlNode, Ordered {
        override val t: String get() = "i"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Del(
        val k: List<Inl>,
    ) : InlNode, Ordered {
        override val t: String get() = "del"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class C(
        val x: String,
    ) : InlNode, Ordered {
        override val t: String get() = "c"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class M(
        val tex: String,
        val m: MathBox?,
    ) : InlNode, Ordered {
        override val t: String get() = "m"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class A(
        val href: String,
        val k: List<Inl>,
    ) : InlNode, Ordered {
        override val t: String get() = "a"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Img(
        val src: String,
        val alt: String,
    ) : InlNode, Ordered {
        override val t: String get() = "img"
        override var wireOrder: IntArray? = null
    }
    data object Br : InlNode {
        override val t: String get() = "br"
    }
    @Suppress("UNCHECKED_CAST")
    data class Fn(
        val n: Int,
    ) : InlNode, Ordered {
        override val t: String get() = "fn"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Ref(
        val x: String,
        val ids: List<String>,
        val label: String,
    ) : InlNode, Ordered {
        override val t: String get() = "ref"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<InlNode> =
            tagged<InlNode>(
                "t",
                listOf(
                Variant("b", InlNode.B::class.java, obj(
                        listOf(
                        Field("t", { tag("b") }, optional = false, nullable = false),
                        Field("k", { arr(Inl.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.B(a[1] as List<Inl>) },
                        { v -> arrayOf("b", v.k) },
                    )),
                Variant("i", InlNode.I::class.java, obj(
                        listOf(
                        Field("t", { tag("i") }, optional = false, nullable = false),
                        Field("k", { arr(Inl.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.I(a[1] as List<Inl>) },
                        { v -> arrayOf("i", v.k) },
                    )),
                Variant("del", InlNode.Del::class.java, obj(
                        listOf(
                        Field("t", { tag("del") }, optional = false, nullable = false),
                        Field("k", { arr(Inl.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.Del(a[1] as List<Inl>) },
                        { v -> arrayOf("del", v.k) },
                    )),
                Variant("c", InlNode.C::class.java, obj(
                        listOf(
                        Field("t", { tag("c") }, optional = false, nullable = false),
                        Field("x", { Str }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.C(a[1] as String) },
                        { v -> arrayOf("c", v.x) },
                    )),
                Variant("m", InlNode.M::class.java, obj(
                        listOf(
                        Field("t", { tag("m") }, optional = false, nullable = false),
                        Field("tex", { Str }, optional = false, nullable = false),
                        Field("m", { opt(MathBox.ADAPTER) }, optional = false, nullable = true),
                        ),
                        { a -> InlNode.M(a[1] as String, a[2] as MathBox?) },
                        { v -> arrayOf("m", v.tex, v.m) },
                    )),
                Variant("a", InlNode.A::class.java, obj(
                        listOf(
                        Field("t", { tag("a") }, optional = false, nullable = false),
                        Field("href", { Str }, optional = false, nullable = false),
                        Field("k", { arr(Inl.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.A(a[1] as String, a[2] as List<Inl>) },
                        { v -> arrayOf("a", v.href, v.k) },
                    )),
                Variant("img", InlNode.Img::class.java, obj(
                        listOf(
                        Field("t", { tag("img") }, optional = false, nullable = false),
                        Field("src", { Str }, optional = false, nullable = false),
                        Field("alt", { Str }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.Img(a[1] as String, a[2] as String) },
                        { v -> arrayOf("img", v.src, v.alt) },
                    )),
                Variant("br", InlNode.Br::class.java, obj(
                        listOf(
                        Field("t", { tag("br") }, optional = false, nullable = false),
                        ),
                        { InlNode.Br },
                        { arrayOf("br") },
                    )),
                Variant("fn", InlNode.Fn::class.java, obj(
                        listOf(
                        Field("t", { tag("fn") }, optional = false, nullable = false),
                        Field("n", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.Fn(a[1] as Int) },
                        { v -> arrayOf("fn", v.n) },
                    )),
                Variant("ref", InlNode.Ref::class.java, obj(
                        listOf(
                        Field("t", { tag("ref") }, optional = false, nullable = false),
                        Field("x", { Str }, optional = false, nullable = false),
                        Field("ids", { arr(Str) }, optional = false, nullable = false),
                        Field("label", { Str }, optional = false, nullable = false),
                        ),
                        { a -> InlNode.Ref(a[1] as String, a[2] as List<String>, a[3] as String) },
                        { v -> arrayOf("ref", v.x, v.ids, v.label) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class InterruptRow(
    val label: String,
    val items: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<InterruptRow> = obj(
            listOf(
            Field("label", { Str }, optional = false, nullable = false),
            Field("items", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> InterruptRow(a[0] as String, a[1] as List<String>) },
            { v -> arrayOf(v.label, v.items) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class JumpHop(
    val host: String,
    val port: Int,
    val user: String,
    val keyPath: String?,
    val label: String,
    val jump: JumpHop?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<JumpHop> = obj(
            listOf(
            Field("host", { Str }, optional = false, nullable = false),
            Field("port", { Int32 }, optional = false, nullable = false),
            Field("user", { Str }, optional = false, nullable = false),
            Field("key_path", { opt(Str) }, optional = false, nullable = true),
            Field("label", { Str }, optional = false, nullable = false),
            Field("jump", { opt(JumpHop.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> JumpHop(a[0] as String, a[1] as Int, a[2] as String, a[3] as String?, a[4] as String, a[5] as JumpHop?) },
            { v -> arrayOf(v.host, v.port, v.user, v.keyPath, v.label, v.jump) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class KeyModels(
    val main: String? = null,
    val small: String? = null,
    val subagent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<KeyModels> = obj(
            listOf(
            Field("main", { opt(Str) }, optional = true, nullable = true),
            Field("small", { opt(Str) }, optional = true, nullable = true),
            Field("subagent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> KeyModels(a[0] as String?, a[1] as String?, a[2] as String?) },
            { v -> arrayOf(v.main, v.small, v.subagent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class KeyPair(
    val pem: String,
    val public: SshPublicKey,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<KeyPair> = obj(
            listOf(
            Field("pem", { Str }, optional = false, nullable = false),
            Field("public", { SshPublicKey.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> KeyPair(a[0] as String, a[1] as SshPublicKey) },
            { v -> arrayOf(v.pem, v.public) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LedgerFile(
    val digest: String,
    val created: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LedgerFile> = obj(
            listOf(
            Field("digest", { Str }, optional = false, nullable = false),
            Field("created", { Bool }, optional = false, nullable = false),
            ),
            { a -> LedgerFile(a[0] as String, a[1] as Boolean) },
            { v -> arrayOf(v.digest, v.created) },
        )
    }
}

sealed interface Life {
    /** 判别格（`is`）那个词。 */
    val `is`: String

    @Suppress("UNCHECKED_CAST")
    data class Live(
        val activity: SessionActivity? = null,
    ) : Life, Ordered {
        override val `is`: String get() = "live"
        override var wireOrder: IntArray? = null
    }
    data object Reconnectable : Life {
        override val `is`: String get() = "reconnectable"
    }
    @Suppress("UNCHECKED_CAST")
    data class Ended(
        val by: String? = null,
    ) : Life, Ordered {
        override val `is`: String get() = "ended"
        override var wireOrder: IntArray? = null
    }
    data object Gone : Life {
        override val `is`: String get() = "gone"
    }
    data object Unclear : Life {
        override val `is`: String get() = "unclear"
    }

    companion object {
        val ADAPTER: JsonAdapter<Life> =
            tagged<Life>(
                "is",
                listOf(
                Variant("live", Life.Live::class.java, obj(
                        listOf(
                        Field("is", { tag("live") }, optional = false, nullable = false),
                        Field("activity", { opt(SessionActivity.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> Life.Live(a[1] as SessionActivity?) },
                        { v -> arrayOf("live", v.activity) },
                    )),
                Variant("reconnectable", Life.Reconnectable::class.java, obj(
                        listOf(
                        Field("is", { tag("reconnectable") }, optional = false, nullable = false),
                        ),
                        { Life.Reconnectable },
                        { arrayOf("reconnectable") },
                    )),
                Variant("ended", Life.Ended::class.java, obj(
                        listOf(
                        Field("is", { tag("ended") }, optional = false, nullable = false),
                        Field("by", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> Life.Ended(a[1] as String?) },
                        { v -> arrayOf("ended", v.by) },
                    )),
                Variant("gone", Life.Gone::class.java, obj(
                        listOf(
                        Field("is", { tag("gone") }, optional = false, nullable = false),
                        ),
                        { Life.Gone },
                        { arrayOf("gone") },
                    )),
                Variant("unclear", Life.Unclear::class.java, obj(
                        listOf(
                        Field("is", { tag("unclear") }, optional = false, nullable = false),
                        ),
                        { Life.Unclear },
                        { arrayOf("unclear") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class Line<R>(
    val sessionId: String,
    val path: String,
    val seq: Long,
    val record: R? = null,
    val cwd: String? = null,
    val byteOffset: Long,
    val rid: String? = null,
    val cells: List<RecordCell>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        fun <R> adapter(adR: JsonAdapter<R>): JsonAdapter<Line<R>> = obj(
            listOf(
            Field("session_id", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            Field("record", { opt(adR) }, optional = true, nullable = true),
            Field("cwd", { opt(Str) }, optional = true, nullable = true),
            Field("byte_offset", { U64 }, optional = false, nullable = false),
            Field("rid", { opt(Str) }, optional = true, nullable = true),
            Field("cells", { opt(arr(RecordCell.ADAPTER)) }, optional = true, nullable = true),
            ),
            { a -> Line<R>(a[0] as String, a[1] as String, a[2] as Long, a[3] as R?, a[4] as String?, a[5] as Long, a[6] as String?, a[7] as List<RecordCell>?) },
            { v -> arrayOf(v.sessionId, v.path, v.seq, v.record, v.cwd, v.byteOffset, v.rid, v.cells) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LineDiff(
    val rows: List<LineDiffRow>,
    val shown: Int,
    val truncated: Boolean,
    val added: Int,
    val removed: Int,
    val stat: String,
    val notice: String? = null,
    val showAllText: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LineDiff> = obj(
            listOf(
            Field("rows", { arr(LineDiffRow.ADAPTER) }, optional = false, nullable = false),
            Field("shown", { Int32 }, optional = false, nullable = false),
            Field("truncated", { Bool }, optional = false, nullable = false),
            Field("added", { Int32 }, optional = false, nullable = false),
            Field("removed", { Int32 }, optional = false, nullable = false),
            Field("stat", { Str }, optional = false, nullable = false),
            Field("notice", { opt(Str) }, optional = true, nullable = true),
            Field("showAllText", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> LineDiff(a[0] as List<LineDiffRow>, a[1] as Int, a[2] as Boolean, a[3] as Int, a[4] as Int, a[5] as String, a[6] as String?, a[7] as String?) },
            { v -> arrayOf(v.rows, v.shown, v.truncated, v.added, v.removed, v.stat, v.notice, v.showAllText) },
        )
    }
}

enum class LineDiffKind(val wire: String) {
    ADD("add"),
    DEL("del"),
    CTX("ctx"),
    HEAD("head"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LineDiffKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LineDiffRow(
    val kind: LineDiffKind,
    val text: String,
    val oldNo: Int? = null,
    val newNo: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LineDiffRow> = obj(
            listOf(
            Field("kind", { LineDiffKind.ADAPTER }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("oldNo", { opt(Int32) }, optional = true, nullable = true),
            Field("newNo", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> LineDiffRow(a[0] as LineDiffKind, a[1] as String, a[2] as Int?, a[3] as Int?) },
            { v -> arrayOf(v.kind, v.text, v.oldNo, v.newNo) },
        )
    }
}

sealed interface LineRecordBody {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class Said(
        val who: UserText,
        val blocks: List<Block>,
        val results: Map<String, StepResult>? = null,
        val cwd: String? = null,
        val attachments: List<Attachment>? = null,
    ) : LineRecordBody, Ordered {
        override val t: String get() = "said"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Reply(
        val blocks: List<Block>,
        val autoReply: Boolean,
        val cards: Map<String, ToolCard>? = null,
        val steps: Map<String, ToolStep>? = null,
        val runs: Map<String, ChildRunTag>? = null,
        val error: ReplyError? = null,
    ) : LineRecordBody, Ordered {
        override val t: String get() = "reply"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Retry(
        val text: String? = null,
    ) : LineRecordBody, Ordered {
        override val t: String get() = "retry"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Title(
        val text: String,
        val by: TitleBy,
    ) : LineRecordBody, Ordered {
        override val t: String get() = "title"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Unread(
        val why: UnreadWhy,
        val `type`: String?,
        val text: String,
        val tone: LineRecordBodyUnreadTone,
        val excerpt: String,
        val count: Int,
    ) : LineRecordBody, Ordered {
        override val t: String get() = "unread"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LineRecordBody> =
            tagged<LineRecordBody>(
                "t",
                listOf(
                Variant("said", LineRecordBody.Said::class.java, obj(
                        listOf(
                        Field("t", { tag("said") }, optional = false, nullable = false),
                        Field("who", { UserText.ADAPTER }, optional = false, nullable = false),
                        Field("blocks", { arr(Block.ADAPTER) }, optional = false, nullable = false),
                        Field("results", { opt(dict(StepResult.ADAPTER)) }, optional = true, nullable = true),
                        Field("cwd", { opt(Str) }, optional = true, nullable = true),
                        Field("attachments", { opt(arr(Attachment.ADAPTER)) }, optional = true, nullable = true),
                        ),
                        { a -> LineRecordBody.Said(a[1] as UserText, a[2] as List<Block>, a[3] as Map<String, StepResult>?, a[4] as String?, a[5] as List<Attachment>?) },
                        { v -> arrayOf("said", v.who, v.blocks, v.results, v.cwd, v.attachments) },
                    )),
                Variant("reply", LineRecordBody.Reply::class.java, obj(
                        listOf(
                        Field("t", { tag("reply") }, optional = false, nullable = false),
                        Field("blocks", { arr(Block.ADAPTER) }, optional = false, nullable = false),
                        Field("autoReply", { Bool }, optional = false, nullable = false),
                        Field("cards", { opt(dict(ToolCard.ADAPTER)) }, optional = true, nullable = true),
                        Field("steps", { opt(dict(ToolStep.ADAPTER)) }, optional = true, nullable = true),
                        Field("runs", { opt(dict(ChildRunTag.ADAPTER)) }, optional = true, nullable = true),
                        Field("error", { opt(ReplyError.ADAPTER) }, optional = true, nullable = true),
                        ),
                        { a -> LineRecordBody.Reply(a[1] as List<Block>, a[2] as Boolean, a[3] as Map<String, ToolCard>?, a[4] as Map<String, ToolStep>?, a[5] as Map<String, ChildRunTag>?, a[6] as ReplyError?) },
                        { v -> arrayOf("reply", v.blocks, v.autoReply, v.cards, v.steps, v.runs, v.error) },
                    )),
                Variant("retry", LineRecordBody.Retry::class.java, obj(
                        listOf(
                        Field("t", { tag("retry") }, optional = false, nullable = false),
                        Field("text", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> LineRecordBody.Retry(a[1] as String?) },
                        { v -> arrayOf("retry", v.text) },
                    )),
                Variant("title", LineRecordBody.Title::class.java, obj(
                        listOf(
                        Field("t", { tag("title") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        Field("by", { TitleBy.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LineRecordBody.Title(a[1] as String, a[2] as TitleBy) },
                        { v -> arrayOf("title", v.text, v.by) },
                    )),
                Variant("unread", LineRecordBody.Unread::class.java, obj(
                        listOf(
                        Field("t", { tag("unread") }, optional = false, nullable = false),
                        Field("why", { UnreadWhy.ADAPTER }, optional = false, nullable = false),
                        Field("type", { opt(Str) }, optional = false, nullable = true),
                        Field("text", { Str }, optional = false, nullable = false),
                        Field("tone", { LineRecordBodyUnreadTone.ADAPTER }, optional = false, nullable = false),
                        Field("excerpt", { Str }, optional = false, nullable = false),
                        Field("count", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> LineRecordBody.Unread(a[1] as UnreadWhy, a[2] as String?, a[3] as String, a[4] as LineRecordBodyUnreadTone, a[5] as String, a[6] as Int) },
                        { v -> arrayOf("unread", v.why, v.`type`, v.text, v.tone, v.excerpt, v.count) },
                    )),
                ),
            )
    }
}

enum class LineRecordBodyUnreadTone(val wire: String) {
    WARN("warn"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LineRecordBodyUnreadTone> = enumOf(entries) { it.wire }
    }
}

enum class LineRecordUnreadTone(val wire: String) {
    WARN("warn"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LineRecordUnreadTone> = enumOf(entries) { it.wire }
    }
}

sealed interface LinkLine {
    /** 判别格（`state`）那个词。 */
    val state: String

    val machine: MachineState

    @Suppress("UNCHECKED_CAST")
    data class Connecting(
        override val machine: MachineState,
    ) : LinkLine, Ordered {
        override val state: String get() = "connecting"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Up(
        val epoch: Long,
        override val machine: MachineState,
    ) : LinkLine, Ordered {
        override val state: String get() = "up"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Down(
        override val machine: MachineState,
    ) : LinkLine, Ordered {
        override val state: String get() = "down"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LinkLine> =
            tagged<LinkLine>(
                "state",
                listOf(
                Variant("connecting", LinkLine.Connecting::class.java, obj(
                        listOf(
                        Field("state", { tag("connecting") }, optional = false, nullable = false),
                        Field("machine", { MachineState.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LinkLine.Connecting(a[1] as MachineState) },
                        { v -> arrayOf("connecting", v.machine) },
                    )),
                Variant("up", LinkLine.Up::class.java, obj(
                        listOf(
                        Field("state", { tag("up") }, optional = false, nullable = false),
                        Field("epoch", { U64 }, optional = false, nullable = false),
                        Field("machine", { MachineState.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LinkLine.Up(a[1] as Long, a[2] as MachineState) },
                        { v -> arrayOf("up", v.epoch, v.machine) },
                    )),
                Variant("down", LinkLine.Down::class.java, obj(
                        listOf(
                        Field("state", { tag("down") }, optional = false, nullable = false),
                        Field("machine", { MachineState.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LinkLine.Down(a[1] as MachineState) },
                        { v -> arrayOf("down", v.machine) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ListMeta(
    val enabled: Boolean,
    val manifestPath: String,
    val updatedAt: String?,
    val count: Long,
    val error: String?,
    val unsupported: String?,
    val nextDefault: String?,
    val effectiveDefault: String?,
    val newSlots: List<String>? = null,
    val face: AccountsFace,
    val colorsActive: Boolean,
    val summary: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ListMeta> = obj(
            listOf(
            Field("enabled", { Bool }, optional = false, nullable = false),
            Field("manifestPath", { Str }, optional = false, nullable = false),
            Field("updatedAt", { opt(Str) }, optional = false, nullable = true),
            Field("count", { Lng }, optional = false, nullable = false),
            Field("error", { opt(Str) }, optional = false, nullable = true),
            Field("unsupported", { opt(Str) }, optional = false, nullable = true),
            Field("nextDefault", { opt(Str) }, optional = false, nullable = true),
            Field("effectiveDefault", { opt(Str) }, optional = false, nullable = true),
            Field("newSlots", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("face", { AccountsFace.ADAPTER }, optional = false, nullable = false),
            Field("colorsActive", { Bool }, optional = false, nullable = false),
            Field("summary", { Str }, optional = false, nullable = false),
            ),
            { a -> ListMeta(a[0] as Boolean, a[1] as String, a[2] as String?, a[3] as Long, a[4] as String?, a[5] as String?, a[6] as String?, a[7] as String?, a[8] as List<String>?, a[9] as AccountsFace, a[10] as Boolean, a[11] as String) },
            { v -> arrayOf(v.enabled, v.manifestPath, v.updatedAt, v.count, v.error, v.unsupported, v.nextDefault, v.effectiveDefault, v.newSlots, v.face, v.colorsActive, v.summary) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LiveBlock(
    val kind: BlockKind,
    val md: List<MdBlock>? = null,
    val tool: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LiveBlock> = obj(
            listOf(
            Field("kind", { BlockKind.ADAPTER }, optional = false, nullable = false),
            Field("md", { opt(arr(MdBlock.ADAPTER)) }, optional = true, nullable = true),
            Field("tool", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> LiveBlock(a[0] as BlockKind, a[1] as List<MdBlock>?, a[2] as String?) },
            { v -> arrayOf(v.kind, v.md, v.tool) },
        )
    }
}

sealed interface LiveCard {
    /** 判别格（`op`）那个词。 */
    val op: String

    val sid: String

    val run: String?

    val card: Long

    val n: Long

    @Suppress("UNCHECKED_CAST")
    data class Open(
        override val sid: String,
        override val run: String? = null,
        override val card: Long,
        override val n: Long,
        val rid: String,
        val phase: LivePhase,
        val clipped: Boolean,
        val blocks: List<LiveBlock>,
    ) : LiveCard, Ordered {
        override val op: String get() = "open"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Block(
        override val sid: String,
        override val run: String? = null,
        override val card: Long,
        override val n: Long,
        val i: Long,
        val block: BlockKind,
        val tool: String? = null,
    ) : LiveCard, Ordered {
        override val op: String get() = "block"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Text(
        override val sid: String,
        override val run: String? = null,
        override val card: Long,
        override val n: Long,
        val i: Long,
        val keep: Long,
        val tail: List<MdBlock>,
    ) : LiveCard, Ordered {
        override val op: String get() = "text"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Awaiting(
        override val sid: String,
        override val run: String? = null,
        override val card: Long,
        override val n: Long,
    ) : LiveCard, Ordered {
        override val op: String get() = "awaiting"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Close(
        override val sid: String,
        override val run: String? = null,
        override val card: Long,
        override val n: Long,
        val why: LiveWhy,
    ) : LiveCard, Ordered {
        override val op: String get() = "close"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LiveCard> =
            tagged<LiveCard>(
                "op",
                listOf(
                Variant("open", LiveCard.Open::class.java, obj(
                        listOf(
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("run", { opt(Str) }, optional = true, nullable = true),
                        Field("card", { U64 }, optional = false, nullable = false),
                        Field("n", { U64 }, optional = false, nullable = false),
                        Field("op", { tag("open") }, optional = false, nullable = false),
                        Field("rid", { Str }, optional = false, nullable = false),
                        Field("phase", { LivePhase.ADAPTER }, optional = false, nullable = false),
                        Field("clipped", { Bool }, optional = false, nullable = false),
                        Field("blocks", { arr(LiveBlock.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> LiveCard.Open(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long, a[5] as String, a[6] as LivePhase, a[7] as Boolean, a[8] as List<LiveBlock>) },
                        { v -> arrayOf(v.sid, v.run, v.card, v.n, "open", v.rid, v.phase, v.clipped, v.blocks) },
                    )),
                Variant("block", LiveCard.Block::class.java, obj(
                        listOf(
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("run", { opt(Str) }, optional = true, nullable = true),
                        Field("card", { U64 }, optional = false, nullable = false),
                        Field("n", { U64 }, optional = false, nullable = false),
                        Field("op", { tag("block") }, optional = false, nullable = false),
                        Field("i", { U64 }, optional = false, nullable = false),
                        Field("block", { BlockKind.ADAPTER }, optional = false, nullable = false),
                        Field("tool", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> LiveCard.Block(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long, a[5] as Long, a[6] as BlockKind, a[7] as String?) },
                        { v -> arrayOf(v.sid, v.run, v.card, v.n, "block", v.i, v.block, v.tool) },
                    )),
                Variant("text", LiveCard.Text::class.java, obj(
                        listOf(
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("run", { opt(Str) }, optional = true, nullable = true),
                        Field("card", { U64 }, optional = false, nullable = false),
                        Field("n", { U64 }, optional = false, nullable = false),
                        Field("op", { tag("text") }, optional = false, nullable = false),
                        Field("i", { U64 }, optional = false, nullable = false),
                        Field("keep", { U64 }, optional = false, nullable = false),
                        Field("tail", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> LiveCard.Text(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long, a[5] as Long, a[6] as Long, a[7] as List<MdBlock>) },
                        { v -> arrayOf(v.sid, v.run, v.card, v.n, "text", v.i, v.keep, v.tail) },
                    )),
                Variant("awaiting", LiveCard.Awaiting::class.java, obj(
                        listOf(
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("run", { opt(Str) }, optional = true, nullable = true),
                        Field("card", { U64 }, optional = false, nullable = false),
                        Field("n", { U64 }, optional = false, nullable = false),
                        Field("op", { tag("awaiting") }, optional = false, nullable = false),
                        ),
                        { a -> LiveCard.Awaiting(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long) },
                        { v -> arrayOf(v.sid, v.run, v.card, v.n, "awaiting") },
                    )),
                Variant("close", LiveCard.Close::class.java, obj(
                        listOf(
                        Field("sid", { Str }, optional = false, nullable = false),
                        Field("run", { opt(Str) }, optional = true, nullable = true),
                        Field("card", { U64 }, optional = false, nullable = false),
                        Field("n", { U64 }, optional = false, nullable = false),
                        Field("op", { tag("close") }, optional = false, nullable = false),
                        Field("why", { LiveWhy.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LiveCard.Close(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long, a[5] as LiveWhy) },
                        { v -> arrayOf(v.sid, v.run, v.card, v.n, "close", v.why) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class LiveCardNow(
    val card: Long,
    val rid: String,
    val phase: LivePhase,
    val clipped: Boolean,
    val head: String,
    val body: List<MdBlock>,
    val last: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LiveCardNow> = obj(
            listOf(
            Field("card", { U64 }, optional = false, nullable = false),
            Field("rid", { Str }, optional = false, nullable = false),
            Field("phase", { LivePhase.ADAPTER }, optional = false, nullable = false),
            Field("clipped", { Bool }, optional = false, nullable = false),
            Field("head", { Str }, optional = false, nullable = false),
            Field("body", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
            Field("last", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> LiveCardNow(a[0] as Long, a[1] as String, a[2] as LivePhase, a[3] as Boolean, a[4] as String, a[5] as List<MdBlock>, a[6] as String?) },
            { v -> arrayOf(v.card, v.rid, v.phase, v.clipped, v.head, v.body, v.last) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LiveCards(
    val sid: String,
    val run: String? = null,
    val cards: List<LiveCardNow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LiveCards> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("run", { opt(Str) }, optional = true, nullable = true),
            Field("cards", { arr(LiveCardNow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> LiveCards(a[0] as String, a[1] as String?, a[2] as List<LiveCardNow>) },
            { v -> arrayOf(v.sid, v.run, v.cards) },
        )
    }
}

sealed interface LiveChange {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class Whole(
        val whole: LiveCards,
    ) : LiveChange, Ordered {
        override val t: String get() = "whole"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Tail(
        val tail: LiveTail,
    ) : LiveChange, Ordered {
        override val t: String get() = "tail"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LiveChange> =
            tagged<LiveChange>(
                "t",
                listOf(
                Variant("whole", LiveChange.Whole::class.java, obj(
                        listOf(
                        Field("t", { tag("whole") }, optional = false, nullable = false),
                        Field("whole", { LiveCards.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LiveChange.Whole(a[1] as LiveCards) },
                        { v -> arrayOf("whole", v.whole) },
                    )),
                Variant("tail", LiveChange.Tail::class.java, obj(
                        listOf(
                        Field("t", { tag("tail") }, optional = false, nullable = false),
                        Field("tail", { LiveTail.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LiveChange.Tail(a[1] as LiveTail) },
                        { v -> arrayOf("tail", v.tail) },
                    )),
                ),
            )
    }
}

sealed interface LiveOp {
    /** 判别格（`op`）那个词。 */
    val op: String

    @Suppress("UNCHECKED_CAST")
    data class Open(
        val rid: String,
        val phase: LivePhase,
        val clipped: Boolean,
        val blocks: List<LiveBlock>,
    ) : LiveOp, Ordered {
        override val op: String get() = "open"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Block(
        val i: Long,
        val block: BlockKind,
        val tool: String? = null,
    ) : LiveOp, Ordered {
        override val op: String get() = "block"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Text(
        val i: Long,
        val keep: Long,
        val tail: List<MdBlock>,
    ) : LiveOp, Ordered {
        override val op: String get() = "text"
        override var wireOrder: IntArray? = null
    }
    data object Awaiting : LiveOp {
        override val op: String get() = "awaiting"
    }
    @Suppress("UNCHECKED_CAST")
    data class Close(
        val why: LiveWhy,
    ) : LiveOp, Ordered {
        override val op: String get() = "close"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LiveOp> =
            tagged<LiveOp>(
                "op",
                listOf(
                Variant("open", LiveOp.Open::class.java, obj(
                        listOf(
                        Field("op", { tag("open") }, optional = false, nullable = false),
                        Field("rid", { Str }, optional = false, nullable = false),
                        Field("phase", { LivePhase.ADAPTER }, optional = false, nullable = false),
                        Field("clipped", { Bool }, optional = false, nullable = false),
                        Field("blocks", { arr(LiveBlock.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> LiveOp.Open(a[1] as String, a[2] as LivePhase, a[3] as Boolean, a[4] as List<LiveBlock>) },
                        { v -> arrayOf("open", v.rid, v.phase, v.clipped, v.blocks) },
                    )),
                Variant("block", LiveOp.Block::class.java, obj(
                        listOf(
                        Field("op", { tag("block") }, optional = false, nullable = false),
                        Field("i", { U64 }, optional = false, nullable = false),
                        Field("block", { BlockKind.ADAPTER }, optional = false, nullable = false),
                        Field("tool", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> LiveOp.Block(a[1] as Long, a[2] as BlockKind, a[3] as String?) },
                        { v -> arrayOf("block", v.i, v.block, v.tool) },
                    )),
                Variant("text", LiveOp.Text::class.java, obj(
                        listOf(
                        Field("op", { tag("text") }, optional = false, nullable = false),
                        Field("i", { U64 }, optional = false, nullable = false),
                        Field("keep", { U64 }, optional = false, nullable = false),
                        Field("tail", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> LiveOp.Text(a[1] as Long, a[2] as Long, a[3] as List<MdBlock>) },
                        { v -> arrayOf("text", v.i, v.keep, v.tail) },
                    )),
                Variant("awaiting", LiveOp.Awaiting::class.java, obj(
                        listOf(
                        Field("op", { tag("awaiting") }, optional = false, nullable = false),
                        ),
                        { LiveOp.Awaiting },
                        { arrayOf("awaiting") },
                    )),
                Variant("close", LiveOp.Close::class.java, obj(
                        listOf(
                        Field("op", { tag("close") }, optional = false, nullable = false),
                        Field("why", { LiveWhy.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> LiveOp.Close(a[1] as LiveWhy) },
                        { v -> arrayOf("close", v.why) },
                    )),
                ),
            )
    }
}

enum class LivePhase(val wire: String) {
    STREAMING("streaming"),
    AWAITING("awaiting"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LivePhase> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class LiveTail(
    val sid: String,
    val run: String? = null,
    val card: Long,
    val keep: Long,
    val blocks: List<MdBlock>,
    val last: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LiveTail> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("run", { opt(Str) }, optional = true, nullable = true),
            Field("card", { U64 }, optional = false, nullable = false),
            Field("keep", { U64 }, optional = false, nullable = false),
            Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
            Field("last", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> LiveTail(a[0] as String, a[1] as String?, a[2] as Long, a[3] as Long, a[4] as List<MdBlock>, a[5] as String?) },
            { v -> arrayOf(v.sid, v.run, v.card, v.keep, v.blocks, v.last) },
        )
    }
}

enum class LiveWhy(val wire: String) {
    RECORD("record"),
    BROKEN("broken"),
    ERROR("error"),
    EVICTED("evicted"),
    GONE("gone"),
    UNWATCHED("unwatched"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<LiveWhy> = enumOf(entries) { it.wire }
    }
}

sealed interface LocalAsk {
    /** 判别格（`ask`）那个词。 */
    val ask: String

    val id: Long

    val key: String

    @Suppress("UNCHECKED_CAST")
    data class Open(
        override val id: Long,
        override val key: String,
        val folder: String,
        val name: String,
        val over: String?,
    ) : LocalAsk, Ordered {
        override val ask: String get() = "open"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Drop(
        override val id: Long,
        override val key: String,
    ) : LocalAsk, Ordered {
        override val ask: String get() = "drop"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LocalAsk> =
            tagged<LocalAsk>(
                "ask",
                listOf(
                Variant("open", LocalAsk.Open::class.java, obj(
                        listOf(
                        Field("ask", { tag("open") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("folder", { Str }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        Field("over", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> LocalAsk.Open(a[1] as Long, a[2] as String, a[3] as String, a[4] as String, a[5] as String?) },
                        { v -> arrayOf("open", v.id, v.key, v.folder, v.name, v.over) },
                    )),
                Variant("drop", LocalAsk.Drop::class.java, obj(
                        listOf(
                        Field("ask", { tag("drop") }, optional = false, nullable = false),
                        Field("id", { Lng }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        ),
                        { a -> LocalAsk.Drop(a[1] as Long, a[2] as String) },
                        { v -> arrayOf("drop", v.id, v.key) },
                    )),
                ),
            )
    }
}

sealed interface LocalBackend {
    /** 判别格（`state`）那个词。 */
    val state: String

    data object Up : LocalBackend {
        override val state: String get() = "up"
    }
    @Suppress("UNCHECKED_CAST")
    data class Starting(
        val dot: MachineDot,
        val tone: Tone,
        val word: String,
        val said: String,
    ) : LocalBackend, Ordered {
        override val state: String get() = "starting"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Down(
        val dot: MachineDot,
        val tone: Tone,
        val word: String,
        val said: String,
        val fixes: List<MachineFixButton>,
        val next: String?,
    ) : LocalBackend, Ordered {
        override val state: String get() = "down"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Older(
        val dot: MachineDot,
        val tone: Tone,
        val word: String,
        val said: String,
        val fixes: List<MachineFixButton>,
        val next: String?,
    ) : LocalBackend, Ordered {
        override val state: String get() = "older"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Newer(
        val dot: MachineDot,
        val tone: Tone,
        val word: String,
        val said: String,
        val fixes: List<MachineFixButton>,
        val next: String?,
    ) : LocalBackend, Ordered {
        override val state: String get() = "newer"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LocalBackend> =
            tagged<LocalBackend>(
                "state",
                listOf(
                Variant("up", LocalBackend.Up::class.java, obj(
                        listOf(
                        Field("state", { tag("up") }, optional = false, nullable = false),
                        ),
                        { LocalBackend.Up },
                        { arrayOf("up") },
                    )),
                Variant("starting", LocalBackend.Starting::class.java, obj(
                        listOf(
                        Field("state", { tag("starting") }, optional = false, nullable = false),
                        Field("dot", { MachineDot.ADAPTER }, optional = false, nullable = false),
                        Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
                        Field("word", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> LocalBackend.Starting(a[1] as MachineDot, a[2] as Tone, a[3] as String, a[4] as String) },
                        { v -> arrayOf("starting", v.dot, v.tone, v.word, v.said) },
                    )),
                Variant("down", LocalBackend.Down::class.java, obj(
                        listOf(
                        Field("state", { tag("down") }, optional = false, nullable = false),
                        Field("dot", { MachineDot.ADAPTER }, optional = false, nullable = false),
                        Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
                        Field("word", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fixes", { arr(MachineFixButton.ADAPTER) }, optional = false, nullable = false),
                        Field("next", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> LocalBackend.Down(a[1] as MachineDot, a[2] as Tone, a[3] as String, a[4] as String, a[5] as List<MachineFixButton>, a[6] as String?) },
                        { v -> arrayOf("down", v.dot, v.tone, v.word, v.said, v.fixes, v.next) },
                    )),
                Variant("older", LocalBackend.Older::class.java, obj(
                        listOf(
                        Field("state", { tag("older") }, optional = false, nullable = false),
                        Field("dot", { MachineDot.ADAPTER }, optional = false, nullable = false),
                        Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
                        Field("word", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fixes", { arr(MachineFixButton.ADAPTER) }, optional = false, nullable = false),
                        Field("next", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> LocalBackend.Older(a[1] as MachineDot, a[2] as Tone, a[3] as String, a[4] as String, a[5] as List<MachineFixButton>, a[6] as String?) },
                        { v -> arrayOf("older", v.dot, v.tone, v.word, v.said, v.fixes, v.next) },
                    )),
                Variant("newer", LocalBackend.Newer::class.java, obj(
                        listOf(
                        Field("state", { tag("newer") }, optional = false, nullable = false),
                        Field("dot", { MachineDot.ADAPTER }, optional = false, nullable = false),
                        Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
                        Field("word", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("fixes", { arr(MachineFixButton.ADAPTER) }, optional = false, nullable = false),
                        Field("next", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> LocalBackend.Newer(a[1] as MachineDot, a[2] as Tone, a[3] as String, a[4] as String, a[5] as List<MachineFixButton>, a[6] as String?) },
                        { v -> arrayOf("newer", v.dot, v.tone, v.word, v.said, v.fixes, v.next) },
                    )),
                ),
            )
    }
}

sealed interface LocalOpened {
    /** 判别格（`opened`）那个词。 */
    val opened: String

    val key: String

    @Suppress("UNCHECKED_CAST")
    data class Fd(
        override val key: String,
        val fd: Long,
    ) : LocalOpened, Ordered {
        override val opened: String get() = "fd"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Refused(
        override val key: String,
        val detail: String,
    ) : LocalOpened, Ordered {
        override val opened: String get() = "refused"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LocalOpened> =
            tagged<LocalOpened>(
                "opened",
                listOf(
                Variant("fd", LocalOpened.Fd::class.java, obj(
                        listOf(
                        Field("opened", { tag("fd") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("fd", { Lng }, optional = false, nullable = false),
                        ),
                        { a -> LocalOpened.Fd(a[1] as String, a[2] as Long) },
                        { v -> arrayOf("fd", v.key, v.fd) },
                    )),
                Variant("refused", LocalOpened.Refused::class.java, obj(
                        listOf(
                        Field("opened", { tag("refused") }, optional = false, nullable = false),
                        Field("key", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> LocalOpened.Refused(a[1] as String, a[2] as String) },
                        { v -> arrayOf("refused", v.key, v.detail) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class LogFileEntry(
    val path: String,
    val shown: String,
    val sizeText: String?,
    val modifiedMs: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LogFileEntry> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("shown", { Str }, optional = false, nullable = false),
            Field("size_text", { opt(Str) }, optional = false, nullable = true),
            Field("modified_ms", { Lng }, optional = false, nullable = false),
            ),
            { a -> LogFileEntry(a[0] as String, a[1] as String, a[2] as String?, a[3] as Long) },
            { v -> arrayOf(v.path, v.shown, v.sizeText, v.modifiedMs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class LogFileInfo(
    val dir: String,
    val dirShown: String,
    val currentFile: String?,
    val currentFileShown: String?,
    val currentSizeText: String?,
    val allFiles: List<LogFileEntry>,
    val backendStderr: List<LogFileEntry>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<LogFileInfo> = obj(
            listOf(
            Field("dir", { Str }, optional = false, nullable = false),
            Field("dir_shown", { Str }, optional = false, nullable = false),
            Field("current_file", { opt(Str) }, optional = false, nullable = true),
            Field("current_file_shown", { opt(Str) }, optional = false, nullable = true),
            Field("current_size_text", { opt(Str) }, optional = false, nullable = true),
            Field("all_files", { arr(LogFileEntry.ADAPTER) }, optional = false, nullable = false),
            Field("backend_stderr", { arr(LogFileEntry.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> LogFileInfo(a[0] as String, a[1] as String, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as List<LogFileEntry>, a[6] as List<LogFileEntry>) },
            { v -> arrayOf(v.dir, v.dirShown, v.currentFile, v.currentFileShown, v.currentSizeText, v.allFiles, v.backendStderr) },
        )
    }
}

sealed interface LoginStartReq {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    val agent: String?

    val account: String?

    @Suppress("UNCHECKED_CAST")
    data class Account(
        override val agent: String? = null,
        override val account: String,
    ) : LoginStartReq, Ordered {
        override val kind: String get() = "account"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Mcp(
        override val agent: String,
        override val account: String?,
        val server: String,
        val projectDir: String?,
    ) : LoginStartReq, Ordered {
        override val kind: String get() = "mcp"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<LoginStartReq> =
            tagged<LoginStartReq>(
                "kind",
                listOf(
                Variant("account", LoginStartReq.Account::class.java, obj(
                        listOf(
                        Field("kind", { tag("account") }, optional = false, nullable = false),
                        Field("agent", { opt(Str) }, optional = true, nullable = true),
                        Field("account", { Str }, optional = false, nullable = false),
                        ),
                        { a -> LoginStartReq.Account(a[1] as String?, a[2] as String) },
                        { v -> arrayOf("account", v.agent, v.account) },
                    )),
                Variant("mcp", LoginStartReq.Mcp::class.java, obj(
                        listOf(
                        Field("kind", { tag("mcp") }, optional = false, nullable = false),
                        Field("agent", { Str }, optional = false, nullable = false),
                        Field("account", { opt(Str) }, optional = false, nullable = true),
                        Field("server", { Str }, optional = false, nullable = false),
                        Field("projectDir", { opt(Str) }, optional = false, nullable = true),
                        ),
                        { a -> LoginStartReq.Mcp(a[1] as String, a[2] as String?, a[3] as String, a[4] as String?) },
                        { v -> arrayOf("mcp", v.agent, v.account, v.server, v.projectDir) },
                    )),
                ),
            )
    }
}

typealias Machine = String

enum class MachineBlocker(val wire: String) {
    NOT_UNIX("not_unix"),
    NO_BACKEND("no_backend"),
    OLD_BACKEND("old_backend"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MachineBlocker> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineCheck(
    val fault: MachineFault?,
    val endpoints: List<Endpoint>,
    val shown: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineCheck> = obj(
            listOf(
            Field("fault", { opt(MachineFault.ADAPTER) }, optional = false, nullable = true),
            Field("endpoints", { arr(Endpoint.ADAPTER) }, optional = false, nullable = false),
            Field("shown", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> MachineCheck(a[0] as MachineFault?, a[1] as List<Endpoint>, a[2] as List<String>) },
            { v -> arrayOf(v.fault, v.endpoints, v.shown) },
        )
    }
}

sealed interface MachineRound {
    /** 判别格（`state`）那个词。 */
    val state: String

    data object Connecting : MachineRound {
        override val state: String get() = "connecting"
    }
    @Suppress("UNCHECKED_CAST")
    data class Up(
        val relation: VersionRelation,
        val differs: List<String>,
    ) : MachineRound, Ordered {
        override val state: String get() = "up"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Down(
        val problem: MachineRoundProblem,
        val blocker: MachineBlocker?,
    ) : MachineRound, Ordered {
        override val state: String get() = "down"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<MachineRound> =
            tagged<MachineRound>(
                "state",
                listOf(
                Variant("connecting", MachineRound.Connecting::class.java, obj(
                        listOf(
                        Field("state", { tag("connecting") }, optional = false, nullable = false),
                        ),
                        { MachineRound.Connecting },
                        { arrayOf("connecting") },
                    )),
                Variant("up", MachineRound.Up::class.java, obj(
                        listOf(
                        Field("state", { tag("up") }, optional = false, nullable = false),
                        Field("relation", { VersionRelation.ADAPTER }, optional = false, nullable = false),
                        Field("differs", { arr(Str) }, optional = false, nullable = false),
                        ),
                        { a -> MachineRound.Up(a[1] as VersionRelation, a[2] as List<String>) },
                        { v -> arrayOf("up", v.relation, v.differs) },
                    )),
                Variant("down", MachineRound.Down::class.java, obj(
                        listOf(
                        Field("state", { tag("down") }, optional = false, nullable = false),
                        Field("problem", { MachineRoundProblem.ADAPTER }, optional = false, nullable = false),
                        Field("blocker", { opt(MachineBlocker.ADAPTER) }, optional = false, nullable = true),
                        ),
                        { a -> MachineRound.Down(a[1] as MachineRoundProblem, a[2] as MachineBlocker?) },
                        { v -> arrayOf("down", v.problem, v.blocker) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class MachineRoundProblem(
    val said: String,
    val raw: String,
    val detail: String,
    val why: DialWhy?,
    val seenKey: String?,
    val expectedKey: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MachineRoundProblem> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            Field("raw", { Str }, optional = false, nullable = false),
            Field("detail", { Str }, optional = false, nullable = false),
            Field("why", { opt(DialWhy.ADAPTER) }, optional = false, nullable = true),
            Field("seen_key", { opt(Str) }, optional = false, nullable = true),
            Field("expected_key", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> MachineRoundProblem(a[0] as String, a[1] as String, a[2] as String, a[3] as DialWhy?, a[4] as String?, a[5] as String?) },
            { v -> arrayOf(v.said, v.raw, v.detail, v.why, v.seenKey, v.expectedKey) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ManualFix(
    val command: String,
    val args: LoginStartReq,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ManualFix> = obj(
            listOf(
            Field("command", { Str }, optional = false, nullable = false),
            Field("args", { LoginStartReq.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> ManualFix(a[0] as String, a[1] as LoginStartReq) },
            { v -> arrayOf(v.command, v.args) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MathBox(
    val w: Int,
    val h: Int,
    val d: Int,
    val items: List<MathItem>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MathBox> = obj(
            listOf(
            Field("w", { Int32 }, optional = false, nullable = false),
            Field("h", { Int32 }, optional = false, nullable = false),
            Field("d", { Int32 }, optional = false, nullable = false),
            Field("items", { arr(MathItem.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MathBox(a[0] as Int, a[1] as Int, a[2] as Int, a[3] as List<MathItem>) },
            { v -> arrayOf(v.w, v.h, v.d, v.items) },
        )
    }
}

sealed interface MathItem {
    /** 判别格（`t`）那个词。 */
    val t: String

    val x: Int

    val y: Int

    @Suppress("UNCHECKED_CAST")
    data class G(
        val f: String?,
        val u: Int,
        override val x: Int,
        override val y: Int,
        val s: Int,
    ) : MathItem, Ordered {
        override val t: String get() = "g"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class L(
        override val x: Int,
        override val y: Int,
        val w: Int,
        val th: Int,
        val dash: Boolean,
    ) : MathItem, Ordered {
        override val t: String get() = "l"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class R(
        override val x: Int,
        override val y: Int,
        val w: Int,
        val h: Int,
    ) : MathItem, Ordered {
        override val t: String get() = "r"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class P(
        override val x: Int,
        override val y: Int,
        val fill: Boolean,
        val d: List<MathPath>,
    ) : MathItem, Ordered {
        override val t: String get() = "p"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<MathItem> =
            tagged<MathItem>(
                "t",
                listOf(
                Variant("g", MathItem.G::class.java, obj(
                        listOf(
                        Field("t", { tag("g") }, optional = false, nullable = false),
                        Field("f", { opt(Str) }, optional = false, nullable = true),
                        Field("u", { Int32 }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        Field("s", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> MathItem.G(a[1] as String?, a[2] as Int, a[3] as Int, a[4] as Int, a[5] as Int) },
                        { v -> arrayOf("g", v.f, v.u, v.x, v.y, v.s) },
                    )),
                Variant("l", MathItem.L::class.java, obj(
                        listOf(
                        Field("t", { tag("l") }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        Field("w", { Int32 }, optional = false, nullable = false),
                        Field("th", { Int32 }, optional = false, nullable = false),
                        Field("dash", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> MathItem.L(a[1] as Int, a[2] as Int, a[3] as Int, a[4] as Int, a[5] as Boolean) },
                        { v -> arrayOf("l", v.x, v.y, v.w, v.th, v.dash) },
                    )),
                Variant("r", MathItem.R::class.java, obj(
                        listOf(
                        Field("t", { tag("r") }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        Field("w", { Int32 }, optional = false, nullable = false),
                        Field("h", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> MathItem.R(a[1] as Int, a[2] as Int, a[3] as Int, a[4] as Int) },
                        { v -> arrayOf("r", v.x, v.y, v.w, v.h) },
                    )),
                Variant("p", MathItem.P::class.java, obj(
                        listOf(
                        Field("t", { tag("p") }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        Field("fill", { Bool }, optional = false, nullable = false),
                        Field("d", { arr(MathPath.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MathItem.P(a[1] as Int, a[2] as Int, a[3] as Boolean, a[4] as List<MathPath>) },
                        { v -> arrayOf("p", v.x, v.y, v.fill, v.d) },
                    )),
                ),
            )
    }
}

sealed interface MathPath {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class M(
        val x: Int,
        val y: Int,
    ) : MathPath, Ordered {
        override val t: String get() = "m"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class L(
        val x: Int,
        val y: Int,
    ) : MathPath, Ordered {
        override val t: String get() = "l"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class C(
        val x1: Int,
        val y1: Int,
        val x2: Int,
        val y2: Int,
        val x: Int,
        val y: Int,
    ) : MathPath, Ordered {
        override val t: String get() = "c"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Q(
        val x1: Int,
        val y1: Int,
        val x: Int,
        val y: Int,
    ) : MathPath, Ordered {
        override val t: String get() = "q"
        override var wireOrder: IntArray? = null
    }
    data object Z : MathPath {
        override val t: String get() = "z"
    }

    companion object {
        val ADAPTER: JsonAdapter<MathPath> =
            tagged<MathPath>(
                "t",
                listOf(
                Variant("m", MathPath.M::class.java, obj(
                        listOf(
                        Field("t", { tag("m") }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> MathPath.M(a[1] as Int, a[2] as Int) },
                        { v -> arrayOf("m", v.x, v.y) },
                    )),
                Variant("l", MathPath.L::class.java, obj(
                        listOf(
                        Field("t", { tag("l") }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> MathPath.L(a[1] as Int, a[2] as Int) },
                        { v -> arrayOf("l", v.x, v.y) },
                    )),
                Variant("c", MathPath.C::class.java, obj(
                        listOf(
                        Field("t", { tag("c") }, optional = false, nullable = false),
                        Field("x1", { Int32 }, optional = false, nullable = false),
                        Field("y1", { Int32 }, optional = false, nullable = false),
                        Field("x2", { Int32 }, optional = false, nullable = false),
                        Field("y2", { Int32 }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> MathPath.C(a[1] as Int, a[2] as Int, a[3] as Int, a[4] as Int, a[5] as Int, a[6] as Int) },
                        { v -> arrayOf("c", v.x1, v.y1, v.x2, v.y2, v.x, v.y) },
                    )),
                Variant("q", MathPath.Q::class.java, obj(
                        listOf(
                        Field("t", { tag("q") }, optional = false, nullable = false),
                        Field("x1", { Int32 }, optional = false, nullable = false),
                        Field("y1", { Int32 }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> MathPath.Q(a[1] as Int, a[2] as Int, a[3] as Int, a[4] as Int) },
                        { v -> arrayOf("q", v.x1, v.y1, v.x, v.y) },
                    )),
                Variant("z", MathPath.Z::class.java, obj(
                        listOf(
                        Field("t", { tag("z") }, optional = false, nullable = false),
                        ),
                        { MathPath.Z },
                        { arrayOf("z") },
                    )),
                ),
            )
    }
}

enum class McpReadEntryScope(val wire: String) {
    USER("user"),
    LOCAL("local"),
    PROJECT("project"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<McpReadEntryScope> = enumOf(entries) { it.wire }
    }
}

enum class McpReadEntryStatus(val wire: String) {
    NEEDS_LOGIN("needsLogin"),
    DISABLED("disabled"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<McpReadEntryStatus> = enumOf(entries) { it.wire }
    }
}

enum class MdAlign(val wire: String) {
    NONE("none"),
    LEFT("left"),
    CENTER("center"),
    RIGHT("right"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<MdAlign> = enumOf(entries) { it.wire }
    }
}

sealed interface MdBlock {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class P(
        val k: kotlin.collections.List<Inl>,
    ) : MdBlock, Ordered {
        override val t: String get() = "p"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class H(
        val level: Int,
        val k: kotlin.collections.List<Inl>,
    ) : MdBlock, Ordered {
        override val t: String get() = "h"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Code(
        val lang: String?,
        val x: String,
        val cont: Boolean,
    ) : MdBlock, Ordered {
        override val t: String get() = "code"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Math(
        val tex: String,
        val m: MathBox?,
    ) : MdBlock, Ordered {
        override val t: String get() = "math"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class List(
        val start: Int?,
        val tight: Boolean,
        val items: kotlin.collections.List<MdItem>,
    ) : MdBlock, Ordered {
        override val t: String get() = "list"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Quote(
        val blocks: kotlin.collections.List<MdBlock>,
    ) : MdBlock, Ordered {
        override val t: String get() = "quote"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Alert(
        val kind: AlertKind,
        val blocks: kotlin.collections.List<MdBlock>,
    ) : MdBlock, Ordered {
        override val t: String get() = "alert"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Table(
        val align: kotlin.collections.List<MdAlign>,
        val head: kotlin.collections.List<kotlin.collections.List<Inl>>,
        val rows: kotlin.collections.List<kotlin.collections.List<kotlin.collections.List<Inl>>>,
    ) : MdBlock, Ordered {
        override val t: String get() = "table"
        override var wireOrder: IntArray? = null
    }
    data object Rule : MdBlock {
        override val t: String get() = "rule"
    }
    @Suppress("UNCHECKED_CAST")
    data class Notes(
        val items: kotlin.collections.List<MdNote>,
    ) : MdBlock, Ordered {
        override val t: String get() = "notes"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<MdBlock> =
            tagged<MdBlock>(
                "t",
                listOf(
                Variant("p", MdBlock.P::class.java, obj(
                        listOf(
                        Field("t", { tag("p") }, optional = false, nullable = false),
                        Field("k", { arr(Inl.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.P(a[1] as kotlin.collections.List<Inl>) },
                        { v -> arrayOf("p", v.k) },
                    )),
                Variant("h", MdBlock.H::class.java, obj(
                        listOf(
                        Field("t", { tag("h") }, optional = false, nullable = false),
                        Field("level", { Int32 }, optional = false, nullable = false),
                        Field("k", { arr(Inl.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.H(a[1] as Int, a[2] as kotlin.collections.List<Inl>) },
                        { v -> arrayOf("h", v.level, v.k) },
                    )),
                Variant("code", MdBlock.Code::class.java, obj(
                        listOf(
                        Field("t", { tag("code") }, optional = false, nullable = false),
                        Field("lang", { opt(Str) }, optional = false, nullable = true),
                        Field("x", { Str }, optional = false, nullable = false),
                        Field("cont", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.Code(a[1] as String?, a[2] as String, a[3] as Boolean) },
                        { v -> arrayOf("code", v.lang, v.x, v.cont) },
                    )),
                Variant("math", MdBlock.Math::class.java, obj(
                        listOf(
                        Field("t", { tag("math") }, optional = false, nullable = false),
                        Field("tex", { Str }, optional = false, nullable = false),
                        Field("m", { opt(MathBox.ADAPTER) }, optional = false, nullable = true),
                        ),
                        { a -> MdBlock.Math(a[1] as String, a[2] as MathBox?) },
                        { v -> arrayOf("math", v.tex, v.m) },
                    )),
                Variant("list", MdBlock.List::class.java, obj(
                        listOf(
                        Field("t", { tag("list") }, optional = false, nullable = false),
                        Field("start", { opt(Int32) }, optional = false, nullable = true),
                        Field("tight", { Bool }, optional = false, nullable = false),
                        Field("items", { arr(MdItem.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.List(a[1] as Int?, a[2] as Boolean, a[3] as kotlin.collections.List<MdItem>) },
                        { v -> arrayOf("list", v.start, v.tight, v.items) },
                    )),
                Variant("quote", MdBlock.Quote::class.java, obj(
                        listOf(
                        Field("t", { tag("quote") }, optional = false, nullable = false),
                        Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.Quote(a[1] as kotlin.collections.List<MdBlock>) },
                        { v -> arrayOf("quote", v.blocks) },
                    )),
                Variant("alert", MdBlock.Alert::class.java, obj(
                        listOf(
                        Field("t", { tag("alert") }, optional = false, nullable = false),
                        Field("kind", { AlertKind.ADAPTER }, optional = false, nullable = false),
                        Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.Alert(a[1] as AlertKind, a[2] as kotlin.collections.List<MdBlock>) },
                        { v -> arrayOf("alert", v.kind, v.blocks) },
                    )),
                Variant("table", MdBlock.Table::class.java, obj(
                        listOf(
                        Field("t", { tag("table") }, optional = false, nullable = false),
                        Field("align", { arr(MdAlign.ADAPTER) }, optional = false, nullable = false),
                        Field("head", { arr(arr(Inl.ADAPTER)) }, optional = false, nullable = false),
                        Field("rows", { arr(arr(arr(Inl.ADAPTER))) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.Table(a[1] as kotlin.collections.List<MdAlign>, a[2] as kotlin.collections.List<kotlin.collections.List<Inl>>, a[3] as kotlin.collections.List<kotlin.collections.List<kotlin.collections.List<Inl>>>) },
                        { v -> arrayOf("table", v.align, v.head, v.rows) },
                    )),
                Variant("rule", MdBlock.Rule::class.java, obj(
                        listOf(
                        Field("t", { tag("rule") }, optional = false, nullable = false),
                        ),
                        { MdBlock.Rule },
                        { arrayOf("rule") },
                    )),
                Variant("notes", MdBlock.Notes::class.java, obj(
                        listOf(
                        Field("t", { tag("notes") }, optional = false, nullable = false),
                        Field("items", { arr(MdNote.ADAPTER) }, optional = false, nullable = false),
                        ),
                        { a -> MdBlock.Notes(a[1] as kotlin.collections.List<MdNote>) },
                        { v -> arrayOf("notes", v.items) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class MdItem(
    val task: Boolean?,
    val blocks: List<MdBlock>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MdItem> = obj(
            listOf(
            Field("task", { opt(Bool) }, optional = false, nullable = true),
            Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MdItem(a[0] as Boolean?, a[1] as List<MdBlock>) },
            { v -> arrayOf(v.task, v.blocks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MdNote(
    val n: Int,
    val blocks: List<MdBlock>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MdNote> = obj(
            listOf(
            Field("n", { Int32 }, optional = false, nullable = false),
            Field("blocks", { arr(MdBlock.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> MdNote(a[0] as Int, a[1] as List<MdBlock>) },
            { v -> arrayOf(v.n, v.blocks) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class MenuEntry(
    val id: String,
    val text: String,
    val enabled: Boolean,
    val why: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<MenuEntry> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("enabled", { Bool }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> MenuEntry(a[0] as String, a[1] as String, a[2] as Boolean, a[3] as String?) },
            { v -> arrayOf(v.id, v.text, v.enabled, v.why) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Moved(
    val call: Long,
    val done: Long,
    val total: Long?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Moved> = obj(
            listOf(
            Field("call", { Lng }, optional = false, nullable = false),
            Field("done", { U64 }, optional = false, nullable = false),
            Field("total", { opt(U64) }, optional = false, nullable = true),
            ),
            { a -> Moved(a[0] as Long, a[1] as Long, a[2] as Long?) },
            { v -> arrayOf(v.call, v.done, v.total) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Needs(
    val kind: NeedsKind,
    val tool: String?,
    val call: String?,
    val what: String?,
    val text: String,
    val head: String,
    val headCode: String?,
    val tone: Tone,
    val rank: Long,
    val sinceMs: Long?,
    val ask: NeedsAsk?,
    val manualText: String?,
    val askHead: String? = null,
    val askPage: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Needs> = obj(
            listOf(
            Field("kind", { NeedsKind.ADAPTER }, optional = false, nullable = false),
            Field("tool", { opt(Str) }, optional = false, nullable = true),
            Field("call", { opt(Str) }, optional = false, nullable = true),
            Field("what", { opt(Str) }, optional = false, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            Field("head", { Str }, optional = false, nullable = false),
            Field("headCode", { opt(Str) }, optional = false, nullable = true),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("rank", { U64 }, optional = false, nullable = false),
            Field("sinceMs", { opt(U64) }, optional = false, nullable = true),
            Field("ask", { opt(NeedsAsk.ADAPTER) }, optional = false, nullable = true),
            Field("manualText", { opt(Str) }, optional = false, nullable = true),
            Field("askHead", { opt(Str) }, optional = true, nullable = true),
            Field("askPage", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> Needs(a[0] as NeedsKind, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String, a[5] as String, a[6] as String?, a[7] as Tone, a[8] as Long, a[9] as Long?, a[10] as NeedsAsk?, a[11] as String?, a[12] as String?, a[13] as String?) },
            { v -> arrayOf(v.kind, v.tool, v.call, v.what, v.text, v.head, v.headCode, v.tone, v.rank, v.sinceMs, v.ask, v.manualText, v.askHead, v.askPage) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsAsk(
    val id: String,
    val kind: AskKind,
    val tool: String,
    val run: NeedsAskRun?,
    val what: String?,
    val detail: String,
    val choices: List<NeedsChoice>,
    val questions: List<NeedsQuestion>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsAsk> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("kind", { AskKind.ADAPTER }, optional = false, nullable = false),
            Field("tool", { Str }, optional = false, nullable = false),
            Field("run", { opt(NeedsAskRun.ADAPTER) }, optional = false, nullable = true),
            Field("what", { opt(Str) }, optional = false, nullable = true),
            Field("detail", { Str }, optional = false, nullable = false),
            Field("choices", { arr(NeedsChoice.ADAPTER) }, optional = false, nullable = false),
            Field("questions", { arr(NeedsQuestion.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> NeedsAsk(a[0] as String, a[1] as AskKind, a[2] as String, a[3] as NeedsAskRun?, a[4] as String?, a[5] as String, a[6] as List<NeedsChoice>, a[7] as List<NeedsQuestion>) },
            { v -> arrayOf(v.id, v.kind, v.tool, v.run, v.what, v.detail, v.choices, v.questions) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsAskRun(
    val id: String,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsAskRun> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> NeedsAskRun(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.id, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsChoice(
    val id: String,
    val text: String,
    val look: NeedsChoiceLook,
    val note: NeedsNote,
    val row: NeedsChoiceRow,
    val picks: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsChoice> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("look", { NeedsChoiceLook.ADAPTER }, optional = false, nullable = false),
            Field("note", { NeedsNote.ADAPTER }, optional = false, nullable = false),
            Field("row", { NeedsChoiceRow.ADAPTER }, optional = false, nullable = false),
            Field("picks", { Bool }, optional = false, nullable = false),
            ),
            { a -> NeedsChoice(a[0] as String, a[1] as String, a[2] as NeedsChoiceLook, a[3] as NeedsNote, a[4] as NeedsChoiceRow, a[5] as Boolean) },
            { v -> arrayOf(v.id, v.text, v.look, v.note, v.row, v.picks) },
        )
    }
}

enum class NeedsChoiceLook(val wire: String) {
    MAIN("main"),
    DANGER("danger"),
    PLAIN("plain"),
    GHOST("ghost"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<NeedsChoiceLook> = enumOf(entries) { it.wire }
    }
}

enum class NeedsChoiceRow(val wire: String) {
    MAIN("main"),
    HOLD("hold"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<NeedsChoiceRow> = enumOf(entries) { it.wire }
    }
}

enum class NeedsKind(val wire: String) {
    APPROVE("approve"),
    ANSWER("answer"),
    PLAN("plan"),
    NETWORK("network"),
    WORKER("worker"),
    GOAL("goal"),
    CHOOSE("choose"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<NeedsKind> = enumOf(entries) { it.wire }
    }
}

enum class NeedsNote(val wire: String) {
    NONE("none"),
    OPTIONAL("optional"),
    REQUIRED("required"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<NeedsNote> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsQuestion(
    val id: String,
    val text: String,
    val head: String?,
    val multi: Boolean,
    val options: List<NeedsQuestionOption>,
    val other: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsQuestion> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("head", { opt(Str) }, optional = false, nullable = true),
            Field("multi", { Bool }, optional = false, nullable = false),
            Field("options", { arr(NeedsQuestionOption.ADAPTER) }, optional = false, nullable = false),
            Field("other", { Bool }, optional = false, nullable = false),
            ),
            { a -> NeedsQuestion(a[0] as String, a[1] as String, a[2] as String?, a[3] as Boolean, a[4] as List<NeedsQuestionOption>, a[5] as Boolean) },
            { v -> arrayOf(v.id, v.text, v.head, v.multi, v.options, v.other) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class NeedsQuestionOption(
    val id: String,
    val text: String,
    val detail: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<NeedsQuestionOption> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("detail", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> NeedsQuestionOption(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.id, v.text, v.detail) },
        )
    }
}

data object NoArgs {
    val ADAPTER: JsonAdapter<NoArgs> = obj(emptyList(), { NoArgs }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class OriginSessionsListedPayload(
    val origin: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OriginSessionsListedPayload> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            ),
            { a -> OriginSessionsListedPayload(a[0] as String) },
            { v -> arrayOf(v.origin) },
        )
    }
}

sealed interface OsOpen {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Path(
        val path: String,
    ) : OsOpen, Ordered {
        override val kind: String get() = "path"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Reveal(
        val path: String,
    ) : OsOpen, Ordered {
        override val kind: String get() = "reveal"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Url(
        val url: String,
    ) : OsOpen, Ordered {
        override val kind: String get() = "url"
        override var wireOrder: IntArray? = null
    }
    data object LogFile : OsOpen {
        override val kind: String get() = "logFile"
    }

    companion object {
        val ADAPTER: JsonAdapter<OsOpen> =
            tagged<OsOpen>(
                "kind",
                listOf(
                Variant("path", OsOpen.Path::class.java, obj(
                        listOf(
                        Field("kind", { tag("path") }, optional = false, nullable = false),
                        Field("path", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OsOpen.Path(a[1] as String) },
                        { v -> arrayOf("path", v.path) },
                    )),
                Variant("reveal", OsOpen.Reveal::class.java, obj(
                        listOf(
                        Field("kind", { tag("reveal") }, optional = false, nullable = false),
                        Field("path", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OsOpen.Reveal(a[1] as String) },
                        { v -> arrayOf("reveal", v.path) },
                    )),
                Variant("url", OsOpen.Url::class.java, obj(
                        listOf(
                        Field("kind", { tag("url") }, optional = false, nullable = false),
                        Field("url", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OsOpen.Url(a[1] as String) },
                        { v -> arrayOf("url", v.url) },
                    )),
                Variant("logFile", OsOpen.LogFile::class.java, obj(
                        listOf(
                        Field("kind", { tag("logFile") }, optional = false, nullable = false),
                        ),
                        { OsOpen.LogFile },
                        { arrayOf("logFile") },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxDown(
    val heldSaid: String,
    val withdrawHeld: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxDown> = obj(
            listOf(
            Field("heldSaid", { Str }, optional = false, nullable = false),
            Field("withdrawHeld", { Str }, optional = false, nullable = false),
            ),
            { a -> OutboxDown(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.heldSaid, v.withdrawHeld) },
        )
    }
}

enum class OutboxDue(val wire: String) {
    RESEND("resend"),
    ASK_WITHDRAW("askWithdraw"),
    LEAVE("leave"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OutboxDue> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxDueAsk(
    val items: List<OutboxItem>,
    val now: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxDueAsk> = obj(
            listOf(
            Field("items", { arr(OutboxItem.ADAPTER) }, optional = false, nullable = false),
            Field("now", { Lng }, optional = false, nullable = false),
            ),
            { a -> OutboxDueAsk(a[0] as List<OutboxItem>, a[1] as Long) },
            { v -> arrayOf(v.items, v.now) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxDues(
    val due: List<OutboxDue>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxDues> = obj(
            listOf(
            Field("due", { arr(OutboxDue.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> OutboxDues(a[0] as List<OutboxDue>) },
            { v -> arrayOf(v.due) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxEdits(
    val held: List<String>,
    val unclear: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxEdits> = obj(
            listOf(
            Field("held", { arr(Str) }, optional = false, nullable = false),
            Field("unclear", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> OutboxEdits(a[0] as List<String>, a[1] as List<String>) },
            { v -> arrayOf(v.held, v.unclear) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxEditsAsk(
    val items: List<OutboxItem>,
    val to: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxEditsAsk> = obj(
            listOf(
            Field("items", { arr(OutboxItem.ADAPTER) }, optional = false, nullable = false),
            Field("to", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> OutboxEditsAsk(a[0] as List<OutboxItem>, a[1] as List<String>) },
            { v -> arrayOf(v.items, v.to) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxItem(
    val id: String,
    val sid: String,
    val text: String,
    val rewind: Rewind?,
    val bornMs: Long?,
    val refused: String?,
    val withdrawing: Boolean,
    val unclear: Boolean,
    val handed: Boolean,
    val opening: Boolean,
    val flying: Boolean,
    val asking: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxItem> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("sid", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            Field("rewind", { opt(Rewind.ADAPTER) }, optional = false, nullable = true),
            Field("bornMs", { opt(Lng) }, optional = false, nullable = true),
            Field("refused", { opt(Str) }, optional = false, nullable = true),
            Field("withdrawing", { Bool }, optional = false, nullable = false),
            Field("unclear", { Bool }, optional = false, nullable = false),
            Field("handed", { Bool }, optional = false, nullable = false),
            Field("opening", { Bool }, optional = false, nullable = false),
            Field("flying", { Bool }, optional = false, nullable = false),
            Field("asking", { Bool }, optional = false, nullable = false),
            ),
            { a -> OutboxItem(a[0] as String, a[1] as String, a[2] as String, a[3] as Rewind?, a[4] as Long?, a[5] as String?, a[6] as Boolean, a[7] as Boolean, a[8] as Boolean, a[9] as Boolean, a[10] as Boolean, a[11] as Boolean) },
            { v -> arrayOf(v.id, v.sid, v.text, v.rewind, v.bornMs, v.refused, v.withdrawing, v.unclear, v.handed, v.opening, v.flying, v.asking) },
        )
    }
}

sealed interface OutboxPutReply {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    val said: String

    @Suppress("UNCHECKED_CAST")
    data class Receipt(
        override val said: String,
    ) : OutboxPutReply, Ordered {
        override val kind: String get() = "receipt"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Code(
        val code: String,
        override val said: String,
    ) : OutboxPutReply, Ordered {
        override val kind: String get() = "code"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class NoAnswer(
        override val said: String,
    ) : OutboxPutReply, Ordered {
        override val kind: String get() = "noAnswer"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxPutReply> =
            tagged<OutboxPutReply>(
                "kind",
                listOf(
                Variant("receipt", OutboxPutReply.Receipt::class.java, obj(
                        listOf(
                        Field("kind", { tag("receipt") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxPutReply.Receipt(a[1] as String) },
                        { v -> arrayOf("receipt", v.said) },
                    )),
                Variant("code", OutboxPutReply.Code::class.java, obj(
                        listOf(
                        Field("kind", { tag("code") }, optional = false, nullable = false),
                        Field("code", { Str }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxPutReply.Code(a[1] as String, a[2] as String) },
                        { v -> arrayOf("code", v.code, v.said) },
                    )),
                Variant("noAnswer", OutboxPutReply.NoAnswer::class.java, obj(
                        listOf(
                        Field("kind", { tag("noAnswer") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxPutReply.NoAnswer(a[1] as String) },
                        { v -> arrayOf("noAnswer", v.said) },
                    )),
                ),
            )
    }
}

sealed interface OutboxPutTry {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Receipt(
        val said: String,
    ) : OutboxPutTry, Ordered {
        override val kind: String get() = "receipt"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Refused(
        val said: String,
    ) : OutboxPutTry, Ordered {
        override val kind: String get() = "refused"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class NoReceipt(
        val said: String,
    ) : OutboxPutTry, Ordered {
        override val kind: String get() = "noReceipt"
        override var wireOrder: IntArray? = null
    }
    data object Cut : OutboxPutTry {
        override val kind: String get() = "cut"
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxPutTry> =
            tagged<OutboxPutTry>(
                "kind",
                listOf(
                Variant("receipt", OutboxPutTry.Receipt::class.java, obj(
                        listOf(
                        Field("kind", { tag("receipt") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxPutTry.Receipt(a[1] as String) },
                        { v -> arrayOf("receipt", v.said) },
                    )),
                Variant("refused", OutboxPutTry.Refused::class.java, obj(
                        listOf(
                        Field("kind", { tag("refused") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxPutTry.Refused(a[1] as String) },
                        { v -> arrayOf("refused", v.said) },
                    )),
                Variant("noReceipt", OutboxPutTry.NoReceipt::class.java, obj(
                        listOf(
                        Field("kind", { tag("noReceipt") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxPutTry.NoReceipt(a[1] as String) },
                        { v -> arrayOf("noReceipt", v.said) },
                    )),
                Variant("cut", OutboxPutTry.Cut::class.java, obj(
                        listOf(
                        Field("kind", { tag("cut") }, optional = false, nullable = false),
                        ),
                        { OutboxPutTry.Cut },
                        { arrayOf("cut") },
                    )),
                ),
            )
    }
}

sealed interface OutboxRead {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class List(
        val list: QueueList,
    ) : OutboxRead, Ordered {
        override val kind: String get() = "list"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val said: String,
    ) : OutboxRead, Ordered {
        override val kind: String get() = "failed"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxRead> =
            tagged<OutboxRead>(
                "kind",
                listOf(
                Variant("list", OutboxRead.List::class.java, obj(
                        listOf(
                        Field("kind", { tag("list") }, optional = false, nullable = false),
                        Field("list", { QueueList.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> OutboxRead.List(a[1] as QueueList) },
                        { v -> arrayOf("list", v.list) },
                    )),
                Variant("failed", OutboxRead.Failed::class.java, obj(
                        listOf(
                        Field("kind", { tag("failed") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxRead.Failed(a[1] as String) },
                        { v -> arrayOf("failed", v.said) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxRows(
    val rows: List<OutboxRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxRows> = obj(
            listOf(
            Field("rows", { arr(OutboxRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> OutboxRows(a[0] as List<OutboxRow>) },
            { v -> arrayOf(v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxRowsAsk(
    val items: List<OutboxItem>,
    val down: OutboxDown?,
    val now: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxRowsAsk> = obj(
            listOf(
            Field("items", { arr(OutboxItem.ADAPTER) }, optional = false, nullable = false),
            Field("down", { opt(OutboxDown.ADAPTER) }, optional = false, nullable = true),
            Field("now", { Lng }, optional = false, nullable = false),
            ),
            { a -> OutboxRowsAsk(a[0] as List<OutboxItem>, a[1] as OutboxDown?, a[2] as Long) },
            { v -> arrayOf(v.items, v.down, v.now) },
        )
    }
}

sealed interface OutboxSettle {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Land(
        val said: String,
    ) : OutboxSettle, Ordered {
        override val kind: String get() = "land"
        override var wireOrder: IntArray? = null
    }
    data object Sent : OutboxSettle {
        override val kind: String get() = "sent"
    }
    @Suppress("UNCHECKED_CAST")
    data class Refuse(
        val said: String,
    ) : OutboxSettle, Ordered {
        override val kind: String get() = "refuse"
        override var wireOrder: IntArray? = null
    }
    data object Unclear : OutboxSettle {
        override val kind: String get() = "unclear"
    }
    @Suppress("UNCHECKED_CAST")
    data class Keep(
        val said: String,
    ) : OutboxSettle, Ordered {
        override val kind: String get() = "keep"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Gone(
        val receipt: Boolean,
        val announce: Boolean,
    ) : OutboxSettle, Ordered {
        override val kind: String get() = "gone"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxSettle> =
            tagged<OutboxSettle>(
                "kind",
                listOf(
                Variant("land", OutboxSettle.Land::class.java, obj(
                        listOf(
                        Field("kind", { tag("land") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxSettle.Land(a[1] as String) },
                        { v -> arrayOf("land", v.said) },
                    )),
                Variant("sent", OutboxSettle.Sent::class.java, obj(
                        listOf(
                        Field("kind", { tag("sent") }, optional = false, nullable = false),
                        ),
                        { OutboxSettle.Sent },
                        { arrayOf("sent") },
                    )),
                Variant("refuse", OutboxSettle.Refuse::class.java, obj(
                        listOf(
                        Field("kind", { tag("refuse") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxSettle.Refuse(a[1] as String) },
                        { v -> arrayOf("refuse", v.said) },
                    )),
                Variant("unclear", OutboxSettle.Unclear::class.java, obj(
                        listOf(
                        Field("kind", { tag("unclear") }, optional = false, nullable = false),
                        ),
                        { OutboxSettle.Unclear },
                        { arrayOf("unclear") },
                    )),
                Variant("keep", OutboxSettle.Keep::class.java, obj(
                        listOf(
                        Field("kind", { tag("keep") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxSettle.Keep(a[1] as String) },
                        { v -> arrayOf("keep", v.said) },
                    )),
                Variant("gone", OutboxSettle.Gone::class.java, obj(
                        listOf(
                        Field("kind", { tag("gone") }, optional = false, nullable = false),
                        Field("receipt", { Bool }, optional = false, nullable = false),
                        Field("announce", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> OutboxSettle.Gone(a[1] as Boolean, a[2] as Boolean) },
                        { v -> arrayOf("gone", v.receipt, v.announce) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxSettleAsk(
    val at: OutboxWhere,
    val tried: OutboxPutTry,
    val read: OutboxRead?,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxSettleAsk> = obj(
            listOf(
            Field("at", { OutboxWhere.ADAPTER }, optional = false, nullable = false),
            Field("tried", { OutboxPutTry.ADAPTER }, optional = false, nullable = false),
            Field("read", { opt(OutboxRead.ADAPTER) }, optional = false, nullable = true),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> OutboxSettleAsk(a[0] as OutboxWhere, a[1] as OutboxPutTry, a[2] as OutboxRead?, a[3] as String) },
            { v -> arrayOf(v.at, v.tried, v.read, v.id) },
        )
    }
}

enum class OutboxTone(val wire: String) {
    PLAIN("plain"),
    FAINT("faint"),
    REFUSED("refused"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OutboxTone> = enumOf(entries) { it.wire }
    }
}

enum class OutboxWhere(val wire: String) {
    HERE("here"),
    WENT_IN("wentIn"),
    RECALLED("recalled"),
    DROPPED("dropped"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<OutboxWhere> = enumOf(entries) { it.wire }
    }
}

sealed interface OutboxWithdraw {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Ignore : OutboxWithdraw {
        override val kind: String get() = "ignore"
    }
    data object Back : OutboxWithdraw {
        override val kind: String get() = "back"
    }
    @Suppress("UNCHECKED_CAST")
    data class LostUnclear(
        val said: String,
    ) : OutboxWithdraw, Ordered {
        override val kind: String get() = "lostUnclear"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Ask(
        val resumed: Boolean,
    ) : OutboxWithdraw, Ordered {
        override val kind: String get() = "ask"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxWithdraw> =
            tagged<OutboxWithdraw>(
                "kind",
                listOf(
                Variant("ignore", OutboxWithdraw.Ignore::class.java, obj(
                        listOf(
                        Field("kind", { tag("ignore") }, optional = false, nullable = false),
                        ),
                        { OutboxWithdraw.Ignore },
                        { arrayOf("ignore") },
                    )),
                Variant("back", OutboxWithdraw.Back::class.java, obj(
                        listOf(
                        Field("kind", { tag("back") }, optional = false, nullable = false),
                        ),
                        { OutboxWithdraw.Back },
                        { arrayOf("back") },
                    )),
                Variant("lostUnclear", OutboxWithdraw.LostUnclear::class.java, obj(
                        listOf(
                        Field("kind", { tag("lostUnclear") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxWithdraw.LostUnclear(a[1] as String) },
                        { v -> arrayOf("lostUnclear", v.said) },
                    )),
                Variant("ask", OutboxWithdraw.Ask::class.java, obj(
                        listOf(
                        Field("kind", { tag("ask") }, optional = false, nullable = false),
                        Field("resumed", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> OutboxWithdraw.Ask(a[1] as Boolean) },
                        { v -> arrayOf("ask", v.resumed) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class OutboxWithdrawAsk(
    val resumed: Boolean,
    val answer: QueueCancelled?,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<OutboxWithdrawAsk> = obj(
            listOf(
            Field("resumed", { Bool }, optional = false, nullable = false),
            Field("answer", { opt(QueueCancelled.ADAPTER) }, optional = false, nullable = true),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> OutboxWithdrawAsk(a[0] as Boolean, a[1] as QueueCancelled?, a[2] as String) },
            { v -> arrayOf(v.resumed, v.answer, v.said) },
        )
    }
}

sealed interface OutboxWithdrawEnd {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    data object Back : OutboxWithdrawEnd {
        override val kind: String get() = "back"
    }
    @Suppress("UNCHECKED_CAST")
    data class In(
        val said: String,
    ) : OutboxWithdrawEnd, Ordered {
        override val kind: String get() = "in"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Lost(
        val said: String,
        val keep: Boolean,
    ) : OutboxWithdrawEnd, Ordered {
        override val kind: String get() = "lost"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<OutboxWithdrawEnd> =
            tagged<OutboxWithdrawEnd>(
                "kind",
                listOf(
                Variant("back", OutboxWithdrawEnd.Back::class.java, obj(
                        listOf(
                        Field("kind", { tag("back") }, optional = false, nullable = false),
                        ),
                        { OutboxWithdrawEnd.Back },
                        { arrayOf("back") },
                    )),
                Variant("in", OutboxWithdrawEnd.In::class.java, obj(
                        listOf(
                        Field("kind", { tag("in") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> OutboxWithdrawEnd.In(a[1] as String) },
                        { v -> arrayOf("in", v.said) },
                    )),
                Variant("lost", OutboxWithdrawEnd.Lost::class.java, obj(
                        listOf(
                        Field("kind", { tag("lost") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("keep", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> OutboxWithdrawEnd.Lost(a[1] as String, a[2] as Boolean) },
                        { v -> arrayOf("lost", v.said, v.keep) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class PhoneMenu(
    val bar: List<MenuEntry>,
    val more: List<MenuEntry>,
    val tap: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PhoneMenu> = obj(
            listOf(
            Field("bar", { arr(MenuEntry.ADAPTER) }, optional = false, nullable = false),
            Field("more", { arr(MenuEntry.ADAPTER) }, optional = false, nullable = false),
            Field("tap", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> PhoneMenu(a[0] as List<MenuEntry>, a[1] as List<MenuEntry>, a[2] as String?) },
            { v -> arrayOf(v.bar, v.more, v.tap) },
        )
    }
}

enum class PlaceAnswerAction(val wire: String) {
    PLACE("place"),
    KEEP("keep"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlaceAnswerAction> = enumOf(entries) { it.wire }
    }
}

enum class PlanAuditBy(val wire: String) {
    PERSON("person"),
    AGENT("agent"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanAuditBy> = enumOf(entries) { it.wire }
    }
}

enum class PlanAuditStatus(val wire: String) {
    DONE("done"),
    FAILED("failed"),
    UNFINISHED("unfinished"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanAuditStatus> = enumOf(entries) { it.wire }
    }
}

enum class PlanCellStatusCode(val wire: String) {
    DONE("done"),
    OPEN("open"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanCellStatusCode> = enumOf(entries) { it.wire }
    }
}

enum class PlanCommandReqCmd(val wire: String) {
    CONTINUE("continue"),
    PAUSE("pause"),
    ADOPT("adopt"),
    RENDER("render"),
    REPO("repo"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanCommandReqCmd> = enumOf(entries) { it.wire }
    }
}

enum class PlanFileOwnerFileState(val wire: String) {
    OK("ok"),
    UNCOMMITTED("uncommitted"),
    MISSING("missing"),
    EMPTY("empty"),
    BROKEN("broken"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanFileOwnerFileState> = enumOf(entries) { it.wire }
    }
}

enum class PlanFileOwnerStatusCode(val wire: String) {
    DONE("done"),
    OPEN("open"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanFileOwnerStatusCode> = enumOf(entries) { it.wire }
    }
}

enum class PlanFileStateCode(val wire: String) {
    OK("ok"),
    UNCOMMITTED("uncommitted"),
    MISSING("missing"),
    EMPTY("empty"),
    BROKEN("broken"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanFileStateCode> = enumOf(entries) { it.wire }
    }
}

enum class PlanNeedKind(val wire: String) {
    TOP("top"),
    RED("red"),
    ENDED("ended"),
    ASK("ask"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanNeedKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanNeeds(
    val needs: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanNeeds> = obj(
            listOf(
            Field("needs", { U64 }, optional = false, nullable = false),
            ),
            { a -> PlanNeeds(a[0] as Long) },
            { v -> arrayOf(v.needs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanOpenPayload(
    val origin: String,
    val workspace: String,
    val slice: String,
    val id: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanOpenPayload> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("workspace", { Str }, optional = false, nullable = false),
            Field("slice", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            ),
            { a -> PlanOpenPayload(a[0] as String, a[1] as String, a[2] as String, a[3] as String) },
            { v -> arrayOf(v.origin, v.workspace, v.slice, v.id) },
        )
    }
}

enum class PlanPbCheckState(val wire: String) {
    OK("ok"),
    MISSING("missing"),
    NO_ENTRY("no_entry"),
    NOT_RUNNABLE("not_runnable"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanPbCheckState> = enumOf(entries) { it.wire }
    }
}

enum class PlanPbState(val wire: String) {
    OK("ok"),
    MISSING("missing"),
    UNSUPPORTED("unsupported"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanPbState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class PlanRef(
    val start: Int,
    val end: Int,
    val ids: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PlanRef> = obj(
            listOf(
            Field("start", { Int32 }, optional = false, nullable = false),
            Field("end", { Int32 }, optional = false, nullable = false),
            Field("ids", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> PlanRef(a[0] as Int, a[1] as Int, a[2] as List<String>) },
            { v -> arrayOf(v.start, v.end, v.ids) },
        )
    }
}

enum class PlanReturnReplyResult(val wire: String) {
    QUEUED("queued"),
    COPY("copy"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnReplyResult> = enumOf(entries) { it.wire }
    }
}

enum class PlanReturnReqTo(val wire: String) {
    OWNER("owner"),
    SIGNER("signer"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnReqTo> = enumOf(entries) { it.wire }
    }
}

enum class PlanReturnedBy(val wire: String) {
    CHILD("child"),
    BODY("body"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnedBy> = enumOf(entries) { it.wire }
    }
}

enum class PlanReturnedState(val wire: String) {
    RETURNED("returned"),
    UNSURE("unsure"),
    LANDED("landed"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanReturnedState> = enumOf(entries) { it.wire }
    }
}

enum class PlanSessionBlockVia(val wire: String) {
    SESSION("session"),
    SUBAGENT("subagent"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanSessionBlockVia> = enumOf(entries) { it.wire }
    }
}

enum class PlanSetsToOp(val wire: String) {
    ADD("add"),
    REMOVE("remove"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanSetsToOp> = enumOf(entries) { it.wire }
    }
}

enum class PlanWhoKind(val wire: String) {
    SESSION("session"),
    SUBAGENT("subagent"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<PlanWhoKind> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ProbeCell(
    val said: String,
    val tone: Tone,
    val segs: Segs,
    val end: ConnTestResult?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ProbeCell> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("segs", { Segs.ADAPTER }, optional = false, nullable = false),
            Field("end", { opt(ConnTestResult.ADAPTER) }, optional = false, nullable = true),
            ),
            { a -> ProbeCell(a[0] as String, a[1] as Tone, a[2] as Segs, a[3] as ConnTestResult?) },
            { v -> arrayOf(v.said, v.tone, v.segs, v.end) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class PtyOpts(
    val term: String,
    val cols: Int,
    val rows: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<PtyOpts> = obj(
            listOf(
            Field("term", { Str }, optional = false, nullable = false),
            Field("cols", { Int32 }, optional = false, nullable = false),
            Field("rows", { Int32 }, optional = false, nullable = false),
            ),
            { a -> PtyOpts(a[0] as String, a[1] as Int, a[2] as Int) },
            { v -> arrayOf(v.term, v.cols, v.rows) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Pulled(
    val bytes: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Pulled> = obj(
            listOf(
            Field("bytes", { U64 }, optional = false, nullable = false),
            ),
            { a -> Pulled(a[0] as Long) },
            { v -> arrayOf(v.bytes) },
        )
    }
}

enum class QueuePutOutcome(val wire: String) {
    QUEUED("queued"),
    SEEN("seen"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QueuePutOutcome> = enumOf(entries) { it.wire }
    }
}

enum class QueueState(val wire: String) {
    QUEUED("queued"),
    HANDED("handed"),
    UNDELIVERED("undelivered"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QueueState> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class QuietUnread(
    val text: String,
    val count: Int,
    val kinds: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuietUnread> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("count", { Int32 }, optional = false, nullable = false),
            Field("kinds", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> QuietUnread(a[0] as String, a[1] as Int, a[2] as List<String>) },
            { v -> arrayOf(v.text, v.count, v.kinds) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaAccountHead(
    val agent: String,
    val account: String,
    val kind: QuotaKind,
    val state: QuotaState,
    val stale: Boolean,
    val slots: List<SlotShow>,
    val login: LoginState,
    val windows: List<WindowShow>? = null,
    val usage: Usage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaAccountHead> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("state", { QuotaState.ADAPTER }, optional = false, nullable = false),
            Field("stale", { Bool }, optional = false, nullable = false),
            Field("slots", { arr(SlotShow.ADAPTER) }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("windows", { opt(arr(WindowShow.ADAPTER)) }, optional = true, nullable = true),
            Field("usage", { Usage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaAccountHead(a[0] as String, a[1] as String, a[2] as QuotaKind, a[3] as QuotaState, a[4] as Boolean, a[5] as List<SlotShow>, a[6] as LoginState, a[7] as List<WindowShow>?, a[8] as Usage) },
            { v -> arrayOf(v.agent, v.account, v.kind, v.state, v.stale, v.slots, v.login, v.windows, v.usage) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaCell(
    val text: String,
    val tone: Tone,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaCell> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaCell(a[0] as String, a[1] as Tone) },
            { v -> arrayOf(v.text, v.tone) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaShow(
    val kind: QuotaKind,
    val state: QuotaState,
    val stale: Boolean,
    val slots: List<SlotShow>,
    val login: LoginState,
    val windows: List<WindowShow>? = null,
    val usage: Usage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaShow> = obj(
            listOf(
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("state", { QuotaState.ADAPTER }, optional = false, nullable = false),
            Field("stale", { Bool }, optional = false, nullable = false),
            Field("slots", { arr(SlotShow.ADAPTER) }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("windows", { opt(arr(WindowShow.ADAPTER)) }, optional = true, nullable = true),
            Field("usage", { Usage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaShow(a[0] as QuotaKind, a[1] as QuotaState, a[2] as Boolean, a[3] as List<SlotShow>, a[4] as LoginState, a[5] as List<WindowShow>?, a[6] as Usage) },
            { v -> arrayOf(v.kind, v.state, v.stale, v.slots, v.login, v.windows, v.usage) },
        )
    }
}

enum class QuotaStatus(val wire: String) {
    ALLOWED("allowed"),
    WARNING("warning"),
    REJECTED("rejected"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<QuotaStatus> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class QuotaUnseenHead(
    val agent: String,
    val account: String,
    val kind: QuotaKind,
    val login: LoginState,
    val usage: QuotaUnseenUsage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<QuotaUnseenHead> = obj(
            listOf(
            Field("agent", { Str }, optional = false, nullable = false),
            Field("account", { Str }, optional = false, nullable = false),
            Field("kind", { QuotaKind.ADAPTER }, optional = false, nullable = false),
            Field("login", { LoginState.ADAPTER }, optional = false, nullable = false),
            Field("usage", { QuotaUnseenUsage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> QuotaUnseenHead(a[0] as String, a[1] as String, a[2] as QuotaKind, a[3] as LoginState, a[4] as QuotaUnseenUsage) },
            { v -> arrayOf(v.agent, v.account, v.kind, v.login, v.usage) },
        )
    }
}

enum class RecordCellPlugin(val wire: String) {
    TRANSLATE("translate"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RecordCellPlugin> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class RemoveAsk(
    val body: String? = null,
    val rows: List<InterruptRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RemoveAsk> = obj(
            listOf(
            Field("body", { opt(Str) }, optional = true, nullable = true),
            Field("rows", { arr(InterruptRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> RemoveAsk(a[0] as String?, a[1] as List<InterruptRow>) },
            { v -> arrayOf(v.body, v.rows) },
        )
    }
}

enum class RereadWhy(val wire: String) {
    TRUNCATED("truncated"),
    REWRITTEN("rewritten"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RereadWhy> = enumOf(entries) { it.wire }
    }
}

enum class RestartHint(val wire: String) {
    NONE("none"),
    NEEDS_RESTART("needs_restart"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RestartHint> = enumOf(entries) { it.wire }
    }
}

enum class RewindHow(val wire: String) {
    CONVERSATION("conversation"),
    CODE_AND_CONVERSATION("code_and_conversation"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RewindHow> = enumOf(entries) { it.wire }
    }
}

enum class RewindWhen(val wire: String) {
    AFTER_TURN("after_turn"),
    NOW("now"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RewindWhen> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class RotEditAddValue(
    val account: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditAddValue> = obj(
            listOf(
            Field("account", { Str }, optional = false, nullable = false),
            ),
            { a -> RotEditAddValue(a[0] as String) },
            { v -> arrayOf(v.account) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotEditMoveValue(
    val from: Long,
    val to: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditMoveValue> = obj(
            listOf(
            Field("from", { Lng }, optional = false, nullable = false),
            Field("to", { Lng }, optional = false, nullable = false),
            ),
            { a -> RotEditMoveValue(a[0] as Long, a[1] as Long) },
            { v -> arrayOf(v.from, v.to) },
        )
    }
}

data object RotEditPruneValue {
    val ADAPTER: JsonAdapter<RotEditPruneValue> = obj(emptyList(), { RotEditPruneValue }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class RotEditRemoveValue(
    val row: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditRemoveValue> = obj(
            listOf(
            Field("row", { Lng }, optional = false, nullable = false),
            ),
            { a -> RotEditRemoveValue(a[0] as Long) },
            { v -> arrayOf(v.row) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotEditResetValue(
    val key: String,
    val row: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditResetValue> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("row", { opt(Lng) }, optional = true, nullable = true),
            ),
            { a -> RotEditResetValue(a[0] as String, a[1] as Long?) },
            { v -> arrayOf(v.key, v.row) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotEditSameValue(
    val key: String,
    val row: Long? = null,
    val window: String,
    val same: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditSameValue> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("row", { opt(Lng) }, optional = true, nullable = true),
            Field("window", { Str }, optional = false, nullable = false),
            Field("same", { Bool }, optional = false, nullable = false),
            ),
            { a -> RotEditSameValue(a[0] as String, a[1] as Long?, a[2] as String, a[3] as Boolean) },
            { v -> arrayOf(v.key, v.row, v.window, v.same) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotEditSegValue(
    val key: String,
    val row: Long? = null,
    val window: String,
    val at: Long? = null,
    val seg: RotSeg? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditSegValue> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("row", { opt(Lng) }, optional = true, nullable = true),
            Field("window", { Str }, optional = false, nullable = false),
            Field("at", { opt(Lng) }, optional = true, nullable = true),
            Field("seg", { opt(RotSeg.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> RotEditSegValue(a[0] as String, a[1] as Long?, a[2] as String, a[3] as Long?, a[4] as RotSeg?) },
            { v -> arrayOf(v.key, v.row, v.window, v.at, v.seg) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotEditSetValue(
    val key: String,
    val row: Long? = null,
    val v: Raw,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotEditSetValue> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("row", { opt(Lng) }, optional = true, nullable = true),
            Field("v", { RawJson }, optional = false, nullable = false),
            ),
            { a -> RotEditSetValue(a[0] as String, a[1] as Long?, a[2] as Raw) },
            { v -> arrayOf(v.key, v.row, v.v) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RotJoinObjValue(
    val own: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotJoinObjValue> = obj(
            listOf(
            Field("own", { Str }, optional = false, nullable = false),
            ),
            { a -> RotJoinObjValue(a[0] as String) },
            { v -> arrayOf(v.own) },
        )
    }
}

enum class RotJoinTextValue(val wire: String) {
    MACHINE("machine"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RotJoinTextValue> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class RotLog(
    val at: Long,
    val from: String,
    val to: String,
    val cause: RotLogCause,
    val why: String? = null,
    val saw: RotSaw? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RotLog> = obj(
            listOf(
            Field("at", { U64 }, optional = false, nullable = false),
            Field("from", { Str }, optional = false, nullable = false),
            Field("to", { Str }, optional = false, nullable = false),
            Field("cause", { RotLogCause.ADAPTER }, optional = false, nullable = false),
            Field("why", { opt(Str) }, optional = true, nullable = true),
            Field("saw", { opt(RotSaw.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> RotLog(a[0] as Long, a[1] as String, a[2] as String, a[3] as RotLogCause, a[4] as String?, a[5] as RotSaw?) },
            { v -> arrayOf(v.at, v.from, v.to, v.cause, v.why, v.saw) },
        )
    }
}

sealed interface RunDid {
    /** 判别格（`t`）那个词。 */
    val t: String

    data object Say : RunDid {
        override val t: String get() = "say"
    }
    data object Think : RunDid {
        override val t: String get() = "think"
    }
    @Suppress("UNCHECKED_CAST")
    data class Tool(
        val name: String,
    ) : RunDid, Ordered {
        override val t: String get() = "tool"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<RunDid> =
            tagged<RunDid>(
                "t",
                listOf(
                Variant("say", RunDid.Say::class.java, obj(
                        listOf(
                        Field("t", { tag("say") }, optional = false, nullable = false),
                        ),
                        { RunDid.Say },
                        { arrayOf("say") },
                    )),
                Variant("think", RunDid.Think::class.java, obj(
                        listOf(
                        Field("t", { tag("think") }, optional = false, nullable = false),
                        ),
                        { RunDid.Think },
                        { arrayOf("think") },
                    )),
                Variant("tool", RunDid.Tool::class.java, obj(
                        listOf(
                        Field("t", { tag("tool") }, optional = false, nullable = false),
                        Field("name", { Str }, optional = false, nullable = false),
                        ),
                        { a -> RunDid.Tool(a[1] as String) },
                        { v -> arrayOf("tool", v.name) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunEndLine(
    val head: String,
    val sub: RunLine,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunEndLine> = obj(
            listOf(
            Field("head", { Str }, optional = false, nullable = false),
            Field("sub", { RunLine.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> RunEndLine(a[0] as String, a[1] as RunLine) },
            { v -> arrayOf(v.head, v.sub) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunEnded(
    val run: String,
    val tool: String,
    val state: RunState,
    val statusText: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunEnded> = obj(
            listOf(
            Field("run", { Str }, optional = false, nullable = false),
            Field("tool", { Str }, optional = false, nullable = false),
            Field("state", { RunState.ADAPTER }, optional = false, nullable = false),
            Field("status_text", { Str }, optional = false, nullable = false),
            ),
            { a -> RunEnded(a[0] as String, a[1] as String, a[2] as RunState, a[3] as String) },
            { v -> arrayOf(v.run, v.tool, v.state, v.statusText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunExplain(
    val lead: String? = null,
    val line: RunLine,
    val note: String? = null,
    val refresh: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunExplain> = obj(
            listOf(
            Field("lead", { opt(Str) }, optional = true, nullable = true),
            Field("line", { RunLine.ADAPTER }, optional = false, nullable = false),
            Field("note", { opt(Str) }, optional = true, nullable = true),
            Field("refresh", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> RunExplain(a[0] as String?, a[1] as RunLine, a[2] as String?, a[3] as Boolean?) },
            { v -> arrayOf(v.lead, v.line, v.note, v.refresh) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunGroups(
    val running: List<String>,
    val recent: List<String>,
    val older: List<String>,
    val olderText: String? = null,
    val runningText: String? = null,
    val peek: List<String>? = null,
    val peekMoreText: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunGroups> = obj(
            listOf(
            Field("running", { arr(Str) }, optional = false, nullable = false),
            Field("recent", { arr(Str) }, optional = false, nullable = false),
            Field("older", { arr(Str) }, optional = false, nullable = false),
            Field("older_text", { opt(Str) }, optional = true, nullable = true),
            Field("running_text", { opt(Str) }, optional = true, nullable = true),
            Field("peek", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("peek_more_text", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> RunGroups(a[0] as List<String>, a[1] as List<String>, a[2] as List<String>, a[3] as String?, a[4] as String?, a[5] as List<String>?, a[6] as String?) },
            { v -> arrayOf(v.running, v.recent, v.older, v.olderText, v.runningText, v.peek, v.peekMoreText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunInfo(
    val run: String,
    val label: String? = null,
    val kind: String? = null,
    val tool: String? = null,
    val parent: String? = null,
    val state: RunState,
    val statusText: String,
    val tookText: String? = null,
    val labelText: String,
    val last: RunDid? = null,
    val lastText: String? = null,
    val waiting: String? = null,
    val startedMs: Long? = null,
    val startedText: String? = null,
    val activeMs: Long? = null,
    val why: RunWhy? = null,
    val error: String? = null,
    val background: Boolean? = null,
    val facts: List<RunLine>? = null,
    val explain: RunExplain? = null,
    val end: RunEndLine? = null,
    val needs: Needs? = null,
    val kids: List<String>? = null,
    val kidsText: String? = null,
    val kidsOpen: Boolean? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunInfo> = obj(
            listOf(
            Field("run", { Str }, optional = false, nullable = false),
            Field("label", { opt(Str) }, optional = true, nullable = true),
            Field("kind", { opt(Str) }, optional = true, nullable = true),
            Field("tool", { opt(Str) }, optional = true, nullable = true),
            Field("parent", { opt(Str) }, optional = true, nullable = true),
            Field("state", { RunState.ADAPTER }, optional = false, nullable = false),
            Field("status_text", { Str }, optional = false, nullable = false),
            Field("took_text", { opt(Str) }, optional = true, nullable = true),
            Field("label_text", { Str }, optional = false, nullable = false),
            Field("last", { opt(RunDid.ADAPTER) }, optional = true, nullable = true),
            Field("last_text", { opt(Str) }, optional = true, nullable = true),
            Field("waiting", { opt(Str) }, optional = true, nullable = true),
            Field("started_ms", { opt(U64) }, optional = true, nullable = true),
            Field("started_text", { opt(Str) }, optional = true, nullable = true),
            Field("active_ms", { opt(U64) }, optional = true, nullable = true),
            Field("why", { opt(RunWhy.ADAPTER) }, optional = true, nullable = true),
            Field("error", { opt(Str) }, optional = true, nullable = true),
            Field("background", { opt(Bool) }, optional = true, nullable = true),
            Field("facts", { opt(arr(RunLine.ADAPTER)) }, optional = true, nullable = true),
            Field("explain", { opt(RunExplain.ADAPTER) }, optional = true, nullable = true),
            Field("end", { opt(RunEndLine.ADAPTER) }, optional = true, nullable = true),
            Field("needs", { opt(Needs.ADAPTER) }, optional = true, nullable = true),
            Field("kids", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("kids_text", { opt(Str) }, optional = true, nullable = true),
            Field("kids_open", { opt(Bool) }, optional = true, nullable = true),
            ),
            { a -> RunInfo(a[0] as String, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as String?, a[5] as RunState, a[6] as String, a[7] as String?, a[8] as String, a[9] as RunDid?, a[10] as String?, a[11] as String?, a[12] as Long?, a[13] as String?, a[14] as Long?, a[15] as RunWhy?, a[16] as String?, a[17] as Boolean?, a[18] as List<RunLine>?, a[19] as RunExplain?, a[20] as RunEndLine?, a[21] as Needs?, a[22] as List<String>?, a[23] as String?, a[24] as Boolean?) },
            { v -> arrayOf(v.run, v.label, v.kind, v.tool, v.parent, v.state, v.statusText, v.tookText, v.labelText, v.last, v.lastText, v.waiting, v.startedMs, v.startedText, v.activeMs, v.why, v.error, v.background, v.facts, v.explain, v.end, v.needs, v.kids, v.kidsText, v.kidsOpen) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class RunLine(
    val text: String,
    val from: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<RunLine> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("from", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> RunLine(a[0] as String, a[1] as Long?) },
            { v -> arrayOf(v.text, v.from) },
        )
    }
}

enum class RunState(val wire: String) {
    RUNNING("running"),
    DONE("done"),
    FAILED("failed"),
    STOPPED("stopped"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RunState> = enumOf(entries) { it.wire }
    }
}

enum class RunWhy(val wire: String) {
    REPORTED("reported"),
    OWN("own"),
    QUIET("quiet"),
    ORPHANED("orphaned"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<RunWhy> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ScannedAccount(
    val name: String,
    val label: String,
    val email: String,
    val configDir: String?,
    val isDefault: Boolean,
    val mode: String,
    val exists: Boolean,
    val loggedIn: Boolean,
    val authKind: String,
    val authReady: Boolean,
    val selectable: Boolean,
    val color: Int? = null,
    val agent: String? = null,
    val unknownAgent: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScannedAccount> = obj(
            listOf(
            Field("name", { Str }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("email", { Str }, optional = false, nullable = false),
            Field("configDir", { opt(Str) }, optional = false, nullable = true),
            Field("isDefault", { Bool }, optional = false, nullable = false),
            Field("mode", { Str }, optional = false, nullable = false),
            Field("exists", { Bool }, optional = false, nullable = false),
            Field("loggedIn", { Bool }, optional = false, nullable = false),
            Field("authKind", { Str }, optional = false, nullable = false),
            Field("authReady", { Bool }, optional = false, nullable = false),
            Field("selectable", { Bool }, optional = false, nullable = false),
            Field("color", { opt(Int32) }, optional = true, nullable = true),
            Field("agent", { opt(Str) }, optional = true, nullable = true),
            Field("unknownAgent", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScannedAccount(a[0] as String, a[1] as String, a[2] as String, a[3] as String?, a[4] as Boolean, a[5] as String, a[6] as Boolean, a[7] as Boolean, a[8] as String, a[9] as Boolean, a[10] as Boolean, a[11] as Int?, a[12] as String?, a[13] as String?) },
            { v -> arrayOf(v.name, v.label, v.email, v.configDir, v.isDefault, v.mode, v.exists, v.loggedIn, v.authKind, v.authReady, v.selectable, v.color, v.agent, v.unknownAgent) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SeenAt(
    val atMs: Long,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SeenAt> = obj(
            listOf(
            Field("atMs", { U64 }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> SeenAt(a[0] as Long, a[1] as String) },
            { v -> arrayOf(v.atMs, v.said) },
        )
    }
}

enum class SegMark(val wire: String) {
    WAIT("wait"),
    OK("ok"),
    FAIL("fail"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SegMark> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class Segs(
    val resolve: SegMark,
    val connect: SegMark,
    val auth: SegMark,
    val ready: SegMark,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Segs> = obj(
            listOf(
            Field("resolve", { SegMark.ADAPTER }, optional = false, nullable = false),
            Field("connect", { SegMark.ADAPTER }, optional = false, nullable = false),
            Field("auth", { SegMark.ADAPTER }, optional = false, nullable = false),
            Field("ready", { SegMark.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> Segs(a[0] as SegMark, a[1] as SegMark, a[2] as SegMark, a[3] as SegMark) },
            { v -> arrayOf(v.resolve, v.connect, v.auth, v.ready) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAccountReplyBadge(
    val ghost: Boolean,
    val title: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAccountReplyBadge> = obj(
            listOf(
            Field("ghost", { Bool }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionAccountReplyBadge(a[0] as Boolean, a[1] as String) },
            { v -> arrayOf(v.ghost, v.title) },
        )
    }
}

enum class SessionAccountReplyWhen(val wire: String) {
    NOW("now"),
    LAST("last"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SessionAccountReplyWhen> = enumOf(entries) { it.wire }
    }
}

enum class SessionActivity(val wire: String) {
    WORKING("working"),
    NEEDS_YOU("needs_you"),
    IDLE("idle"),
    BACKGROUND_WORK("background_work"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SessionActivity> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionAdded(
    val sid: String,
    val agentKind: String,
    val background: Boolean? = null,
    val cwd: String? = null,
    val projectDir: String? = null,
    val name: String? = null,
    val path: String? = null,
    val face: SessionFace,
    val hidden: Hidden? = null,
    val container: SessionContainer? = null,
    val pid: Int,
    val label: String,
    val title: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionAdded> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("agent_kind", { Str }, optional = false, nullable = false),
            Field("background", { opt(Bool) }, optional = true, nullable = true),
            Field("cwd", { opt(Str) }, optional = true, nullable = true),
            Field("project_dir", { opt(Str) }, optional = true, nullable = true),
            Field("name", { opt(Str) }, optional = true, nullable = true),
            Field("path", { opt(Str) }, optional = true, nullable = true),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("hidden", { opt(Hidden.ADAPTER) }, optional = true, nullable = true),
            Field("container", { opt(SessionContainer.ADAPTER) }, optional = true, nullable = true),
            Field("pid", { Int32 }, optional = false, nullable = false),
            Field("label", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionAdded(a[0] as String, a[1] as String, a[2] as Boolean?, a[3] as String?, a[4] as String?, a[5] as String?, a[6] as String?, a[7] as SessionFace, a[8] as Hidden?, a[9] as SessionContainer?, a[10] as Int, a[11] as String, a[12] as String) },
            { v -> arrayOf(v.sid, v.agentKind, v.background, v.cwd, v.projectDir, v.name, v.path, v.face, v.hidden, v.container, v.pid, v.label, v.title) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionBook(
    val live: Map<String, SessionAdded>,
    val left: Map<String, SessionLeft>,
    val runs: Map<String, SessionRuns>,
    val successors: Map<String, String>,
    val rereads: Map<String, Long>,
    val fileSaid: Map<String, String>,
    val listed: Boolean,
    val unseen: SessionFace? = null,
    val unread: Map<String, String>? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionBook> = obj(
            listOf(
            Field("live", { dict(SessionAdded.ADAPTER) }, optional = false, nullable = false),
            Field("left", { dict(SessionLeft.ADAPTER) }, optional = false, nullable = false),
            Field("runs", { dict(SessionRuns.ADAPTER) }, optional = false, nullable = false),
            Field("successors", { dict(Str) }, optional = false, nullable = false),
            Field("rereads", { dict(Lng) }, optional = false, nullable = false),
            Field("file_said", { dict(Str) }, optional = false, nullable = false),
            Field("listed", { Bool }, optional = false, nullable = false),
            Field("unseen", { opt(SessionFace.ADAPTER) }, optional = true, nullable = true),
            Field("unread", { opt(dict(Str)) }, optional = true, nullable = true),
            ),
            { a -> SessionBook(a[0] as Map<String, SessionAdded>, a[1] as Map<String, SessionLeft>, a[2] as Map<String, SessionRuns>, a[3] as Map<String, String>, a[4] as Map<String, Long>, a[5] as Map<String, String>, a[6] as Boolean, a[7] as SessionFace?, a[8] as Map<String, String>?) },
            { v -> arrayOf(v.live, v.left, v.runs, v.successors, v.rereads, v.fileSaid, v.listed, v.unseen, v.unread) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionBranch(
    val sid: String,
    val path: String,
    val at: Long,
    val off: List<String>,
    val runs: List<BranchRun>,
    val sum: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionBranch> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("at", { U64 }, optional = false, nullable = false),
            Field("off", { arr(Str) }, optional = false, nullable = false),
            Field("runs", { arr(BranchRun.ADAPTER) }, optional = false, nullable = false),
            Field("sum", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionBranch(a[0] as String, a[1] as String, a[2] as Long, a[3] as List<String>, a[4] as List<BranchRun>, a[5] as String) },
            { v -> arrayOf(v.sid, v.path, v.at, v.off, v.runs, v.sum) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionBranchPayload(
    val sid: String,
    val off: List<String>,
    val runs: List<BranchRun>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionBranchPayload> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("off", { arr(Str) }, optional = false, nullable = false),
            Field("runs", { arr(BranchRun.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> SessionBranchPayload(a[0] as String, a[1] as List<String>, a[2] as List<BranchRun>) },
            { v -> arrayOf(v.sid, v.off, v.runs) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionCan(
    val close: CanClose,
    val resume: Allow,
    val front: Allow,
    val attach: Allow,
    val view: CanView,
    val reattach: Allow,
    val model: Allow,
    val permission: Allow,
    val stop: Allow,
    val say: CanSay,
    val end: Allow,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionCan> = obj(
            listOf(
            Field("close", { CanClose.ADAPTER }, optional = false, nullable = false),
            Field("resume", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("front", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("attach", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("view", { CanView.ADAPTER }, optional = false, nullable = false),
            Field("reattach", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("model", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("permission", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("stop", { Allow.ADAPTER }, optional = false, nullable = false),
            Field("say", { CanSay.ADAPTER }, optional = false, nullable = false),
            Field("end", { Allow.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SessionCan(a[0] as CanClose, a[1] as Allow, a[2] as Allow, a[3] as Allow, a[4] as CanView, a[5] as Allow, a[6] as Allow, a[7] as Allow, a[8] as Allow, a[9] as CanSay, a[10] as Allow) },
            { v -> arrayOf(v.close, v.resume, v.front, v.attach, v.view, v.reattach, v.model, v.permission, v.stop, v.say, v.end) },
        )
    }
}

enum class SessionDot(val wire: String) {
    RUNNING("running"),
    ASKS("asks"),
    NEEDS_YOU("needs-you"),
    BACKGROUND("background"),
    IDLE("idle"),
    EXITED("exited"),
    ENDED("ended"),
    GONE("gone"),
    UNKNOWN("unknown"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<SessionDot> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionFace(
    val dot: SessionDot,
    val life: Life,
    val settled: Boolean,
    val name: String,
    val tip: String,
    val line: String,
    val clock: FactsClock? = null,
    val peek: String? = null,
    val tone: Tone,
    val order: Int,
    val can: SessionCan,
    val account: String? = null,
    val needs: Needs? = null,
    val askEnd: AskEnd? = null,
    val sentAt: Long? = null,
    val machine: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionFace> = obj(
            listOf(
            Field("dot", { SessionDot.ADAPTER }, optional = false, nullable = false),
            Field("life", { Life.ADAPTER }, optional = false, nullable = false),
            Field("settled", { Bool }, optional = false, nullable = false),
            Field("name", { Str }, optional = false, nullable = false),
            Field("tip", { Str }, optional = false, nullable = false),
            Field("line", { Str }, optional = false, nullable = false),
            Field("clock", { opt(FactsClock.ADAPTER) }, optional = true, nullable = true),
            Field("peek", { opt(Str) }, optional = true, nullable = true),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("order", { Int32 }, optional = false, nullable = false),
            Field("can", { SessionCan.ADAPTER }, optional = false, nullable = false),
            Field("account", { opt(Str) }, optional = true, nullable = true),
            Field("needs", { opt(Needs.ADAPTER) }, optional = true, nullable = true),
            Field("askEnd", { opt(AskEnd.ADAPTER) }, optional = true, nullable = true),
            Field("sentAt", { opt(U64) }, optional = true, nullable = true),
            Field("machine", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionFace(a[0] as SessionDot, a[1] as Life, a[2] as Boolean, a[3] as String, a[4] as String, a[5] as String, a[6] as FactsClock?, a[7] as String?, a[8] as Tone, a[9] as Int, a[10] as SessionCan, a[11] as String?, a[12] as Needs?, a[13] as AskEnd?, a[14] as Long?, a[15] as String?) },
            { v -> arrayOf(v.dot, v.life, v.settled, v.name, v.tip, v.line, v.clock, v.peek, v.tone, v.order, v.can, v.account, v.needs, v.askEnd, v.sentAt, v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionFacts(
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
        val ADAPTER: JsonAdapter<SessionFacts> = obj(
            listOf(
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
            { a -> SessionFacts(a[0] as List<String>, a[1] as String?, a[2] as UsageFact?, a[3] as String?, a[4] as String?, a[5] as String?, a[6] as String?, a[7] as String?, a[8] as String?, a[9] as List<Int>, a[10] as String?, a[11] as String?, a[12] as String?, a[13] as List<PendingCall>, a[14] as LastSay?, a[15] as List<RetryRun>, a[16] as List<NoticeRun>, a[17] as String?, a[18] as String?, a[19] as TokenUse?, a[20] as FactsBackground?, a[21] as Int?, a[22] as List<AutoChoice>, a[23] as AskEnd?, a[24] as List<McpTrouble>, a[25] as Kin?, a[26] as List<Kin>, a[27] as String?, a[28] as String?) },
            { v -> arrayOf(v.touchedFiles, v.touchedText, v.usage, v.modelText, v.modelPick, v.projectDir, v.cwdShown, v.projectName, v.agent, v.writers, v.writersLine, v.forkedLine, v.whereLine, v.pending, v.lastSay, v.retries, v.notices, v.permissionMode, v.permissionModeText, v.tokens, v.background, v.autoAnswer, v.autoAnswerChoices, v.askEnd, v.mcp, v.startedBy, v.children, v.startedByText, v.childrenText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionFileNoticePayload(
    val sessionId: String,
    val origin: String,
    val change: FileChange,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionFileNoticePayload> = obj(
            listOf(
            Field("session_id", { Str }, optional = false, nullable = false),
            Field("origin", { Str }, optional = false, nullable = false),
            Field("change", { FileChange.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionFileNoticePayload(a[0] as String, a[1] as String, a[2] as FileChange, a[3] as String) },
            { v -> arrayOf(v.sessionId, v.origin, v.change, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionFileReread(
    val sessionId: String,
    val path: String,
    val why: RereadWhy,
    val lines: Long,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionFileReread> = obj(
            listOf(
            Field("session_id", { Str }, optional = false, nullable = false),
            Field("path", { Str }, optional = false, nullable = false),
            Field("why", { RereadWhy.ADAPTER }, optional = false, nullable = false),
            Field("lines", { U64 }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionFileReread(a[0] as String, a[1] as String, a[2] as RereadWhy, a[3] as Long, a[4] as String) },
            { v -> arrayOf(v.sessionId, v.path, v.why, v.lines, v.said) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionHits(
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
        val ADAPTER: JsonAdapter<SessionHits> = obj(
            listOf(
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
            { a -> SessionHits(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as String, a[5] as String, a[6] as Long, a[7] as List<SearchHit>, a[8] as Int, a[9] as Boolean, a[10] as Boolean, a[11] as Can, a[12] as SessionFace) },
            { v -> arrayOf(v.agent, v.sessionId, v.projectPath, v.projectName, v.jsonlPath, v.title, v.updatedAt, v.hits, v.moreHits, v.hitsTruncated, v.isBg, v.can, v.face) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionLeft(
    val sid: String,
    val face: SessionFace,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionLeft> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> SessionLeft(a[0] as String, a[1] as SessionFace) },
            { v -> arrayOf(v.sid, v.face) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionRuns(
    val sid: String,
    val runs: List<RunInfo>,
    val ended: List<RunEnded>,
    val groups: RunGroups,
    val summary: String? = null,
    val sentAt: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionRuns> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("runs", { arr(RunInfo.ADAPTER) }, optional = false, nullable = false),
            Field("ended", { arr(RunEnded.ADAPTER) }, optional = false, nullable = false),
            Field("groups", { RunGroups.ADAPTER }, optional = false, nullable = false),
            Field("summary", { opt(Str) }, optional = true, nullable = true),
            Field("sentAt", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> SessionRuns(a[0] as String, a[1] as List<RunInfo>, a[2] as List<RunEnded>, a[3] as RunGroups, a[4] as String?, a[5] as Long?) },
            { v -> arrayOf(v.sid, v.runs, v.ended, v.groups, v.summary, v.sentAt) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionStatus(
    val sid: String,
    val face: SessionFace,
    val path: String? = null,
    val label: String,
    val title: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionStatus> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("face", { SessionFace.ADAPTER }, optional = false, nullable = false),
            Field("path", { opt(Str) }, optional = true, nullable = true),
            Field("label", { Str }, optional = false, nullable = false),
            Field("title", { Str }, optional = false, nullable = false),
            ),
            { a -> SessionStatus(a[0] as String, a[1] as SessionFace, a[2] as String?, a[3] as String, a[4] as String) },
            { v -> arrayOf(v.sid, v.face, v.path, v.label, v.title) },
        )
    }
}

sealed interface SessionStreamFrame {
    data class Line(
        val value: Raw,
    ) : SessionStreamFrame
    data class Batch(
        val value: BatchEdge,
    ) : SessionStreamFrame
    data class FileNotice(
        val value: SessionFileNoticePayload,
    ) : SessionStreamFrame
    data class Added(
        val value: SessionAdded,
    ) : SessionStreamFrame
    data class Status(
        val value: SessionStatus,
    ) : SessionStreamFrame
    data class Left(
        val value: SessionLeft,
    ) : SessionStreamFrame
    data class Listed(
        val value: OriginSessionsListedPayload,
    ) : SessionStreamFrame
    data class SnapshotInflight(
        val value: SnapshotInflightPayload,
    ) : SessionStreamFrame
    data class Runs(
        val value: SessionRuns,
    ) : SessionStreamFrame
    data class Branch(
        val value: SessionBranchPayload,
    ) : SessionStreamFrame
    data class Watch(
        val value: WatchFrom,
    ) : SessionStreamFrame
    data class Unread(
        val value: SessionUnread,
    ) : SessionStreamFrame

    companion object {
        val ADAPTER: JsonAdapter<SessionStreamFrame> =
            external<SessionStreamFrame>(
                listOf(
                Ext("line", SessionStreamFrame.Line::class.java, { RawJson }, { SessionStreamFrame.Line(it as Raw) }, { (it as SessionStreamFrame.Line).value }),
                Ext("batch", SessionStreamFrame.Batch::class.java, { BatchEdge.ADAPTER }, { SessionStreamFrame.Batch(it as BatchEdge) }, { (it as SessionStreamFrame.Batch).value }),
                Ext("file_notice", SessionStreamFrame.FileNotice::class.java, { SessionFileNoticePayload.ADAPTER }, { SessionStreamFrame.FileNotice(it as SessionFileNoticePayload) }, { (it as SessionStreamFrame.FileNotice).value }),
                Ext("added", SessionStreamFrame.Added::class.java, { SessionAdded.ADAPTER }, { SessionStreamFrame.Added(it as SessionAdded) }, { (it as SessionStreamFrame.Added).value }),
                Ext("status", SessionStreamFrame.Status::class.java, { SessionStatus.ADAPTER }, { SessionStreamFrame.Status(it as SessionStatus) }, { (it as SessionStreamFrame.Status).value }),
                Ext("left", SessionStreamFrame.Left::class.java, { SessionLeft.ADAPTER }, { SessionStreamFrame.Left(it as SessionLeft) }, { (it as SessionStreamFrame.Left).value }),
                Ext("listed", SessionStreamFrame.Listed::class.java, { OriginSessionsListedPayload.ADAPTER }, { SessionStreamFrame.Listed(it as OriginSessionsListedPayload) }, { (it as SessionStreamFrame.Listed).value }),
                Ext("snapshot_inflight", SessionStreamFrame.SnapshotInflight::class.java, { SnapshotInflightPayload.ADAPTER }, { SessionStreamFrame.SnapshotInflight(it as SnapshotInflightPayload) }, { (it as SessionStreamFrame.SnapshotInflight).value }),
                Ext("runs", SessionStreamFrame.Runs::class.java, { SessionRuns.ADAPTER }, { SessionStreamFrame.Runs(it as SessionRuns) }, { (it as SessionStreamFrame.Runs).value }),
                Ext("branch", SessionStreamFrame.Branch::class.java, { SessionBranchPayload.ADAPTER }, { SessionStreamFrame.Branch(it as SessionBranchPayload) }, { (it as SessionStreamFrame.Branch).value }),
                Ext("watch", SessionStreamFrame.Watch::class.java, { WatchFrom.ADAPTER }, { SessionStreamFrame.Watch(it as WatchFrom) }, { (it as SessionStreamFrame.Watch).value }),
                Ext("unread", SessionStreamFrame.Unread::class.java, { SessionUnread.ADAPTER }, { SessionStreamFrame.Unread(it as SessionUnread) }, { (it as SessionStreamFrame.Unread).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class SessionUnread(
    val sid: String,
    val said: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SessionUnread> = obj(
            listOf(
            Field("sid", { Str }, optional = false, nullable = false),
            Field("said", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SessionUnread(a[0] as String, a[1] as String?) },
            { v -> arrayOf(v.sid, v.said) },
        )
    }
}

typealias Sid = String

sealed interface SignInState {
    /** 判别格（`state`）那个词。 */
    val state: String

    data object Done : SignInState {
        override val state: String get() = "done"
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val said: String,
        val detail: String?,
        val again: LoginAgainHow,
    ) : SignInState, Ordered {
        override val state: String get() = "failed"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<SignInState> =
            tagged<SignInState>(
                "state",
                listOf(
                Variant("done", SignInState.Done::class.java, obj(
                        listOf(
                        Field("state", { tag("done") }, optional = false, nullable = false),
                        ),
                        { SignInState.Done },
                        { arrayOf("done") },
                    )),
                Variant("failed", SignInState.Failed::class.java, obj(
                        listOf(
                        Field("state", { tag("failed") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("detail", { opt(Str) }, optional = false, nullable = true),
                        Field("again", { LoginAgainHow.ADAPTER }, optional = false, nullable = false),
                        ),
                        { a -> SignInState.Failed(a[1] as String, a[2] as String?, a[3] as LoginAgainHow) },
                        { v -> arrayOf("failed", v.said, v.detail, v.again) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class SlotShow(
    val slot: String,
    val pct: Int? = null,
    val resetsAt: Long? = null,
    val full: Boolean? = null,
    val text: String,
    val tone: Tone,
    val perPctText: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SlotShow> = obj(
            listOf(
            Field("slot", { Str }, optional = false, nullable = false),
            Field("pct", { opt(Int32) }, optional = true, nullable = true),
            Field("resetsAt", { opt(U64) }, optional = true, nullable = true),
            Field("full", { opt(Bool) }, optional = true, nullable = true),
            Field("text", { Str }, optional = false, nullable = false),
            Field("tone", { Tone.ADAPTER }, optional = false, nullable = false),
            Field("perPctText", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> SlotShow(a[0] as String, a[1] as Int?, a[2] as Long?, a[3] as Boolean?, a[4] as String, a[5] as Tone, a[6] as String?) },
            { v -> arrayOf(v.slot, v.pct, v.resetsAt, v.full, v.text, v.tone, v.perPctText) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SnapshotInflightPayload(
    val count: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SnapshotInflightPayload> = obj(
            listOf(
            Field("count", { Lng }, optional = false, nullable = false),
            ),
            { a -> SnapshotInflightPayload(a[0] as Long) },
            { v -> arrayOf(v.count) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SshPublicKey(
    val line: String,
    val kind: String,
    val fingerprint: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SshPublicKey> = obj(
            listOf(
            Field("line", { Str }, optional = false, nullable = false),
            Field("kind", { Str }, optional = false, nullable = false),
            Field("fingerprint", { Str }, optional = false, nullable = false),
            ),
            { a -> SshPublicKey(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.line, v.kind, v.fingerprint) },
        )
    }
}

sealed interface Stage {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Step(
        val step: String,
    ) : Stage, Ordered {
        override val kind: String get() = "step"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Dialing(
        val endpoint: Endpoint,
        val said: String,
    ) : Stage, Ordered {
        override val kind: String get() = "dialing"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class HostKey(
        val endpoint: Endpoint,
        val said: String,
    ) : Stage, Ordered {
        override val kind: String get() = "hostKey"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Failed(
        val endpoint: Endpoint,
        val said: String,
    ) : Stage, Ordered {
        override val kind: String get() = "failed"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Won(
        val endpoint: Endpoint,
        val said: String,
    ) : Stage, Ordered {
        override val kind: String get() = "won"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Auth(
        val ok: Boolean,
        val said: String,
    ) : Stage, Ordered {
        override val kind: String get() = "auth"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Established(
        val said: String,
    ) : Stage, Ordered {
        override val kind: String get() = "established"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<Stage> =
            tagged<Stage>(
                "kind",
                listOf(
                Variant("step", Stage.Step::class.java, obj(
                        listOf(
                        Field("kind", { tag("step") }, optional = false, nullable = false),
                        Field("step", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.Step(a[1] as String) },
                        { v -> arrayOf("step", v.step) },
                    )),
                Variant("dialing", Stage.Dialing::class.java, obj(
                        listOf(
                        Field("kind", { tag("dialing") }, optional = false, nullable = false),
                        Field("endpoint", { Endpoint.ADAPTER }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.Dialing(a[1] as Endpoint, a[2] as String) },
                        { v -> arrayOf("dialing", v.endpoint, v.said) },
                    )),
                Variant("hostKey", Stage.HostKey::class.java, obj(
                        listOf(
                        Field("kind", { tag("hostKey") }, optional = false, nullable = false),
                        Field("endpoint", { Endpoint.ADAPTER }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.HostKey(a[1] as Endpoint, a[2] as String) },
                        { v -> arrayOf("hostKey", v.endpoint, v.said) },
                    )),
                Variant("failed", Stage.Failed::class.java, obj(
                        listOf(
                        Field("kind", { tag("failed") }, optional = false, nullable = false),
                        Field("endpoint", { Endpoint.ADAPTER }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.Failed(a[1] as Endpoint, a[2] as String) },
                        { v -> arrayOf("failed", v.endpoint, v.said) },
                    )),
                Variant("won", Stage.Won::class.java, obj(
                        listOf(
                        Field("kind", { tag("won") }, optional = false, nullable = false),
                        Field("endpoint", { Endpoint.ADAPTER }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.Won(a[1] as Endpoint, a[2] as String) },
                        { v -> arrayOf("won", v.endpoint, v.said) },
                    )),
                Variant("auth", Stage.Auth::class.java, obj(
                        listOf(
                        Field("kind", { tag("auth") }, optional = false, nullable = false),
                        Field("ok", { Bool }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.Auth(a[1] as Boolean, a[2] as String) },
                        { v -> arrayOf("auth", v.ok, v.said) },
                    )),
                Variant("established", Stage.Established::class.java, obj(
                        listOf(
                        Field("kind", { tag("established") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        ),
                        { a -> Stage.Established(a[1] as String) },
                        { v -> arrayOf("established", v.said) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class StageRow(
    val stage: Stage,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StageRow> = obj(
            listOf(
            Field("stage", { Stage.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> StageRow(a[0] as Stage) },
            { v -> arrayOf(v.stage) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class Staged(
    val key: String,
    val chunks: Long,
    val bytes: Long,
    val sha256: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<Staged> = obj(
            listOf(
            Field("key", { Str }, optional = false, nullable = false),
            Field("chunks", { U64 }, optional = false, nullable = false),
            Field("bytes", { U64 }, optional = false, nullable = false),
            Field("sha256", { Str }, optional = false, nullable = false),
            ),
            { a -> Staged(a[0] as String, a[1] as Long, a[2] as Long, a[3] as String) },
            { v -> arrayOf(v.key, v.chunks, v.bytes, v.sha256) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class StrategyFail(
    val kind: StrategyFailKind,
    val line: Long? = null,
    val col: Long? = null,
    val msg: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<StrategyFail> = obj(
            listOf(
            Field("kind", { StrategyFailKind.ADAPTER }, optional = false, nullable = false),
            Field("line", { opt(Lng) }, optional = true, nullable = true),
            Field("col", { opt(Lng) }, optional = true, nullable = true),
            Field("msg", { Str }, optional = false, nullable = false),
            ),
            { a -> StrategyFail(a[0] as StrategyFailKind, a[1] as Long?, a[2] as Long?, a[3] as String) },
            { v -> arrayOf(v.kind, v.line, v.col, v.msg) },
        )
    }
}

enum class StrategyFailKind(val wire: String) {
    FAILED("failed"),
    TIMEOUT("timeout"),
    BAD_SHAPE("badShape"),
    GONE("gone"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<StrategyFailKind> = enumOf(entries) { it.wire }
    }
}

sealed interface StreamEv {
    /** 判别格（`t`）那个词。 */
    val t: String

    @Suppress("UNCHECKED_CAST")
    data class Start(
        val rid: String,
    ) : StreamEv, Ordered {
        override val t: String get() = "start"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Block(
        val i: Long,
        val kind: BlockKind,
        val tool: String? = null,
    ) : StreamEv, Ordered {
        override val t: String get() = "block"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Text(
        val i: Long,
        val s: String,
    ) : StreamEv, Ordered {
        override val t: String get() = "text"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Stop(
        val ok: Boolean,
    ) : StreamEv, Ordered {
        override val t: String get() = "stop"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<StreamEv> =
            tagged<StreamEv>(
                "t",
                listOf(
                Variant("start", StreamEv.Start::class.java, obj(
                        listOf(
                        Field("t", { tag("start") }, optional = false, nullable = false),
                        Field("rid", { Str }, optional = false, nullable = false),
                        ),
                        { a -> StreamEv.Start(a[1] as String) },
                        { v -> arrayOf("start", v.rid) },
                    )),
                Variant("block", StreamEv.Block::class.java, obj(
                        listOf(
                        Field("t", { tag("block") }, optional = false, nullable = false),
                        Field("i", { U64 }, optional = false, nullable = false),
                        Field("kind", { BlockKind.ADAPTER }, optional = false, nullable = false),
                        Field("tool", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> StreamEv.Block(a[1] as Long, a[2] as BlockKind, a[3] as String?) },
                        { v -> arrayOf("block", v.i, v.kind, v.tool) },
                    )),
                Variant("text", StreamEv.Text::class.java, obj(
                        listOf(
                        Field("t", { tag("text") }, optional = false, nullable = false),
                        Field("i", { U64 }, optional = false, nullable = false),
                        Field("s", { Str }, optional = false, nullable = false),
                        ),
                        { a -> StreamEv.Text(a[1] as Long, a[2] as String) },
                        { v -> arrayOf("text", v.i, v.s) },
                    )),
                Variant("stop", StreamEv.Stop::class.java, obj(
                        listOf(
                        Field("t", { tag("stop") }, optional = false, nullable = false),
                        Field("ok", { Bool }, optional = false, nullable = false),
                        ),
                        { a -> StreamEv.Stop(a[1] as Boolean) },
                        { v -> arrayOf("stop", v.ok) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class SyncHead<H>(
    val total: Int,
    val info: H,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        fun <H> adapter(adH: JsonAdapter<H>): JsonAdapter<SyncHead<H>> = obj(
            listOf(
            Field("total", { Int32 }, optional = false, nullable = false),
            Field("info", { adH }, optional = false, nullable = false),
            ),
            { a -> SyncHead<H>(a[0] as Int, a[1] as H) },
            { v -> arrayOf(v.total, v.info) },
        )
    }
}

typealias SyncHeld = String

@Suppress("UNCHECKED_CAST")
data class SyncPatch<H, T>(
    val held: String,
    val whole: Boolean,
    val same: Boolean,
    val order: List<String>?,
    val up: Map<String, T>,
    val head: SyncHead<H>?,
    val seen: SeenAt? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        fun <H, T> adapter(adH: JsonAdapter<H>, adT: JsonAdapter<T>): JsonAdapter<SyncPatch<H, T>> = obj(
            listOf(
            Field("held", { Str }, optional = false, nullable = false),
            Field("whole", { Bool }, optional = false, nullable = false),
            Field("same", { Bool }, optional = false, nullable = false),
            Field("order", { opt(arr(Str)) }, optional = false, nullable = true),
            Field("up", { dict(adT) }, optional = false, nullable = false),
            Field("head", { opt(SyncHead.adapter(adH)) }, optional = false, nullable = true),
            Field("seen", { opt(SeenAt.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> SyncPatch<H, T>(a[0] as String, a[1] as Boolean, a[2] as Boolean, a[3] as List<String>?, a[4] as Map<String, T>, a[5] as SyncHead<H>?, a[6] as SeenAt?) },
            { v -> arrayOf(v.held, v.whole, v.same, v.order, v.up, v.head, v.seen) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class SyncRange(
    val from: Int,
    val limit: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<SyncRange> = obj(
            listOf(
            Field("from", { Int32 }, optional = false, nullable = false),
            Field("limit", { Int32 }, optional = false, nullable = false),
            ),
            { a -> SyncRange(a[0] as Int, a[1] as Int) },
            { v -> arrayOf(v.from, v.limit) },
        )
    }
}

enum class Tab(val wire: String) {
    SHOW("show"),
    HIDE("hide"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Tab> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TabSession(
    val origin: String,
    val sessionId: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TabSession> = obj(
            listOf(
            Field("origin", { Str }, optional = false, nullable = false),
            Field("sessionId", { Str }, optional = false, nullable = false),
            ),
            { a -> TabSession(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.origin, v.sessionId) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TailPlan(
    val total: Long,
    val tailFrom: Long,
    val splitAt: Long,
    val end: Long,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TailPlan> = obj(
            listOf(
            Field("total", { U64 }, optional = false, nullable = false),
            Field("tail_from", { U64 }, optional = false, nullable = false),
            Field("split_at", { U64 }, optional = false, nullable = false),
            Field("end", { U64 }, optional = false, nullable = false),
            ),
            { a -> TailPlan(a[0] as Long, a[1] as Long, a[2] as Long, a[3] as Long) },
            { v -> arrayOf(v.total, v.tailFrom, v.splitAt, v.end) },
        )
    }
}

sealed interface TermOpen {
    /** 判别格（`kind`）那个词。 */
    val kind: String

    @Suppress("UNCHECKED_CAST")
    data class Attach(
        val terminal: String? = null,
    ) : TermOpen, Ordered {
        override val kind: String get() = "attach"
        override var wireOrder: IntArray? = null
    }
    data object Resume : TermOpen {
        override val kind: String get() = "resume"
    }

    companion object {
        val ADAPTER: JsonAdapter<TermOpen> =
            tagged<TermOpen>(
                "kind",
                listOf(
                Variant("attach", TermOpen.Attach::class.java, obj(
                        listOf(
                        Field("kind", { tag("attach") }, optional = false, nullable = false),
                        Field("terminal", { opt(Str) }, optional = true, nullable = true),
                        ),
                        { a -> TermOpen.Attach(a[1] as String?) },
                        { v -> arrayOf("attach", v.terminal) },
                    )),
                Variant("resume", TermOpen.Resume::class.java, obj(
                        listOf(
                        Field("kind", { tag("resume") }, optional = false, nullable = false),
                        ),
                        { TermOpen.Resume },
                        { arrayOf("resume") },
                    )),
                ),
            )
    }
}

sealed interface TerminalCanEnd {
    data class Flag(
        val value: Boolean,
    ) : TerminalCanEnd
    data class Obj(
        val value: TerminalCanEndObjValue,
    ) : TerminalCanEnd

    companion object {
        val ADAPTER: JsonAdapter<TerminalCanEnd> =
            byToken<TerminalCanEnd>(
                listOf(
                Tok(JsonReader.Token.BOOLEAN, TerminalCanEnd.Flag::class.java, { Bool }, { TerminalCanEnd.Flag(it as Boolean) }, { (it as TerminalCanEnd.Flag).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, TerminalCanEnd.Obj::class.java, { TerminalCanEndObjValue.ADAPTER }, { TerminalCanEnd.Obj(it as TerminalCanEndObjValue) }, { (it as TerminalCanEnd.Obj).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalCanEndObjValue(
    val no: Refused,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalCanEndObjValue> = obj(
            listOf(
            Field("no", { Refused.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalCanEndObjValue(a[0] as Refused, a[1] as String) },
            { v -> arrayOf(v.no, v.said) },
        )
    }
}

sealed interface TerminalCanInput {
    data class Flag(
        val value: Boolean,
    ) : TerminalCanInput
    data class Obj(
        val value: TerminalCanInputObjValue,
    ) : TerminalCanInput

    companion object {
        val ADAPTER: JsonAdapter<TerminalCanInput> =
            byToken<TerminalCanInput>(
                listOf(
                Tok(JsonReader.Token.BOOLEAN, TerminalCanInput.Flag::class.java, { Bool }, { TerminalCanInput.Flag(it as Boolean) }, { (it as TerminalCanInput.Flag).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, TerminalCanInput.Obj::class.java, { TerminalCanInputObjValue.ADAPTER }, { TerminalCanInput.Obj(it as TerminalCanInputObjValue) }, { (it as TerminalCanInput.Obj).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalCanInputObjValue(
    val no: TerminalCanInputObjValueNo,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalCanInputObjValue> = obj(
            listOf(
            Field("no", { TerminalCanInputObjValueNo.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalCanInputObjValue(a[0] as TerminalCanInputObjValueNo, a[1] as String) },
            { v -> arrayOf(v.no, v.said) },
        )
    }
}

enum class TerminalCanInputObjValueNo(val wire: String) {
    NOT_YOURS("not_yours"),
    NOT_MANAGED("not_managed"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TerminalCanInputObjValueNo> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalChoices(
    val applies: Boolean,
    val auto: String?,
    val found: List<String>,
    val setting: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalChoices> = obj(
            listOf(
            Field("applies", { Bool }, optional = false, nullable = false),
            Field("auto", { opt(Str) }, optional = false, nullable = true),
            Field("found", { arr(Str) }, optional = false, nullable = false),
            Field("setting", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalChoices(a[0] as Boolean, a[1] as String?, a[2] as List<String>, a[3] as String) },
            { v -> arrayOf(v.applies, v.auto, v.found, v.setting) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalFollowEnd(
    val ticket: String,
    val why: FollowEnd,
    val said: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalFollowEnd> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("why", { FollowEnd.ADAPTER }, optional = false, nullable = false),
            Field("said", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalFollowEnd(a[0] as String, a[1] as FollowEnd, a[2] as String) },
            { v -> arrayOf(v.ticket, v.why, v.said) },
        )
    }
}

sealed interface TerminalOpened {
    /** 判别格（`outcome`）那个词。 */
    val outcome: String

    data object Opened : TerminalOpened {
        override val outcome: String get() = "opened"
    }
    @Suppress("UNCHECKED_CAST")
    data class NoWindow(
        val said: String,
        val title: String,
        val detail: String,
    ) : TerminalOpened, Ordered {
        override val outcome: String get() = "noWindow"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<TerminalOpened> =
            tagged<TerminalOpened>(
                "outcome",
                listOf(
                Variant("opened", TerminalOpened.Opened::class.java, obj(
                        listOf(
                        Field("outcome", { tag("opened") }, optional = false, nullable = false),
                        ),
                        { TerminalOpened.Opened },
                        { arrayOf("opened") },
                    )),
                Variant("noWindow", TerminalOpened.NoWindow::class.java, obj(
                        listOf(
                        Field("outcome", { tag("noWindow") }, optional = false, nullable = false),
                        Field("said", { Str }, optional = false, nullable = false),
                        Field("title", { Str }, optional = false, nullable = false),
                        Field("detail", { Str }, optional = false, nullable = false),
                        ),
                        { a -> TerminalOpened.NoWindow(a[1] as String, a[2] as String, a[3] as String) },
                        { v -> arrayOf("noWindow", v.said, v.title, v.detail) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalScreen(
    val ticket: String,
    val seq: Long,
    val view: Preview,
    val input: TermInput,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalScreen> = obj(
            listOf(
            Field("ticket", { Str }, optional = false, nullable = false),
            Field("seq", { U64 }, optional = false, nullable = false),
            Field("view", { Preview.ADAPTER }, optional = false, nullable = false),
            Field("input", { TermInput.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TerminalScreen(a[0] as String, a[1] as Long, a[2] as Preview, a[3] as TermInput) },
            { v -> arrayOf(v.ticket, v.seq, v.view, v.input) },
        )
    }
}

sealed interface TerminalSshReqCwd {
    data class Text(
        val value: String,
    ) : TerminalSshReqCwd
    data class Obj(
        val value: TerminalSshReqCwdObjValue,
    ) : TerminalSshReqCwd

    companion object {
        val ADAPTER: JsonAdapter<TerminalSshReqCwd> =
            byToken<TerminalSshReqCwd>(
                listOf(
                Tok(JsonReader.Token.STRING, TerminalSshReqCwd.Text::class.java, { Str }, { TerminalSshReqCwd.Text(it as String) }, { (it as TerminalSshReqCwd.Text).value }),
                Tok(JsonReader.Token.BEGIN_OBJECT, TerminalSshReqCwd.Obj::class.java, { TerminalSshReqCwdObjValue.ADAPTER }, { TerminalSshReqCwd.Obj(it as TerminalSshReqCwdObjValue) }, { (it as TerminalSshReqCwd.Obj).value }),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class TerminalSshReqCwdObjValue(
    val b16: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TerminalSshReqCwdObjValue> = obj(
            listOf(
            Field("b16", { Str }, optional = false, nullable = false),
            ),
            { a -> TerminalSshReqCwdObjValue(a[0] as String) },
            { v -> arrayOf(v.b16) },
        )
    }
}

enum class Tone(val wire: String) {
    PLAIN("plain"),
    FAIL("fail"),
    NOW("now"),
    NEED("need"),
    WARN("warn"),
    BUSY("busy"),
    OFFLINE("offline"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Tone> = enumOf(entries) { it.wire }
    }
}

enum class Topic(val wire: String) {
    ACCOUNTS("accounts"),
    PROFILES("profiles"),
    QUOTA("quota"),
    ROTATION("rotation"),
    ROTATION_STRATEGIES("rotation_strategies"),
    PLAN("plan"),
    TASKS("tasks"),
    NEEDS("needs"),
    LOGIN("login"),
    MACHINES("machines"),
    MACHINE("machine"),
    EMPTY("empty"),
    SESSION_HIDDEN("session_hidden"),
    FILES_DIR("files_dir"),
    HISTORY_LIST("history_list"),
    GROUPS("groups"),
    SESSION_QUEUE("session_queue"),
    ATTACH("attach"),
    OUTBOX("outbox"),
    SCREENS("screens"),
    TRANSLATE("translate"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<Topic> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateAt(
    val t: TranslateAtT,
    val b: Int,
    val s: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateAt> = obj(
            listOf(
            Field("t", { TranslateAtT.ADAPTER }, optional = false, nullable = false),
            Field("b", { Int32 }, optional = false, nullable = false),
            Field("s", { Int32 }, optional = false, nullable = false),
            ),
            { a -> TranslateAt(a[0] as TranslateAtT, a[1] as Int, a[2] as Int) },
            { v -> arrayOf(v.t, v.b, v.s) },
        )
    }
}

enum class TranslateAtT(val wire: String) {
    PROSE("prose"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<TranslateAtT> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class TranslateCell(
    val id: String,
    val at: TranslateAt,
    val state: CellState,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<TranslateCell> = obj(
            listOf(
            Field("id", { Str }, optional = false, nullable = false),
            Field("at", { TranslateAt.ADAPTER }, optional = false, nullable = false),
            Field("state", { CellState.ADAPTER }, optional = false, nullable = false),
            ),
            { a -> TranslateCell(a[0] as String, a[1] as TranslateAt, a[2] as CellState) },
            { v -> arrayOf(v.id, v.at, v.state) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class UiErrorPayload(
    val said: String,
    val detail: String,
    val reconnect: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<UiErrorPayload> = obj(
            listOf(
            Field("said", { Str }, optional = false, nullable = false),
            Field("detail", { Str }, optional = false, nullable = false),
            Field("reconnect", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> UiErrorPayload(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.said, v.detail, v.reconnect) },
        )
    }
}

enum class VersionRelation(val wire: String) {
    SAME("same"),
    OLDER("older"),
    NEWER("newer"),
    INCOMPARABLE("incomparable"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<VersionRelation> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class WirePathObjValue(
    val b16: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<WirePathObjValue> = obj(
            listOf(
            Field("b16", { Str }, optional = false, nullable = false),
            ),
            { a -> WirePathObjValue(a[0] as String) },
            { v -> arrayOf(v.b16) },
        )
    }
}

typealias Words = String
