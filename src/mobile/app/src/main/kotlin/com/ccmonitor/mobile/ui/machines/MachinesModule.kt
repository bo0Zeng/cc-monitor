package com.ccmonitor.mobile.ui.machines

import org.koin.androidx.viewmodel.dsl.viewModel
import org.koin.dsl.module

/** machines 的注入表：密钥 VM · 机器编辑 VM。 */
internal val machinesModule =
    module {
        viewModel { IdentityViewModel(get()) }
        viewModel { HostViewModel(get(), get(), get(), get(), get()) }
    }
