package com.ccmonitor.mobile.ui

import com.ccmonitor.mobile.copy.MobileMainSources
import com.ccmonitor.mobile.testing.KotlinSourceScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 给人看的分隔 · 引号 · tmux 标记只住文案表，当图标用的字形只住 core-ui 的 `Glyphs.kt`：手机各模块的生产 Kotlin（[MobileMainSources]）
 * 字符串字面量里写死了哪一样，就指它住哪（拼出来的句子换一份文案就对不上桌面那一侧）。
 *
 * 1. 字面里出现 [HOMES] 的一样 ⇒ 改读那一个键。只看字面本身（不换成文案表那句 zh：表里的句子本来就带「·」）；测试源不扫。
 * 2. `joinToString(…)` 的分隔（头一个实参或 `separator =`）写成字面且带空格 ⇒ 那是给人看的分隔，改读 `kit.text.sep` 或 `kit.text.listSep`。
 * 3. 整条字面就是 `Glyphs.kt` 里登的一个字形 ⇒ 只许住 `Glyphs.kt`（字形表照那份文件的字面现读）；`Glyphs.kt` 里每条字面都得是一个字形。
 *
 * 已知残余（[RESIDUAL]）与实得两向相等：那一处改了就从名单删。
 */
class HardcodedSeparatorTest {
    private fun hitsOf(
        files: List<Pair<String, String>>,
        glyphs: Set<String>,
    ): List<String> =
        files.flatMap { (path, text) ->
            val name = path.substringAfterLast('/')
            val inHome = path == MobileMainSources.GLYPHS
            val lits = KotlinSourceScanner.literalsOf(text)
            val words =
                lits.flatMap { lit ->
                    HOMES.filter { (w, _) -> lit.body.contains(w) }.map { (w, key) -> "$name:${lit.line} 「$w」⇒ $key" }
                }
            // 分隔是 `joinToString` 的头一个实参；注释剥掉、字面留着（行号照剥过的那一份数，剥注释不吞换行）。
            val code = KotlinSourceScanner.codeOnlyKeepingLiterals(text)
            val joins =
                JOIN
                    .findAll(code)
                    .map { m -> m to (m.groups[1] ?: m.groups[2])!!.value }
                    .filter { (_, sep) -> sep.contains(' ') }
                    .map { (m, sep) -> "$name:${code.substring(0, m.range.first).count { it == '\n' } + 1} joinToString(\"$sep\") ⇒ kit.text.sep · kit.text.listSep" }
                    .toList()
            val glyphHits = if (inHome) emptyList() else lits.filter { it.body in glyphs }.map { "$name:${it.line} 字形「${it.body}」⇒ Glyphs" }
            words + joins + glyphHits
        }

    /** `Glyphs.kt` 里的字面：每条都得是一个字形（单个、不是字母数字的字符）。 */
    private fun glyphsOf(text: String): Pair<Set<String>, List<String>> {
        val lits = KotlinSourceScanner.literalsOf(text)
        val bad = lits.filterNot { isGlyph(it.body) }.map { "Glyphs.kt:${it.line} \"${it.body}\" 不是一个字形" }
        return lits.map { it.body }.filter(::isGlyph).toSet() to bad
    }

    private fun isGlyph(s: String): Boolean = s.codePointCount(0, s.length) == 1 && !Character.isLetterOrDigit(s.codePointAt(0)) && !s[0].isWhitespace()

    @Test
    fun positiveControlCatchesEachKind() {
        val glyphHome = "val A = \"←\"\nval B = \"✓\"\n"
        val (glyphs, bad) = glyphsOf(glyphHome)
        assertEquals(setOf("←", "✓"), glyphs)
        assertEquals(emptyList<String>(), bad)
        assertEquals(1, glyphsOf("val C = \"返回\"").second.size)
        val dollar = "$"
        val sample =
            listOf(
                "val a = \"x · y\"",
                "val b = \"tmux: s\"",
                "val c = \"「$dollar{n}」\"",
                "val d = \"a、b\"",
                "val e = xs.joinToString(\", \")",
                "val f = xs.joinToString(\"\\n\")",
                "val g = \"←\"",
                "Log.w(TAG, \"一句 → 带箭头的不算\")",
                "// 注释里的 · 不算",
                "val h = xs.joinToString(separator = \"; \") { it }",
                "val i = xs.joinToString(\"\"\" | \"\"\")",
                "val j = xs.joinToString(sep, prefix = \"( \")",
            ).joinToString("\n")
        val got = hitsOf(listOf("src/mobile/app/src/main/x.kt" to sample, MobileMainSources.GLYPHS to glyphHome), glyphs).map { it.substringBefore(' ') }
        assertEquals(listOf("x.kt:1", "x.kt:2", "x.kt:3", "x.kt:3", "x.kt:4", "x.kt:5", "x.kt:10", "x.kt:11", "x.kt:7"), got)
    }

    @Test
    fun noLiteralSpellsASeparatorQuoteTmuxTagOrGlyph() {
        val root = MobileMainSources.repoRoot()
        val files = MobileMainSources.files(root)
        assertTrue("生产 Kotlin 一份都没扫到（实得 ${files.size}）⇒ 扫描面写错了，本条会恒绿", files.size > MobileMainSources.MIN_FILES)
        val home = files.firstOrNull { it.first == MobileMainSources.GLYPHS }
        assertTrue("找不到字形的家 ${MobileMainSources.GLYPHS}（判据自己失效了）", home != null)
        val (glyphs, bad) = glyphsOf(home!!.second)
        assertTrue("Glyphs.kt 里一个字形都没认出 ⇒ 读法瞎了，第 3 条会恒绿", glyphs.isNotEmpty())
        assertEquals("Glyphs.kt 只登字形", emptyList<String>(), bad)
        val hits = hitsOf(files, glyphs)
        val byFile = hits.map { it.substringBefore(':') }.toSet()
        val fresh = hits.filter { it.substringBefore(':') !in RESIDUAL }
        assertEquals("字面里写死了分隔 · 引号 · tmux 字样或字形：照箭头后面那一处改\n" + fresh.joinToString("\n"), emptyList<String>(), fresh)
        assertEquals("残余名单里的那份已经干净了 ⇒ 从 RESIDUAL 删掉", emptySet<String>(), RESIDUAL - byFile)
    }

    private companion object {
        /**
         * `joinToString(` 的分隔写成字面的那一处（头一个实参，或具名的 `separator =`；普通串或三引号串），取它的内容。
         * 认不出：分隔先放进变量再传、具名实参排在另一个带字面的实参后面。
         */
        val JOIN = Regex("\\bjoinToString\\((?:[^()\"]*?\\bseparator\\s*=\\s*|\\s*)(?:\"\"\"(.*?)\"\"\"|\"((?:[^\"\\\\\\n]|\\\\.)*)\")", RegexOption.DOT_MATCHES_ALL)

        /** 写死了就红的那几样 → 它住的那个文案键。 */
        val HOMES =
            listOf(
                "·" to "kit.text.sep",
                "tmux:" to "terminal.tag.tmux",
                "「" to "kit.text.quote",
                "」" to "kit.text.quote",
                "、" to "kit.text.listSep",
            )

        /** 已知残余（文件名）：`HostScreens.kt` 的地址列举 `joinToString(", ")`，改读 `kit.text.listSep` 之后删这一条。 */
        val RESIDUAL = setOf("HostScreens.kt")
    }
}
