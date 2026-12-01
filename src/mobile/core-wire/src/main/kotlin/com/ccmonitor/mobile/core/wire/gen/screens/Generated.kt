// 生成的文件（tests/scripts/gen-kotlin-wire.mjs 读 ts-rs 导出的声明出的）。不要手改：改 Rust 那一份类型；生成物只在合并树里重打（`npm run gen:types`），各分支不重打、不提交。
@file:Suppress("ktlint", "detekt:all")
@file:JvmName("GeneratedScreensKt")

package com.ccmonitor.mobile.core.wire.gen

import com.squareup.moshi.JsonAdapter

@Suppress("UNCHECKED_CAST")
data class AndroidNode(
    val text: String,
    val id: String,
    val desc: String,
    val `class`: String,
    val bounds: AndroidNodeBounds,
    val clickable: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AndroidNode> = obj(
            listOf(
            Field("text", { Str }, optional = false, nullable = false),
            Field("id", { Str }, optional = false, nullable = false),
            Field("desc", { Str }, optional = false, nullable = false),
            Field("class", { Str }, optional = false, nullable = false),
            Field("bounds", { AndroidNodeBounds.ADAPTER }, optional = false, nullable = false),
            Field("clickable", { Bool }, optional = false, nullable = false),
            ),
            { a -> AndroidNode(a[0] as String, a[1] as String, a[2] as String, a[3] as String, a[4] as AndroidNodeBounds, a[5] as Boolean) },
            { v -> arrayOf(v.text, v.id, v.desc, v.`class`, v.bounds, v.clickable) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AndroidShot(
    val path: String,
    val width: Int,
    val height: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AndroidShot> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("width", { Int32 }, optional = false, nullable = false),
            Field("height", { Int32 }, optional = false, nullable = false),
            ),
            { a -> AndroidShot(a[0] as String, a[1] as Int, a[2] as Int) },
            { v -> arrayOf(v.path, v.width, v.height) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AndroidTapReq(
    val machine: String,
    val screen: String,
    val x: Int,
    val y: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AndroidTapReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("x", { Int32 }, optional = false, nullable = false),
            Field("y", { Int32 }, optional = false, nullable = false),
            ),
            { a -> AndroidTapReq(a[0] as String, a[1] as String, a[2] as Int, a[3] as Int) },
            { v -> arrayOf(v.machine, v.screen, v.x, v.y) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AndroidTree(
    val nodes: List<AndroidNode>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AndroidTree> = obj(
            listOf(
            Field("nodes", { arr(AndroidNode.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> AndroidTree(a[0] as List<AndroidNode>) },
            { v -> arrayOf(v.nodes) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class AndroidTypeReq(
    val machine: String,
    val screen: String,
    val text: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<AndroidTypeReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("text", { Str }, optional = false, nullable = false),
            ),
            { a -> AndroidTypeReq(a[0] as String, a[1] as String, a[2] as String) },
            { v -> arrayOf(v.machine, v.screen, v.text) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenActReq(
    val machine: String,
    val screen: String,
    val action: ScreenAction,
    val target: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenActReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("action", { ScreenAction.ADAPTER }, optional = false, nullable = false),
            Field("target", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenActReq(a[0] as String, a[1] as String, a[2] as ScreenAction, a[3] as String?) },
            { v -> arrayOf(v.machine, v.screen, v.action, v.target) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenActed(
    val changed: ScreenRegion?,
    val settled: Boolean,
    val focus: String?,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenActed> = obj(
            listOf(
            Field("changed", { opt(ScreenRegion.ADAPTER) }, optional = false, nullable = true),
            Field("settled", { Bool }, optional = false, nullable = false),
            Field("focus", { opt(Str) }, optional = false, nullable = true),
            ),
            { a -> ScreenActed(a[0] as ScreenRegion?, a[1] as Boolean, a[2] as String?) },
            { v -> arrayOf(v.changed, v.settled, v.focus) },
        )
    }
}

sealed interface ScreenAction {
    /** 判别格（`do`）那个词。 */
    val `do`: String

    @Suppress("UNCHECKED_CAST")
    data class Click(
        val x: Int? = null,
        val y: Int? = null,
        val button: ScreenButton? = null,
        val double: Boolean? = null,
    ) : ScreenAction, Ordered {
        override val `do`: String get() = "click"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Drag(
        val x: Int,
        val y: Int,
        val toX: Int,
        val toY: Int,
    ) : ScreenAction, Ordered {
        override val `do`: String get() = "drag"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Scroll(
        val x: Int? = null,
        val y: Int? = null,
        val down: Boolean,
        val steps: Int? = null,
    ) : ScreenAction, Ordered {
        override val `do`: String get() = "scroll"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Keys(
        val keys: String,
    ) : ScreenAction, Ordered {
        override val `do`: String get() = "keys"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Type(
        val text: String,
    ) : ScreenAction, Ordered {
        override val `do`: String get() = "type"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ScreenAction> =
            tagged<ScreenAction>(
                "do",
                listOf(
                Variant("click", ScreenAction.Click::class.java, obj(
                        listOf(
                        Field("do", { tag("click") }, optional = false, nullable = false),
                        Field("x", { opt(Int32) }, optional = true, nullable = true),
                        Field("y", { opt(Int32) }, optional = true, nullable = true),
                        Field("button", { opt(ScreenButton.ADAPTER) }, optional = true, nullable = true),
                        Field("double", { opt(Bool) }, optional = true, nullable = true),
                        ),
                        { a -> ScreenAction.Click(a[1] as Int?, a[2] as Int?, a[3] as ScreenButton?, a[4] as Boolean?) },
                        { v -> arrayOf("click", v.x, v.y, v.button, v.double) },
                    )),
                Variant("drag", ScreenAction.Drag::class.java, obj(
                        listOf(
                        Field("do", { tag("drag") }, optional = false, nullable = false),
                        Field("x", { Int32 }, optional = false, nullable = false),
                        Field("y", { Int32 }, optional = false, nullable = false),
                        Field("to_x", { Int32 }, optional = false, nullable = false),
                        Field("to_y", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> ScreenAction.Drag(a[1] as Int, a[2] as Int, a[3] as Int, a[4] as Int) },
                        { v -> arrayOf("drag", v.x, v.y, v.toX, v.toY) },
                    )),
                Variant("scroll", ScreenAction.Scroll::class.java, obj(
                        listOf(
                        Field("do", { tag("scroll") }, optional = false, nullable = false),
                        Field("x", { opt(Int32) }, optional = true, nullable = true),
                        Field("y", { opt(Int32) }, optional = true, nullable = true),
                        Field("down", { Bool }, optional = false, nullable = false),
                        Field("steps", { opt(Int32) }, optional = true, nullable = true),
                        ),
                        { a -> ScreenAction.Scroll(a[1] as Int?, a[2] as Int?, a[3] as Boolean, a[4] as Int?) },
                        { v -> arrayOf("scroll", v.x, v.y, v.down, v.steps) },
                    )),
                Variant("keys", ScreenAction.Keys::class.java, obj(
                        listOf(
                        Field("do", { tag("keys") }, optional = false, nullable = false),
                        Field("keys", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ScreenAction.Keys(a[1] as String) },
                        { v -> arrayOf("keys", v.keys) },
                    )),
                Variant("type", ScreenAction.Type::class.java, obj(
                        listOf(
                        Field("do", { tag("type") }, optional = false, nullable = false),
                        Field("text", { Str }, optional = false, nullable = false),
                        ),
                        { a -> ScreenAction.Type(a[1] as String) },
                        { v -> arrayOf("type", v.text) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenAndroid(
    val adb: String,
    val serial: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenAndroid> = obj(
            listOf(
            Field("adb", { Str }, optional = false, nullable = false),
            Field("serial", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenAndroid(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.adb, v.serial) },
        )
    }
}

enum class ScreenButton(val wire: String) {
    LEFT("left"),
    MIDDLE("middle"),
    RIGHT("right"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ScreenButton> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenClosed(
    val screen: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenClosed> = obj(
            listOf(
            Field("screen", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenClosed(a[0] as String) },
            { v -> arrayOf(v.screen) },
        )
    }
}

data object ScreenDone {
    val ADAPTER: JsonAdapter<ScreenDone> = obj(emptyList(), { ScreenDone }, { emptyArray() })
}

@Suppress("UNCHECKED_CAST")
data class ScreenHands(
    val hands: List<ScreenHandsRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenHands> = obj(
            listOf(
            Field("hands", { arr(ScreenHandsRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ScreenHands(a[0] as List<ScreenHandsRow>) },
            { v -> arrayOf(v.hands) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenHandsReq(
    val machine: String,
    val screen: String,
    val n: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenHandsReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("n", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> ScreenHandsReq(a[0] as String, a[1] as String, a[2] as Int?) },
            { v -> arrayOf(v.machine, v.screen, v.n) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenHandsRow(
    val n: Int,
    val steps: Int,
    val params: List<String>,
    val stepsPath: String,
    val sopPath: String,
    val closed: Boolean,
    val delivered: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenHandsRow> = obj(
            listOf(
            Field("n", { Int32 }, optional = false, nullable = false),
            Field("steps", { Int32 }, optional = false, nullable = false),
            Field("params", { arr(Str) }, optional = false, nullable = false),
            Field("stepsPath", { Str }, optional = false, nullable = false),
            Field("sopPath", { Str }, optional = false, nullable = false),
            Field("closed", { Bool }, optional = false, nullable = false),
            Field("delivered", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenHandsRow(a[0] as Int, a[1] as Int, a[2] as List<String>, a[3] as String, a[4] as String, a[5] as Boolean, a[6] as String) },
            { v -> arrayOf(v.n, v.steps, v.params, v.stepsPath, v.sopPath, v.closed, v.delivered) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenLaunchReq(
    val machine: String,
    val screen: String,
    val argv: List<String>,
    val cwd: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenLaunchReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("argv", { arr(Str) }, optional = false, nullable = false),
            Field("cwd", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenLaunchReq(a[0] as String, a[1] as String, a[2] as List<String>, a[3] as String?) },
            { v -> arrayOf(v.machine, v.screen, v.argv, v.cwd) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenLaunched(
    val terminal: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenLaunched> = obj(
            listOf(
            Field("terminal", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenLaunched(a[0] as String) },
            { v -> arrayOf(v.terminal) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenList(
    val screens: List<ScreenRow>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenList> = obj(
            listOf(
            Field("screens", { arr(ScreenRow.ADAPTER) }, optional = false, nullable = false),
            ),
            { a -> ScreenList(a[0] as List<ScreenRow>) },
            { v -> arrayOf(v.screens) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenListReq(
    val machine: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenListReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenListReq(a[0] as String) },
            { v -> arrayOf(v.machine) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenLook(
    val shot: ScreenShot,
    val held: Boolean,
    val adapter: String,
    val widgets: List<String>,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenLook> = obj(
            listOf(
            Field("shot", { ScreenShot.ADAPTER }, optional = false, nullable = false),
            Field("held", { Bool }, optional = false, nullable = false),
            Field("adapter", { Str }, optional = false, nullable = false),
            Field("widgets", { arr(Str) }, optional = false, nullable = false),
            ),
            { a -> ScreenLook(a[0] as ScreenShot, a[1] as Boolean, a[2] as String, a[3] as List<String>) },
            { v -> arrayOf(v.shot, v.held, v.adapter, v.widgets) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenOpenReq(
    val machine: String,
    val name: String? = null,
    val size: String? = null,
    val owner: String? = null,
    val android: ScreenAndroid? = null,
    val operator: ScreenOperator? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenOpenReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("name", { opt(Str) }, optional = true, nullable = true),
            Field("size", { opt(Str) }, optional = true, nullable = true),
            Field("owner", { opt(Str) }, optional = true, nullable = true),
            Field("android", { opt(ScreenAndroid.ADAPTER) }, optional = true, nullable = true),
            Field("operator", { opt(ScreenOperator.ADAPTER) }, optional = true, nullable = true),
            ),
            { a -> ScreenOpenReq(a[0] as String, a[1] as String?, a[2] as String?, a[3] as String?, a[4] as ScreenAndroid?, a[5] as ScreenOperator?) },
            { v -> arrayOf(v.machine, v.name, v.size, v.owner, v.android, v.operator) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenOperator(
    val alias: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenOperator> = obj(
            listOf(
            Field("alias", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenOperator(a[0] as String?) },
            { v -> arrayOf(v.alias) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenRegion(
    val x: Int,
    val y: Int,
    val width: Int,
    val height: Int,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenRegion> = obj(
            listOf(
            Field("x", { Int32 }, optional = false, nullable = false),
            Field("y", { Int32 }, optional = false, nullable = false),
            Field("width", { Int32 }, optional = false, nullable = false),
            Field("height", { Int32 }, optional = false, nullable = false),
            ),
            { a -> ScreenRegion(a[0] as Int, a[1] as Int, a[2] as Int, a[3] as Int) },
            { v -> arrayOf(v.x, v.y, v.width, v.height) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenReplayReq(
    val machine: String,
    val screen: String,
    val hands: Int,
    val params: Map<String, String>? = null,
    val from: Int? = null,
    val until: Int? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenReplayReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("hands", { Int32 }, optional = false, nullable = false),
            Field("params", { opt(dict(Str)) }, optional = true, nullable = true),
            Field("from", { opt(Int32) }, optional = true, nullable = true),
            Field("until", { opt(Int32) }, optional = true, nullable = true),
            ),
            { a -> ScreenReplayReq(a[0] as String, a[1] as String, a[2] as Int, a[3] as Map<String, String>?, a[4] as Int?, a[5] as Int?) },
            { v -> arrayOf(v.machine, v.screen, v.hands, v.params, v.from, v.until) },
        )
    }
}

sealed interface ScreenReplayed {
    /** 判别格（`result`）那个词。 */
    val result: String

    @Suppress("UNCHECKED_CAST")
    data class Done(
        val steps: Int,
    ) : ScreenReplayed, Ordered {
        override val result: String get() = "done"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Stuck(
        val step: Int,
        val why: String,
        val shot: String,
        val widgets: List<String>,
        val candidates: List<String>,
    ) : ScreenReplayed, Ordered {
        override val result: String get() = "stuck"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Paused(
        val step: Int,
    ) : ScreenReplayed, Ordered {
        override val result: String get() = "paused"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ScreenReplayed> =
            tagged<ScreenReplayed>(
                "result",
                listOf(
                Variant("done", ScreenReplayed.Done::class.java, obj(
                        listOf(
                        Field("result", { tag("done") }, optional = false, nullable = false),
                        Field("steps", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> ScreenReplayed.Done(a[1] as Int) },
                        { v -> arrayOf("done", v.steps) },
                    )),
                Variant("stuck", ScreenReplayed.Stuck::class.java, obj(
                        listOf(
                        Field("result", { tag("stuck") }, optional = false, nullable = false),
                        Field("step", { Int32 }, optional = false, nullable = false),
                        Field("why", { Str }, optional = false, nullable = false),
                        Field("shot", { Str }, optional = false, nullable = false),
                        Field("widgets", { arr(Str) }, optional = false, nullable = false),
                        Field("candidates", { arr(Str) }, optional = false, nullable = false),
                        ),
                        { a -> ScreenReplayed.Stuck(a[1] as Int, a[2] as String, a[3] as String, a[4] as List<String>, a[5] as List<String>) },
                        { v -> arrayOf("stuck", v.step, v.why, v.shot, v.widgets, v.candidates) },
                    )),
                Variant("paused", ScreenReplayed.Paused::class.java, obj(
                        listOf(
                        Field("result", { tag("paused") }, optional = false, nullable = false),
                        Field("step", { Int32 }, optional = false, nullable = false),
                        ),
                        { a -> ScreenReplayed.Paused(a[1] as Int) },
                        { v -> arrayOf("paused", v.step) },
                    )),
                ),
            )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenReq(
    val machine: String,
    val screen: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenReq(a[0] as String, a[1] as String) },
            { v -> arrayOf(v.machine, v.screen) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenRow(
    val screen: String,
    val display: Int,
    val width: Int,
    val height: Int,
    val size: String,
    val owner: String,
    val held: Boolean,
    val openedMs: Long,
    val operator: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenRow> = obj(
            listOf(
            Field("screen", { Str }, optional = false, nullable = false),
            Field("display", { Int32 }, optional = false, nullable = false),
            Field("width", { Int32 }, optional = false, nullable = false),
            Field("height", { Int32 }, optional = false, nullable = false),
            Field("size", { Str }, optional = false, nullable = false),
            Field("owner", { Str }, optional = false, nullable = false),
            Field("held", { Bool }, optional = false, nullable = false),
            Field("openedMs", { Lng }, optional = false, nullable = false),
            Field("operator", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenRow(a[0] as String, a[1] as Int, a[2] as Int, a[3] as Int, a[4] as String, a[5] as String, a[6] as Boolean, a[7] as Long, a[8] as String?) },
            { v -> arrayOf(v.screen, v.display, v.width, v.height, v.size, v.owner, v.held, v.openedMs, v.operator) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenShot(
    val path: String,
    val width: Int,
    val height: Int,
    val given: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenShot> = obj(
            listOf(
            Field("path", { Str }, optional = false, nullable = false),
            Field("width", { Int32 }, optional = false, nullable = false),
            Field("height", { Int32 }, optional = false, nullable = false),
            Field("given", { Bool }, optional = false, nullable = false),
            ),
            { a -> ScreenShot(a[0] as String, a[1] as Int, a[2] as Int, a[3] as Boolean) },
            { v -> arrayOf(v.path, v.width, v.height, v.given) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenShotReq(
    val machine: String,
    val screen: String,
    val region: ScreenRegion? = null,
    val give: Boolean,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenShotReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("region", { opt(ScreenRegion.ADAPTER) }, optional = true, nullable = true),
            Field("give", { Bool }, optional = false, nullable = false),
            ),
            { a -> ScreenShotReq(a[0] as String, a[1] as String, a[2] as ScreenRegion?, a[3] as Boolean) },
            { v -> arrayOf(v.machine, v.screen, v.region, v.give) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenTaskDone(
    val dir: String,
    val report: String,
    val told: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenTaskDone> = obj(
            listOf(
            Field("dir", { Str }, optional = false, nullable = false),
            Field("report", { Str }, optional = false, nullable = false),
            Field("told", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenTaskDone(a[0] as String, a[1] as String, a[2] as String?) },
            { v -> arrayOf(v.dir, v.report, v.told) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenTaskDoneReq(
    val machine: String,
    val screen: String,
    val task: Int,
    val verdict: ScreenVerdict,
    val summary: String,
    val steps: List<String>? = null,
    val shots: List<String>? = null,
    val stepsJson: String? = null,
    val sop: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenTaskDoneReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("task", { Int32 }, optional = false, nullable = false),
            Field("verdict", { ScreenVerdict.ADAPTER }, optional = false, nullable = false),
            Field("summary", { Str }, optional = false, nullable = false),
            Field("steps", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("shots", { opt(arr(Str)) }, optional = true, nullable = true),
            Field("stepsJson", { opt(Str) }, optional = true, nullable = true),
            Field("sop", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenTaskDoneReq(a[0] as String, a[1] as String, a[2] as Int, a[3] as ScreenVerdict, a[4] as String, a[5] as List<String>?, a[6] as List<String>?, a[7] as String?, a[8] as String?) },
            { v -> arrayOf(v.machine, v.screen, v.task, v.verdict, v.summary, v.steps, v.shots, v.stepsJson, v.sop) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenTaskReq(
    val machine: String,
    val screen: String,
    val goal: String,
    val params: Map<String, String>? = null,
    val withinMin: Int? = null,
    val from: String? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenTaskReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("goal", { Str }, optional = false, nullable = false),
            Field("params", { opt(dict(Str)) }, optional = true, nullable = true),
            Field("withinMin", { opt(Int32) }, optional = true, nullable = true),
            Field("from", { opt(Str) }, optional = true, nullable = true),
            ),
            { a -> ScreenTaskReq(a[0] as String, a[1] as String, a[2] as String, a[3] as Map<String, String>?, a[4] as Int?, a[5] as String?) },
            { v -> arrayOf(v.machine, v.screen, v.goal, v.params, v.withinMin, v.from) },
        )
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenTasked(
    val task: Int,
    val operator: String,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenTasked> = obj(
            listOf(
            Field("task", { Int32 }, optional = false, nullable = false),
            Field("operator", { Str }, optional = false, nullable = false),
            ),
            { a -> ScreenTasked(a[0] as Int, a[1] as String) },
            { v -> arrayOf(v.task, v.operator) },
        )
    }
}

sealed interface ScreenUntil {
    /** 判别格（`until`）那个词。 */
    val until: String

    @Suppress("UNCHECKED_CAST")
    data class Stable(
        val quietMs: Long? = null,
    ) : ScreenUntil, Ordered {
        override val until: String get() = "stable"
        override var wireOrder: IntArray? = null
    }
    @Suppress("UNCHECKED_CAST")
    data class Like(
        val image: String,
        val tolerance: Double? = null,
    ) : ScreenUntil, Ordered {
        override val until: String get() = "like"
        override var wireOrder: IntArray? = null
    }

    companion object {
        val ADAPTER: JsonAdapter<ScreenUntil> =
            tagged<ScreenUntil>(
                "until",
                listOf(
                Variant("stable", ScreenUntil.Stable::class.java, obj(
                        listOf(
                        Field("until", { tag("stable") }, optional = false, nullable = false),
                        Field("quiet_ms", { opt(U64) }, optional = true, nullable = true),
                        ),
                        { a -> ScreenUntil.Stable(a[1] as Long?) },
                        { v -> arrayOf("stable", v.quietMs) },
                    )),
                Variant("like", ScreenUntil.Like::class.java, obj(
                        listOf(
                        Field("until", { tag("like") }, optional = false, nullable = false),
                        Field("image", { Str }, optional = false, nullable = false),
                        Field("tolerance", { opt(Dbl) }, optional = true, nullable = true),
                        ),
                        { a -> ScreenUntil.Like(a[1] as String, a[2] as Double?) },
                        { v -> arrayOf("like", v.image, v.tolerance) },
                    )),
                ),
            )
    }
}

enum class ScreenVerdict(val wire: String) {
    DONE("done"),
    FAILED("failed"),
    UNSURE("unsure"),
    ;

    companion object {
        val ADAPTER: JsonAdapter<ScreenVerdict> = enumOf(entries) { it.wire }
    }
}

@Suppress("UNCHECKED_CAST")
data class ScreenWaitReq(
    val machine: String,
    val screen: String,
    val until: ScreenUntil,
    val withinMs: Long? = null,
) : Ordered {
    override var wireOrder: IntArray? = null

    companion object {
        val ADAPTER: JsonAdapter<ScreenWaitReq> = obj(
            listOf(
            Field("machine", { Str }, optional = false, nullable = false),
            Field("screen", { Str }, optional = false, nullable = false),
            Field("until", { ScreenUntil.ADAPTER }, optional = false, nullable = false),
            Field("withinMs", { opt(U64) }, optional = true, nullable = true),
            ),
            { a -> ScreenWaitReq(a[0] as String, a[1] as String, a[2] as ScreenUntil, a[3] as Long?) },
            { v -> arrayOf(v.machine, v.screen, v.until, v.withinMs) },
        )
    }
}
