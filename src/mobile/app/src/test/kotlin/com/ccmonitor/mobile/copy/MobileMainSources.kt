package com.ccmonitor.mobile.copy

import java.io.File

/**
 * 夹具，不测东西：手机各模块 `src/main/` 下的生产 Kotlin（相对仓根的路径 ＋ 正文），扫源码的判据共用这一群。
 *
 * 用它的：`HardcodedSeparatorTest`（写死的分隔 · 引号 · 字形）· `MobileLiteralsTest`（写死的界面中文）· `MachineBarTest`（语气配色只住一处）。
 * 一群文件只在这里定：哪几层目录不进来（[SKIPPED_DIRS]）、仓根怎么认（[repoRoot]），各判据不另写一份。
 */
object MobileMainSources {
    /** 认仓根用的那一份（往上找到它所在的那一层）。 */
    const val ANCHOR = "tests/copy/mobile-literal-exempt.json"

    /** 字形的家：当图标用的字形只住这一份（`HardcodedSeparatorTest` 守）。 */
    const val GLYPHS = "src/mobile/core-ui/src/main/kotlin/com/ccmonitor/mobile/core/ui/Glyphs.kt"

    /** 语气配色的家：照语气分档 · 取色只住这一份（`MachineBarTest` 守）。 */
    const val TONE_INK = "src/mobile/core-ui/src/main/kotlin/com/ccmonitor/mobile/core/ui/theme/ToneInk.kt"

    // `detekt-rules`：手机的开发工具（本仓的 detekt 规则，只在 detekt 跑时装进去），不是产品代码，它的字不上屏。
    val SKIPPED_DIRS = setOf("build", ".git", ".gradle", ".idea", "libs", ".codepicture", "generated", "detekt-rules")

    /** 份数下限：只用来证明扫描面是真的，不钉准数。 */
    const val MIN_FILES = 100

    fun repoRoot(): File =
        generateSequence(File("").absoluteFile) { it.parentFile }
            .firstOrNull { File(it, ANCHOR).isFile }
            ?: error("找不到仓根（往上没有 $ANCHOR）：${File("").absolutePath}")

    /** 手机各模块 `src/main/` 下的 `.kt`：（相对仓根的路径, 正文），按路径排。 */
    fun files(root: File = repoRoot()): List<Pair<String, String>> =
        File(root, "src/mobile")
            .walkTopDown()
            .onEnter { it.name !in SKIPPED_DIRS }
            .filter { it.isFile && it.extension == "kt" }
            .map { it.relativeTo(root).invariantSeparatorsPath to it }
            .filter { (rel, _) -> "/src/main/" in rel }
            .sortedBy { it.first }
            .map { (rel, f) -> rel to f.readText() }
            .toList()
}
