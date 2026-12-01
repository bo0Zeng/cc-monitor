package com.ccmonitor.mobile.copy

import com.ccmonitor.mobile.testing.KotlinSourceScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * **手机一侧零孪生**：界面各留一份读口的例外（`judgment-single-home.vitest.ts` 的 `MIRROR_EXCEPTIONS`）只因 webview 同步调不到 Rust；
 * Kotlin 同步调得到手机那份核心，照桌面另写一份就是孪生。两条：
 *
 * ① 镜像座位：那几条镜像在手机各有一个读口（[SEATS]），函数体只许转调一个 `Core.` 外部函数。
 * ② 自称同桌面：生产段（[MobileMainSources]）里注释写着「同桌面」、有函数体、不是 `@Composable`、也不只是转调 `Core.` 的函数，
 *    与 [OPEN] 两向相等：多了 ⇒ 删掉那份孪生（改调核心）或先登进来写为什么；少了（孪生没了 · 注释不再这么说）⇒ 登记跟着删。
 *
 * 买不到：注释没写「同桌面」的照抄认不出；按文字切函数体（字符串与字符字面量跳过），极端写法（原样多行串里的括号）会切错。
 */
class DesktopTwinTest {
    @Test
    fun `镜像座位只转调核心：取文 · 复制详情正文 · 会走的钟`() {
        val root = MobileMainSources.repoRoot()
        val bad = mutableListOf<String>()
        for ((j, path, name) in SEATS) {
            val text =
                java.io
                    .File(root, path)
                    .takeIf { it.isFile }
                    ?.readText()
            if (text == null) {
                bad += "$j：$path 不在"
                continue
            }
            val decls = declarations(text).filter { it.name == name }
            if (decls.size != 1) {
                bad += "$j：$path 里 `$name` 定义 ${decls.size} 处（要 1）"
                continue
            }
            val body = decls.single().body
            if (body == null || !forwardsToCore(body)) bad += "$j：$path::$name 不只是转调 `Core.`（函数体：${body?.trim()}）"
        }
        assertEquals("镜像座位里出现了 Kotlin 自己的实现 ⇒ 改成转调核心那一份", emptyList<String>(), bad)
    }

    @Test
    fun `自称同桌面的实现体与登记表两向相等`() {
        val files = MobileMainSources.files()
        assertTrue("生产 Kotlin 一份都没扫到（实得 ${files.size}）⇒ 扫描面写错了，本条会恒绿", files.size > MobileMainSources.MIN_FILES)
        val found =
            files
                .flatMap { (path, text) -> twins(text).map { "$path::$it" } }
                .toSortedSet()
        assertEquals(
            "多出来的 ⇒ 照桌面另写的一份（改调核心，或登进 OPEN 写为什么今天还在）；少了的 ⇒ 孪生没了，登记跟着删",
            OPEN.keys.toSortedSet(),
            found,
        )
    }

    @Test
    fun `正控：自称同桌面的实现体认得出，只转调核心的 · 画界面的不认`() {
        val sample =
            """
            /** 同桌面 `x.ts`。 */
            fun twin(a: Int): Int = a + 1

            /** 同桌面：花括号体。 */
            internal fun block(
                a: String,
            ): String {
                val b = "{" + a
                return b
            }

            /** 同桌面，只转调。 */
            fun forward(a: String?): String? = Core.thing(a, "(")

            /** 同桌面那一颗。 */
            @Composable
            fun Ui() {
                Text("x")
            }

            /** 不说那三个字。 */
            fun plain(a: Int): Int = a

            /** 同桌面：注解与 fun 同一行，体里的注释带括号与撇号。 */
            @JvmStatic internal fun sameLine(a: Int): Int {
                // it's ( not closed
                return a * 2
            }

            /** 同桌面：转调，可实参里在算。 */
            fun argMath(from: Long, to: Long?, now: Long): String = Core.shortDuration((to ?: now) - from)

            /** 同桌面：体以字面收尾（字面里的接续符不算），下一个声明不吞进来。 */
            fun lit(a: Int): String = a.toString() + " +"

            fun bare(): String = "x"

            fun after(): Int = 1
            """.trimIndent()
        assertEquals(listOf("twin", "block", "sameLine", "argMath", "lit"), twins(sample))
        val d = declarations(sample).associateBy { it.name }
        assertEquals("a + 1", d.getValue("twin").body?.trim())
        assertEquals("a.toString() + \" +\"", d.getValue("lit").body?.trim())
        assertEquals("\"x\"", d.getValue("bare").body?.trim())
        assertTrue(forwardsToCore(d.getValue("forward").body!!))
        assertTrue(!forwardsToCore(d.getValue("block").body!!))
        assertTrue(d.getValue("sameLine").body!!.contains("return a * 2"))
        assertTrue(!forwardsToCore("Core.a(x) + 1"))
        assertTrue(forwardsToCore("Core.copyTextFlat(key, args.flatMap { listOf(it.first, it.second.toString()) }.toTypedArray())"))
    }

