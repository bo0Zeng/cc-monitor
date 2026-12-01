package com.ccmonitor.mobile.ui

import com.ccmonitor.mobile.testing.KotlinSourceScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * **手机功能之间只经对方公开面、边登过**：`ui/<f>/` 底下的生产 `.kt` 写到别的功能 g 的全名
 * `com.ccmonitor.mobile.ui.<g>.<包…>.<名>`（import 与正文里的都算；注释与字面量里的不算）只许是 g 标了
 * `@FeatureApi`（`ui/nav/FeatureApi.kt`）的顶层声明；没标 · 找不到声明 · 通配 `.*` ⇒ 红。
 * 量到的每条 `(from, to)` 都在后端登记处 from 那一个的 `needs` 里（[registeredNeeds]；只判这一向，为什么见
 * `tests/backend/stream/feature_edges_guard.rs` 头注释）。
 * 功能名照汇总表 [MOBILE_FEATURES]，文件属哪个功能照 `ui/<f>/` 文件夹。
 */
class FeatureEdgesTest {
    @Test
    fun thePopulationIsReal() {
        val files = featureFiles()
        assertTrue("前提：汇总表里得有功能：${features()}", features().size >= 5)
        assertTrue("前提：功能文件读得到：${files.size}", files.size > 100)
        assertTrue("前提：量到了边", measured().isNotEmpty())
        assertEquals("功能文件的 package 得是它的文件夹（不然引别的功能可以不写全名，量不到）", emptyList<String>(), misplaced(files))
    }

    @Test
    fun otherFeaturesAreReachedOnlyThroughTheirFace() {
        val bad = measured().filter { !it.face }.map { "${it.file} → ${it.ref}" }
        assertEquals("引了别的功能没标 @FeatureApi 的东西：在对方那一份声明上标 @FeatureApi，或改走公共件 · 宿主口", emptyList<String>(), bad)
    }

    @Test
    fun measuredEdgesAreListedInTheRegistryNeeds() {
        val got = measured().map { "${it.from}→${it.to}" }.toSet()
        assertEquals("这几条功能之间的边没登进 from 那一个的 needs（后端 `registry/<功能>.rs`）：登上，或者拆掉", emptyList<String>(), unlistedEdges(got, registeredNeeds()))
    }

    @Test
    fun theNeedsAreReadAtAll() {
        assertTrue("前提：needs 读得到", registeredNeeds().isNotEmpty())
    }

    @Test
    fun needsReadingAndUnlistedEdgesPositiveControl() {
        assertEquals(listOf("machines", "sessions"), needsOf("    needs: &[\"machines\", super::sessions::FEATURE.name],\n"))
        assertEquals(emptyList<String>(), needsOf("    needs: &[],\n"))
        assertTrue("认不得的写法要抛", runCatching { needsOf("    needs: &[OTHER],\n") }.isFailure)
        assertTrue("读不到那一格要抛", runCatching { needsOf("    tier: x,\n") }.isFailure)
        assertEquals(listOf("bus→plan"), unlistedEdges(setOf("plan→sessions", "bus→plan"), setOf("plan→sessions")))
    }

    @Test
    fun positiveControl() {
        val fs = setOf("sessions", "accounts", "files")
        val pkgs =
            mapOf(
                "ui/sessions" to "",
                "ui/sessions/launch" to
                    "package com.ccmonitor.mobile.ui.sessions.launch\n\n@FeatureApi\nclass DirBrowser(val a: Int)\n\n" +
                    "@FeatureApi\n@Composable\nfun DirBrowseScreen(x: Int) {}\n\ninternal fun Hidden() {}\n" +
                    "@FeatureApi fun Twice(a: Int) = a\nfun Twice(a: String) = a\n",
                "ui/accounts" to "package com.ccmonitor.mobile.ui.accounts\n\n@FeatureApi\n@Composable\nfun LoginSheet() {}\n",
            )
        val hits = { from: String, code: String ->
            crossHits(from, "ui/$from/A.kt", code, fs) { pkgs[it] }.map { "${it.to}:${if (it.face) "face" else it.ref}" }
        }
        val p = "com.ccmonitor.mobile.ui"
        assertEquals(listOf("sessions:face"), hits("files", "import $p.sessions.launch.DirBrowser\n"))
        assertEquals(listOf("sessions:face"), hits("files", "fun f() = $p.sessions.launch.DirBrowseScreen(1)\n"))
        assertEquals(listOf("sessions:$p.sessions.launch.Hidden"), hits("files", "import $p.sessions.launch.Hidden\n"))
        assertEquals(listOf("sessions:$p.sessions.launch.Twice"), hits("files", "import $p.sessions.launch.Twice\n"))
        assertEquals(listOf("sessions:$p.sessions.launch.*"), hits("files", "import $p.sessions.launch.*\n"))
        assertEquals(listOf("sessions:$p.sessions.launch.Gone"), hits("files", "import $p.sessions.launch.Gone\n"))
        assertEquals(listOf("sessions:$p.sessions.nowhere.X"), hits("files", "import $p.sessions.nowhere.X\n"))
        assertEquals(listOf("accounts:face"), hits("sessions", "import $p.accounts.LoginSheet\n"))
        // 自己功能里的 · 公共件 · 没登的名字 · 注释与字面量里的不算
        val quiet = "import $p.files.Mine\nimport $p.common.PickRow\nimport $p.nav.Screen\n// import $p.sessions.launch.Hidden\nval s = \"$p.sessions.launch.Hidden\"\n"
        assertEquals(emptyList<String>(), hits("files", quiet))
        // package 与文件夹不一致认得出
        val files = listOf("ui/files/A.kt" to "package com.ccmonitor.mobile.ui.files\n", "ui/files/b/B.kt" to "/* x */\npackage com.ccmonitor.mobile.ui.sessions\n")
        assertEquals(listOf("ui/files/b/B.kt"), misplaced(files))
    }

