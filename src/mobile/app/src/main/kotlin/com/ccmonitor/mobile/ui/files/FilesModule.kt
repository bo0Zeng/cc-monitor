package com.ccmonitor.mobile.ui.files

import com.ccmonitor.mobile.core.claude.link.LocalSaves
import com.ccmonitor.mobile.ui.sessions.FILES_TAB_BODY
import com.ccmonitor.mobile.ui.sessions.FilesTabBody
import org.koin.android.ext.koin.androidContext
import org.koin.androidx.viewmodel.dsl.viewModel
import org.koin.core.qualifier.named
import org.koin.dsl.module

/** 会话标签页里的文件页那一屏（交给 sessions 的口）。 */
private val filesTab: FilesTabBody = { hostId, onOpenTerminal, onShowTabs, onEditHost, openPath ->
    FilesScreen(hostId, onOpenTerminal, onShowTabs, onEditHost, openPath)
}

/** files 的注入表：文件屏 VM；下到本机那一侧（每台常驻流按类型取它）；会话标签页里的文件页。 */
internal val filesModule =
    module {
        // 文件屏的浏览状态 VM：读写问那台后端（这台的常驻流）；SSH 连接与终端共用，按持有者计数保活。
        viewModel { (hostId: String) -> FilesViewModel(hostId, get(), get(), get()) }
        single<LocalSaves> { TreeFolder(androidContext().contentResolver) }
        // 会话标签页里的文件页：sessions 照名字取它画，不点名 files。
        single<FilesTabBody>(named(FILES_TAB_BODY)) { filesTab }
    }