    @Test
    fun `共享扫描器的括号配对：字面 · 字符字面 · 注释里的括号不算，三种括号合起来数`() {
        val text = "f(a, \")\", ')', /* ) */ g[1] { x }) // )\n"
        assertEquals(text.lastIndexOf(") //"), KotlinSourceScanner.matchingBracket(text, 1))
        assertEquals(text.indexOf("]"), KotlinSourceScanner.matchingBracket(text, text.indexOf("[")))
        assertEquals(null, KotlinSourceScanner.matchingBracket(text, 0))
        assertEquals("没配上 ⇒ null", null, KotlinSourceScanner.matchingBracket("f(a, \")\"", 1))
        val skeleton = KotlinSourceScanner.skeletonOf(text)
        assertEquals("骨架与原文等长（下标一一对应）", text.length, skeleton.length)
        assertEquals(KotlinSourceScanner.matchingBracket(text, 1), KotlinSourceScanner.matchingBracketInSkeleton(skeleton, 1))
    }

    private data class Seat(
        val judgment: String,
        val path: String,
        val name: String,
    )

    private data class Decl(
        val name: String,
        val comment: String,
        val composable: Boolean,
        val body: String?,
    )

    private companion object {
        /** 镜像那几条在手机的读口（J 号同 `judgment-single-home.vitest.ts`）。 */
        val SEATS =
            listOf(
                Seat("J11", "src/mobile/core-rs/src/main/kotlin/com/ccmonitor/mobile/core/copy/CopyText.kt", "copyText"),
                Seat("J27", "src/mobile/app/src/main/kotlin/com/ccmonitor/mobile/ui/common/CopyDetailButton.kt", "copyDetailBody"),
                Seat("J28", "src/mobile/core-rs/src/main/kotlin/com/ccmonitor/mobile/core/copy/DurationFormat.kt", "clock"),
            )

        private const val APP = "src/mobile/app/src/main/kotlin/com/ccmonitor/mobile"

        /** 今天还在的自称同桌面的实现体：`路径::函数` ⇒ 为什么还在。 */
        val OPEN: Map<String, String> =
            mapOf(
                "src/mobile/core-terminal/src/main/kotlin/com/ccmonitor/mobile/core/terminal/TerminalSession.kt::emulatorHooks" to
                    "终端模拟器的挂钩；同桌面说的是 OSC 52 读剪贴板不答这一行为，不是判定",
                "$APP/ui/settings/PluginsBoard.kt::rows" to "可选插件那几行照那台成品摆，同桌面说的是排法",
                "$APP/ui/sessions/record/ChatSession.kt::followLive" to "活卡只收主运行那一处；流的折法待收进核心",
                "$APP/ui/sessions/record/ChatQueue.kt::queueRows" to "输入框上方名单与待发合成一排；合并规则属手上正在改的",
                "$APP/ui/sessions/history/ChatsRoute.kt::archive" to "照行上那一格的 archived 选交哪条命令，同桌面说的是交法，不是判定",
                "$APP/ui/sessions/asks/NeedsViews.kt::detailExpandLabel" to "只取一句文案（一件事一个说法），不是判定",
                "$APP/ui/accounts/LoginFlow.kt::again" to "登录失败能不能再来，待登录成品带「下一步」",
                "$APP/ui/accounts/rotation/RotCards.kt::pruneEdit" to "那台标了 missing 才出那一发，照的是那台的格",
                "$APP/ssh/MachineNames.kt::machineNames" to "名字是拨号核心算的，这里只解包那一份成品",
                "src/mobile/core-ui/src/main/kotlin/com/ccmonitor/mobile/core/ui/feedback/AppSnackbarController.kt::show" to
                    "复制详情那一条的孪生：自己拼「句子 ＋ 原话」，待改调 Core.detailBody",
            )

        private val FUN =
            Regex(
                """^\s*((?:@\w+(?:\([^)]*\))?\s+)*)(?:(?:private|internal|public|protected|override|suspend|inline|operator|infix|tailrec|open|actual)\s+)*fun\s+(?:<[^>]*>\s*)?(?:[\w.<>?, ]+\.)?(\w+)\s*\(""",
            )

        /** 一份 Kotlin 里自称同桌面、有函数体、不是 `@Composable`、也不只转调 `Core.` 的函数名（照出现先后）。 */
        fun twins(text: String): List<String> =
            declarations(text)
                .filter { "同桌面" in it.comment && !it.composable && it.body != null && !forwardsToCore(it.body) }
                .map { it.name }

        /** 一份 Kotlin 里每个 `fun`：名字 · 紧挨着它上面那段注释 · 是不是 `@Composable` · 函数体（没有体 ⇒ `null`）。 */
        fun declarations(text: String): List<Decl> {
            val skeleton = KotlinSourceScanner.skeletonOf(text)
            val lines = text.split("\n")
            val starts = IntArray(lines.size + 1)
            for (i in lines.indices) starts[i + 1] = starts[i] + lines[i].length + 1
            val out = mutableListOf<Decl>()
            for ((i, line) in lines.withIndex()) {
                val m = FUN.find(line) ?: continue
                var k = i - 1
                val anns = Regex("""@\w+""").findAll(m.groupValues[1]).map { it.value }.toMutableList()
                while (k >= 0 && lines[k].trim().startsWith("@")) anns += lines[k--].trim()
                val comment = mutableListOf<String>()
                while (k >= 0 && lines[k].trim().let { it.startsWith("*") || it.startsWith("/*") || it.startsWith("//") }) comment += lines[k--]
                val open = starts[i] + m.range.last
                out += Decl(m.groupValues[2], comment.joinToString("\n"), anns.any { it.startsWith("@Composable") }, bodyAfter(text, skeleton, open))
            }
            return out
        }

        /**
         * `(` 在 [open] 处：跳过参数，同一行上 `=` 之后的表达式或 `{ … }` 里那一段；那一行上都没有 ⇒ `null`。
         * 括号 · `=` · 行尾都在 [skeleton]（[KotlinSourceScanner.skeletonOf]，与原文等长）上认，切出来的那一段取原文。
         */
        private fun bodyAfter(
            text: String,
            skeleton: String,
            open: Int,
        ): String? {
            val close = KotlinSourceScanner.matchingBracketInSkeleton(skeleton, open) ?: return null
            var depth = 0
            for (i in close + 1 until skeleton.length) {
                when (skeleton[i]) {
                    '\n' -> return null
                    '(', '<' -> depth++
                    ')' -> depth--
                    '>' -> if (skeleton[i - 1] != '-') depth--
                    '{' -> if (depth == 0) return KotlinSourceScanner.matchingBracketInSkeleton(skeleton, i)?.let { text.substring(i + 1, it) }
                    '=' -> if (depth == 0) return expression(text, skeleton, i + 1)
                }
            }
            return null
        }

        /** `=` 之后的表达式：括号没合上、行尾是接续符号、下一行以 `.` `?.` `?:` 起 ⇒ 接着读（注释与字面里的不算，在骨架上判）。 */
        private fun expression(
            text: String,
            skeleton: String,
            from: Int,
        ): String {
            var depth = 0
            for (i in from until skeleton.length) {
                when (skeleton[i]) {
                    '(', '{', '[' -> depth++
                    ')', '}', ']' -> depth--
                    '\n' ->
                        if (depth <= 0) {
                            val before = skeleton.substring(from, i).trimEnd()
                            val next = skeleton.substring(i + 1).trimStart()
                            // 这一行原文最后一个字是一条字面的收尾引号（骨架上它是空格）⇒ 行尾是字面，不是接续符
                            val last = (i - 1 downTo from).firstOrNull { !text[it].isWhitespace() }
                            val endsInLiteral = last != null && skeleton[last] == ' ' && text[last] in QUOTES
                            val goesOn =
                                !endsInLiteral &&
                                    (before.isEmpty() || listOf("=", "->", "?:", "+", "&&", "||", ",", ".").any { before.endsWith(it) }) ||
                                    listOf(".", "?.", "?:", "+", "&&", "||").any { next.startsWith(it) }
                            if (!goesOn) return text.substring(from, i)
                        }
                }
            }
            return text.substring(from)
        }

        /**
         * 函数体只是一个 `Core.<名>(…)` 调用（可带 `return`），后面什么都不接；实参里只许形参 · 字面量与装运（平铺 · 转数组），
         * 出现算式或判断（[LOGIC]，字面量里的不算）⇒ 不算转调。
         */
        fun forwardsToCore(body: String): Boolean {
            val b = body.trim().removePrefix("return ").trim()
            if (!Regex("""^Core\.\w+\(""").containsMatchIn(b)) return false
            val close = KotlinSourceScanner.matchingBracket(b, b.indexOf('(')) ?: return false
            if (close != b.length - 1) return false
            return !LOGIC.containsMatchIn(KotlinSourceScanner.codeOnlyDroppingLiterals(b))
        }

        /** 字面的收尾引号（串 · 字符）。 */
        private const val QUOTES = "\"'"

        /** 实参里不许有的：算术 · 判空兜底 · 比较 · 逻辑 · 分支。 */
        private val LOGIC = Regex("""\?:|[-+*/%]|==|!=|<=|>=|&&|\|\||\bif\b|\bwhen\b|\btakeIf\b|\btakeUnless\b|\bisBlank\b|\bisEmpty\b""")
    }
}