    private data class Hit(
        val from: String,
        val to: String,
        val file: String,
        val ref: String,
        val face: Boolean,
    )

    /**
     * 一份功能文件（[rel] 相对 `mobile/`）里写到别的功能的那几处。[code] 是原文；[sourcesOf] 给一个包文件夹（相对 `mobile/`）
     * 里各份 `.kt` 并起来的原文，没有这个文件夹 ⇒ `null`。
     */
    private fun crossHits(
        from: String,
        rel: String,
        code: String,
        features: Set<String>,
        sourcesOf: (dir: String) -> String?,
    ): List<Hit> =
        REF
            .findAll(KotlinSourceScanner.codeOnlyDroppingLiterals(code))
            .mapNotNull { m ->
                val to = m.groupValues[1]
                if (to !in features || to == from) return@mapNotNull null
                Hit(from, to, rel, m.value, isFace(to, m.groupValues[2].split('.').drop(1), sourcesOf))
            }.toList()

    /** 照包一层层往下认文件夹，下一段就是顶层的名字；那个名字在那个文件夹里的顶层声明都标了 `@FeatureApi` ⇒ 是公开面。 */
    private fun isFace(
        feature: String,
        segs: List<String>,
        sourcesOf: (dir: String) -> String?,
    ): Boolean {
        var dir = "ui/$feature"
        var i = 0
        while (i < segs.size && sourcesOf("$dir/${segs[i]}") != null) dir += "/${segs[i++]}"
        val name = segs.getOrNull(i)?.takeIf { it != "*" } ?: return false
        val src = sourcesOf(dir)?.let(KotlinSourceScanner::codeOnlyDroppingLiterals) ?: return false
        val lines = src.lines()
        val decl = Regex("""^(?:(?:@[\w.]+(?:\([^)]*\))?|$MODIFIERS)\s+)*(?:fun\s+interface|class|interface|object|fun|val|var|typealias)\s+(?:<[^>]*>\s*)?(?:[\w.<>?, *]+\.)?$name\b""")
        val heads =
            lines.indices.filter { decl.containsMatchIn(lines[it]) }.map { at ->
                val above = lines.subList(0, at).reversed().takeWhile { ANNOTATION_LINE.matches(it.trimEnd()) }
                (above + lines[at]).joinToString(" ")
            }
        return heads.isNotEmpty() && heads.all { FACE.containsMatchIn(it) }
    }

    private fun features(): Set<String> = MOBILE_FEATURES.map { it.name }.toSet()

    /** 各功能文件夹底下的生产 `.kt`：（相对 `mobile/` · 原文）。 */
    private fun featureFiles(): List<Pair<String, String>> =
        features().flatMap { f ->
            File(uiDir(), f)
                .walkTopDown()
                .filter { it.isFile && it.extension == "kt" }
                .map { it.relativeTo(mainDir()).invariantSeparatorsPath to it.readText() }
                .toList()
        }

    private fun measured(): List<Hit> {
        val fs = features()
        val cache = HashMap<String, String?>()
        val sourcesOf = { dir: String ->
            cache.getOrPut(dir) {
                File(mainDir(), dir).takeIf { it.isDirectory }?.let { d ->
                    (d.listFiles() ?: emptyArray()).filter { it.isFile && it.extension == "kt" }.sortedBy { it.name }.joinToString("\n") { it.readText() }
                }
            }
        }
        return featureFiles().flatMap { (rel, code) -> crossHits(rel.split('/')[1], rel, code, fs, sourcesOf) }
    }

