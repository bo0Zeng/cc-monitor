package com.ccmonitor.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * 进仓的 Baseline Profile（`:baselineprofile` 的生成器录出来的那一份）盖住录的两条路，app 带着装它的 profileinstaller。
 *
 * - 冷启到主屏：Application · 那一个 Activity · 导航宿主各有规则。
 * - 打开一条长会话往上滑：会话列表 · 聊天屏 · 阅读面 · 正文排版各有规则。
 * 一条路的类整片不在 ⇒ 生成器没走到那一屏（或那一屏改了名、该重生成）。
 * profile 只在 profileinstaller 在的时候对侧装的包起效（首启后台装）：它的两个入口类要在 app 的运行时依赖里。
 */
class BaselineProfileTest {
    private val profile = File("src/main/generated/baselineProfiles/baseline-prof.txt")

    /** 规则里出现过的类（`L…;`，方法规则取 `->` 之前那一截，前缀的 HSP 标记去掉）。 */
    private val classes: Set<String> by lazy {
        profile
            .readLines()
            .map { it.trim().trimStart('H', 'S', 'P').substringBefore("->") }
            .filter { it.startsWith("L") && it.endsWith(";") }
            .toSet()
    }

    private fun assertCovered(
        path: String,
        wanted: List<String>,
    ) {
        assertTrue("$profile 不在：先跑 src/mobile/scripts/baseline-profile.sh gen", profile.isFile)
        val missing = wanted.filterNot { w -> classes.any { it == "L$w;" || it.startsWith("L$w$") } }
        assertTrue("$path 那条路的类没进 profile：$missing", missing.isEmpty())
    }

    @Test
    fun coldStartToMainScreenIsInProfile() =
        assertCovered(
            "冷启到主屏",
            listOf(
                "com/ccmonitor/mobile/CcMonitorApp",
                "com/ccmonitor/mobile/MainActivity",
                "com/ccmonitor/mobile/ui/nav/AppNavHostKt",
            ),
        )

    @Test
    fun openLongSessionAndScrollUpIsInProfile() =
        assertCovered(
            "打开长会话往上滑",
            listOf(
                "com/ccmonitor/mobile/ui/sessions/history/HostChats",
                "com/ccmonitor/mobile/ui/sessions/record/ChatRecord",
                "com/ccmonitor/mobile/ui/claude/ClaudeReadingPaneKt",
                "com/ccmonitor/mobile/ui/claude/MdDocKt",
            ),
        )

    /**
     * profile 是录出来的生成物：挪包 · 改名之后它点名的类就落空（规则悄悄失效、没人发现）。本仓的每个类（`com/ccmonitor/…`）
     * 要在 app 的测试类路径里认得出（认的是哪一截见 [checkedName]）。
     * 红了 ⇒ 用 `src/mobile/scripts/baseline-profile.sh` 重录，不手改。
     */
    @Test
    fun everyOwnClassTheProfileNamesStillExists() {
        assertTrue("$profile 不在：先跑 src/mobile/scripts/baseline-profile.sh gen", profile.isFile)
        val loader = javaClass.classLoader
        val known = { name: String -> runCatching { Class.forName(name, false, loader) }.isSuccess }
        val ours = classes.filter { it.startsWith("Lcom/ccmonitor/") }
        val gone =
            ours
                .map { it.removePrefix("L").removeSuffix(";").replace('/', '.') }
                .filterNot { known(checkedName(it)) }
                .sorted()
        assertTrue("profile 里没有一个本仓的类（读法坏了）", ours.isNotEmpty())
        assertTrue("profile 点名、源码里已没有的类 ${gone.size} 个（重录 profile）：${gone.take(40)}", gone.isEmpty())
    }

    @Test
    fun checkedNameKeepsCompilerClassesWhole() =
        listOf(
            "a.ReadingPaneKt\$ReadingPane\$lambda\$8\$0\$\$inlined\$itemsIndexed\$1",
            "a.ComposableSingletons\$ScaffoldKt\$lambda\$-1514016380\$1",
            "a.MigrationsKt\$MIGRATION_24_25\$1",
            "a.ChatsLookKt\$KeepChatsLook\$1\$1",
            "a.Outer\$Renamed",
        ).forEach { assertEquals(it, checkedName(it)) }

    /** D8 / R8 才起的名（JVM 测试类路径上没有）剥掉。 */
    @Test
    fun checkedNameDropsDexSyntheticTail() {
        assertEquals("a.LookKt\$Keep\$1\$1", checkedName("a.LookKt\$Keep\$1\$1\$\$ExternalSyntheticLambda0"))
        assertEquals("a.Foo", checkedName("a.Foo\$-CC"))
    }

    @Test
    fun appCarriesProfileInstaller() {
        listOf("androidx.profileinstaller.ProfileInstallerInitializer", "androidx.profileinstaller.ProfileInstallReceiver").forEach {
            assertTrue("app 的运行时依赖里没有 $it", runCatching { Class.forName(it) }.isSuccess)
        }
    }
}

/**
 * profile 点名的类（JVM 名，`.` 分包）里要在测试类路径上认得出的那一截：按 `$` 分段，D8 / R8 才起的段（`ExternalSynthetic…` ·
 * `-CC` · `-EL`）连同它之后的剥掉，末尾留下的空段（`$$` 的前一半）也去掉；其余整名原样 —— kotlinc 起的类（`$1` · `$$inlined$…` ·
 * Compose 函数与大写属性里的匿名类 · 负数哈希的 `lambda$-123$1`）在 JVM 测试类路径上同名都在，嵌套类改名照样抓得到。
 */
internal fun checkedName(name: String): String =
    name
        .split('$')
        .takeWhile { !it.startsWith("ExternalSynthetic") && it != "-CC" && it != "-EL" }
        .dropLastWhile { it.isEmpty() }
        .joinToString("$")
