package com.ccmonitor.mobile.ui

import com.ccmonitor.mobile.core.wire.gen.Plugin
import com.ccmonitor.mobile.testing.KotlinSourceScanner
import com.ccmonitor.mobile.ui.nav.PUBLIC_ROUTES
import com.ccmonitor.mobile.ui.nav.ROUTE_ORDER
import com.ccmonitor.mobile.ui.nav.Screen
import com.ccmonitor.mobile.ui.nav.navRoutes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * **手机登记处**：导航图 `AppNavHost.kt` 与注入表 `AppModule.kt` 只读汇总表 [MOBILE_FEATURES]，不点名功能；
 * 各功能在 `ui/<名>/<名>Feature.kt` 登自己那一份（只引不写逻辑）；功能名是登记处那一套（生成的 [Plugin]），
 * 先后照它；导航的先后钉在金样上。
 */
class MobileFeaturesTest {
    @Test
    fun theUiFolderHoldsFeaturesAndThePublicTable() {
        // 空目录不算（git 不收空目录，挪完留下的空壳不是仓里的东西）
        val entries = uiDir().list { dir, name -> File(dir, name).walkTopDown().any { it.isFile } }.orEmpty().toSortedSet()
        val dirs = entries.filter { File(uiDir(), it).isDirectory }.toSortedSet()
        assertTrue("前提：`ui/` 底下得真读到目录：${uiDir().absolutePath}", dirs.size > 5)
        val features = MOBILE_FEATURES.map { it.name }.toSortedSet()
        assertTrue("每个功能在 `ui/` 底下各有一个文件夹：$features ⊄ $dirs", dirs.containsAll(features))
        assertEquals("公共表里不写功能名", emptySet<String>(), features.intersect(PUBLIC.keys))
        assertEquals(
            "`ui/` 底下 == 功能文件夹 ∪ 公共表（新目录或文件要么是功能名，要么登进公共表带理由；登了不在也红）",
            (features + PUBLIC.keys).toSortedSet(),
            entries,
        )
    }

    @Test
    fun publicCodeNamesNoFeature() {
        val features = backendFeatures().toSet()
        val files = publicFiles()
        assertTrue("前提：公共件得真读到：${files.size}", files.size > 20)
        assertTrue("前提：导航图与注入表在公共件里", files.containsAll(listOf("ui/nav/AppNavHost.kt", "di/AppModule.kt")))
        val found = files.flatMap { rel -> namedFeatures(rel, features).map { "$rel → $it" } }.toSortedSet()
        assertEquals("公共件不点名功能（要功能的那一样走登记处 · 宿主口，或挪进公共件）", emptySet<String>(), found)
    }

    /** 一份文件（去掉注释与字面量）里点名的功能包。 */
    private fun namedFeatures(
        rel: String,
        features: Set<String>,
    ): Set<String> {
        val code = KotlinSourceScanner.codeOnlyDroppingLiterals(File(mainDir(), rel).readText())
        return NAMED
            .findAll(code)
            .map { it.groupValues[1] }
            .filter { it in features }
            .toSet()
    }

    /** 公共件：`app/src/main/kotlin/com/ccmonitor/mobile/` 底下除 `ui/<功能>/` 与汇总表以外的每一份（相对那一层）。 */
    private fun publicFiles(): List<String> {
        val featureDirs = MOBILE_FEATURES.map { "ui/${it.name}/" }
        return mainDir()
            .walkTopDown()
            .filter { it.isFile && it.extension == "kt" }
            .map { it.relativeTo(mainDir()).invariantSeparatorsPath }
            .filter { rel -> rel != SUMMARY && featureDirs.none { rel.startsWith(it) } }
            .sorted()
            .toList()
    }