    /** 后端登记处各功能的 `needs`，`"from→to"` 的集合（每个功能读它自己那一份 `registry/<f>.rs`）。 */
    private fun registeredNeeds(): Set<String> =
        registryFiles().flatMap { f -> needsOf(File(registryDir(), "$f.rs").readText()).map { "$f→$it" } }.toSet()

    /**
     * 一份 `registry/<f>.rs` 里 `needs: &[…]` 那一格的名字：认 `"<名>"` 与 `super::<名>::FEATURE.name` 两种写法；
     * 读不到那一格、或里面有别的写法 ⇒ 抛（读法坏了不许当成「没有依赖」）。
     */
    private fun needsOf(src: String): List<String> {
        val body = NEEDS.find(src)?.groupValues?.get(1) ?: error("读不出 needs 那一格 —— 读法坏了")
        return body.split(',').map { it.trim() }.filter { it.isNotEmpty() }.map { t ->
            (NEED_NAME.matchEntire(t) ?: NEED_REF.matchEntire(t))?.groupValues?.get(1) ?: error("needs 里认不得的写法：$t")
        }
    }

    /** 量到的边里没登进 needs 的那几条（排好序）。 */
    private fun unlistedEdges(
        got: Set<String>,
        needs: Set<String>,
    ): List<String> = got.filter { it !in needs }.sorted()

    /** `registry/mod.rs` 里声明功能文件的那几行（`pub(super) mod X;`）；插件绑定是私有的 `mod X;`，不算功能。 */
    private fun featureMods(): Set<String> =
        File(registryDir(), "mod.rs")
            .readLines()
            .map { it.trim() }
            .filter { it.startsWith("pub(super) mod ") }
            .toSet()

    /** 后端登记处每功能一份的文件名（`mod.rs` 与插件绑定不算；与 `FEATURES` 两向相等由 `MobileFeaturesTest` 钉住）。 */
    private fun registryFiles(): List<String> =
        (registryDir().listFiles() ?: emptyArray())
            .filter { it.isFile && it.extension == "rs" && "pub(super) mod ${it.nameWithoutExtension};" in featureMods() }
            .map { it.nameWithoutExtension }
            .sorted()

    private fun registryDir(): File =
        generateSequence(mainDir()) { it.parentFile }.map { File(it, REGISTRY) }.firstOrNull { it.isDirectory }
            ?: error("找不到 $REGISTRY（从 ${mainDir()} 往上）")

    /** package 不是它所在文件夹的那几份（相对 `mobile/`）。 */
    private fun misplaced(files: List<Pair<String, String>>): List<String> = files.filter { (rel, code) -> packageOf(code) != expectedPackage(rel) }.map { it.first }

    private fun packageOf(code: String): String? = PACKAGE.find(KotlinSourceScanner.codeOnlyDroppingLiterals(code))?.groupValues?.get(1)

    private fun expectedPackage(rel: String): String = "com.ccmonitor.mobile." + rel.substringBeforeLast('/').replace('/', '.')

    private fun mainDir(): File =
        generateSequence(File(".").absoluteFile.normalize()) { it.parentFile }
            .take(MAX_WALK_UP)
            .map { File(it, MAIN) }
            .firstOrNull { it.isDirectory }
            ?: error("找不到 $MAIN（往上 $MAX_WALK_UP 层）：${File(".").absolutePath}")

    private fun uiDir(): File = File(mainDir(), "ui")

    private companion object {
        const val MAX_WALK_UP = 8
        const val MAIN = "src/mobile/app/src/main/kotlin/com/ccmonitor/mobile"
        const val REGISTRY = "src/backend/stream/inbound/registry"
        val NEEDS = Regex("""(?m)^\s*needs:\s*&\[([^\]]*)\]""")
        val NEED_NAME = Regex("\"([a-z_]+)\"")
        val NEED_REF = Regex("""super::([a-z_]+)::FEATURE\.name""")
        val REF = Regex("""com\.ccmonitor\.mobile\.ui\.(\w+)((?:\.(?:\w+|\*))+)""")
        val PACKAGE = Regex("""(?m)^\s*package\s+([\w.]+)""")

        /** 只有注解的一行（声明上面那几行）；同一行接着声明的不算（那是上一个声明）。 */
        val ANNOTATION_LINE = Regex("""@[\w.]+(?:\([^)]*\))?""")
        val FACE = Regex("""@(?:[\w.]+\.)?FeatureApi\b""")
        const val MODIFIERS =
            "public|internal|private|protected|data|sealed|enum|abstract|open|inline|value|annotation|suspend|const|tailrec|operator|infix"
    }
}
