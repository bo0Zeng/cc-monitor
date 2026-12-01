package com.ccmonitor.mobile.ui.common

import com.ccmonitor.mobile.testing.KotlinSourceScanner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** ［复制详情］放进剪贴板的那一份与画不画由核心定（[copyDetailBody] 转调 `Core.detailBody`）：详情空或只有空白 ⇒ 不画；有 ⇒ 上屏那一句 ＋ 换行 ＋ 详情。 */
class CopyDetailBodyTest {
    @Test
    fun `详情空 · 只有空白 · 缺 ⇒ 不画；有 ⇒ 那一句接换行接详情`() {
        assertNull("详情空", copyDetailBody("标题\n那一句", ""))
        assertNull("详情只有空白", copyDetailBody("那一句", "  \n"))
        assertNull("详情缺", copyDetailBody("那一句", null))
        assertEquals("命令已发出 · 会话未报到\n已等 43s 未报到\n\$ claude\n  ╭──", copyDetailBody("命令已发出 · 会话未报到\n已等 43s 未报到", "\$ claude\n  ╭──"))
    }

    /** 两颗按钮都不另判：CopyDetailButton 照 [copyDetailBody]（转调核心），CopyBodyButton 只认 `null` 不画；这份文件里不判空、不拼。 */
    @Test
    fun `按钮那一份不判空不拼，只照核心交的`() {
        val src =
            File("src/main/kotlin/com/ccmonitor/mobile/ui/common/CopyDetailButton.kt").takeIf { it.isFile }
                ?: File("app/src/main/kotlin/com/ccmonitor/mobile/ui/common/CopyDetailButton.kt")
        val code = KotlinSourceScanner.codeOnlyKeepingLiterals(src.readText())
        assertEquals("这份文件里不判空：$code", 0, Regex("Blank|isEmpty|trim").findAll(code).count())
        assertEquals("这份文件里不拼换行：$code", 0, Regex("\"\\\\n\"").findAll(code).count())
        assertTrue("copyDetailBody 只转调核心", "= Core.detailBody(text, detail)" in code)
        val detail = code.substring(code.indexOf("fun CopyDetailButton("), code.indexOf("\n}", code.indexOf("fun CopyDetailButton(")))
        assertTrue("CopyDetailButton 照 copyDetailBody：$detail", "CopyBodyButton(copyDetailBody(text, detail))" in detail)
    }
}