    @Test
    fun theTableNamesBackendFeaturesInTheirOrder() {
        val names = MOBILE_FEATURES.map { it.name }
        assertEquals("汇总表一个功能只一行：$names", names.distinct(), names)
        val backend = backendFeatures()
        assertTrue("汇总表里有后端登记处没有的功能：$names ⊄ $backend", backend.containsAll(names))
        assertEquals("汇总表的先后照后端 FEATURES", backend.filter { it in names }, names)
        val onDisk = uiDir().list { dir, name -> File(dir, "$name/${registrationFile(name)}").isFile }.orEmpty().toSortedSet()
        assertEquals("盘上的 ui/<名>/<名>Feature.kt == 汇总表（多一份没登 · 登了没有都红）", names.toSortedSet(), onDisk)
    }

    @Test
    fun eachRegisteredRouteAddsThatVeryDestination() {
        for (n in MOBILE_FEATURES.map { it.name }) {
            val reg = KotlinSourceScanner.codeOnlyKeepingLiterals(File(uiDir(), "$n/${registrationFile(n)}").readText())
            val sources =
                (File(uiDir(), n).listFiles() ?: emptyArray())
                    .filter { it.extension == "kt" }
                    .joinToString("\n") { KotlinSourceScanner.codeOnlyKeepingLiterals(it.readText()) }
            val routes = MOBILE_FEATURES.first { it.name == n }.routes
            assertEquals("$n 的登记里每一行都得写成 FeatureRoute(Screen.X.route, NavGraphBuilder::f)", routes.size, routePairs(reg).size)
            assertEquals("$n 登的路由串与它加进导航图的那一条对不上", emptyList<String>(), mismatches(reg, sources))
        }
    }

    @Test
    fun aRegistrationPointingAtTheWrongRouteFunctionIsCaught() {
        val reg = "FeatureRoute(Screen.Usage.route, NavGraphBuilder::accountsRoute)"
        val sources = "internal fun NavGraphBuilder.accountsRoute(nav: NavHostController) {\n    composable(Screen.Accounts.route) { }\n}\n"
        assertEquals(listOf("Usage ⇐ accountsRoute 加的是 Accounts"), mismatches(reg, sources))
        assertEquals(emptyList<String>(), mismatches(reg.replace("Usage", "Accounts"), sources))
    }

    /** 登记里的 `FeatureRoute(Screen.X.route, NavGraphBuilder::f)` ⇒ (X, f)。 */
    private fun routePairs(reg: String) = ROUTE_PAIR.findAll(reg).map { it.groupValues[1] to it.groupValues[2] }.toList()

    /** 每一行登的 `Screen.X` 与 `f` 函数体里唯一那个 `composable(Screen.Y.route` 的 Y 不等 ⇒ 记一条。 */
    private fun mismatches(
        reg: String,
        sources: String,
    ): List<String> =
        routePairs(reg).mapNotNull { (screen, fn) ->
            val at = Regex("""fun NavGraphBuilder\.$fn\(""").find(sources)?.range?.last
            val body = at?.let { sources.substring(it).substringBefore("\n}\n") }.orEmpty()
            val added = COMPOSED.findAll(body).map { it.groupValues[1] }.toList()
            if (added == listOf(screen)) null else "$screen ⇐ $fn 加的是 ${added.joinToString(",").ifEmpty { "（没找到）" }}"
        }

    @Test
    fun registrationsOnlyReference() {
        assertTrue("前提：汇总表里得有功能", MOBILE_FEATURES.isNotEmpty())
        for (n in MOBILE_FEATURES.map { it.name }) {
            val code = KotlinSourceScanner.codeOnlyDroppingLiterals(File(uiDir(), "$n/${registrationFile(n)}").readText())
            assertTrue("$n 的登记里写了块或函数（只许引）", !code.contains('{') && !Regex("""\bfun\b""").containsMatchIn(code))
            assertEquals("$n 的登记只有一个顶层 val", 1, Regex("""\bval\b""").findAll(code).count())
        }
    }

    @Test
    fun theNavigationOrderIsTheGoldenOne() {
        assertEquals(GOLDEN_ORDER, navRoutes(MOBILE_FEATURES, PUBLIC_ROUTES, ROUTE_ORDER).map { it.route })
    }

    @Test
    fun aRouteNobodyRegistersOrNobodyOrdersFailsLoudly() {
        val listed = runCatching { navRoutes(MOBILE_FEATURES, PUBLIC_ROUTES, ROUTE_ORDER + "nowhere") }
        assertTrue("排了没人登的路由要当场炸", listed.isFailure)
        val unlisted = runCatching { navRoutes(MOBILE_FEATURES, PUBLIC_ROUTES, ROUTE_ORDER.drop(1)) }
        assertTrue("登了没排进去的路由要当场炸", unlisted.isFailure)
    }

    private fun registrationFile(name: String) = name.replaceFirstChar { it.uppercase() } + "Feature.kt"

    /** 登记处编进来的插件、照登记处的先后：生成的 [Plugin]。 */
    private fun backendFeatures(): List<String> = Plugin.entries.map { it.wire }

    private fun mainDir(): File =
        generateSequence(File(".").absoluteFile.normalize()) { it.parentFile }
            .take(MAX_WALK_UP)
            .map { File(it, MAIN) }
            .firstOrNull { it.isDirectory }
            ?: error("找不到 $MAIN（往上 $MAX_WALK_UP 层都没有）：${File(".").absolutePath}")

    private fun uiDir(): File = File(mainDir(), "ui")

    private companion object {
        const val MAX_WALK_UP = 8
        const val MAIN = "src/mobile/app/src/main/kotlin/com/ccmonitor/mobile"
        val NAMED = Regex("""com\.ccmonitor\.mobile\.ui\.(\w+)\.""")
        val ROUTE_PAIR = Regex("""FeatureRoute\(\s*Screen\.(\w+)\.route\s*,\s*NavGraphBuilder::(\w+)\s*\)""")
        val COMPOSED = Regex("""composable\(\s*Screen\.(\w+)\.route\b""")

        /** 汇总表：唯一许引各功能登记的那一份（相对 `app/src/main/kotlin/com/ccmonitor/mobile/`）。 */
        const val SUMMARY = "ui/MobileFeatures.kt"

        /** `ui/` 底下不是功能文件夹的，逐份登（判法：删掉任何一个功能它都还要在）。 */
        val PUBLIC: Map<String, String> =
            mapOf(
                "ClipboardExt.kt" to "剪贴板小工具，几处都用",
                "MobileFeatures.kt" to "汇总表本身",
                "claude" to "Claude 正文的画法（Markdown · diff · 公式 · 思考），几个功能都画",
                "common" to "几个功能共用的小件（机器条 · 状态点 · 开关 …）",
                "drawer" to "抽屉外壳",
                "nav" to "导航外壳与登记处的形状",
                "settings" to "设置屏骨架与公共那几块",
                "theme" to "主题",
            )

        /** 导航图里各目的地的先后（搬进登记处之前 `NavHost { … }` 里那几条，之后加的功能照它的位置插进去）。 */
        val GOLDEN_ORDER =
            listOf(
                Screen.Launch.route,
                Screen.Hosts.route,
                Screen.Conversations.route,
                Screen.History.route,
                Screen.Chat.route,
                Screen.Overview.route,
                Screen.Terminals.route,
                Screen.Settings.route,
                Screen.Plugins.route,
                Screen.Accounts.route,
                Screen.Usage.route,
                Screen.Rotation.route,
                Screen.RotationHere.route,
                Screen.Agents.route,
                Screen.Agent.route,
                Screen.Plan.route,
                Screen.PlanSlice.route,
                Screen.PlanCell.route,
                Screen.Screens.route,
                Screen.Session.route,
                Screen.Identities.route,
                Screen.Keys.route,
                "host/new",
                Screen.HostEdit.route,
            )
    }
}
