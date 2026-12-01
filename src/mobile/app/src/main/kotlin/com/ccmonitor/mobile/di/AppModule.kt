package com.ccmonitor.mobile.di

import com.ccmonitor.mobile.cache.LocalCache
import com.ccmonitor.mobile.core.data.db.MachineNamer
import com.ccmonitor.mobile.core.data.repo.HostRepository
import com.ccmonitor.mobile.dev.DevSeeder
import com.ccmonitor.mobile.link.BackendFiles
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.service.KeepAliveWork
import com.ccmonitor.mobile.ssh.HostConnector
import com.ccmonitor.mobile.ssh.machineName
import com.ccmonitor.mobile.ssh.machineNames
import com.ccmonitor.mobile.ui.MOBILE_FEATURES
import org.koin.android.ext.koin.androidContext
import org.koin.dsl.module

/** :app 的 Koin 模块：公共那几样，各功能的注入表照登记处 [MOBILE_FEATURES] 并进来。 */
val appModule =
    module {
        includes(MOBILE_FEATURES.mapNotNull { it.module })
        // 状态库 23→24 那一跳给跳板取名照核心那一份（core-data 只声明这一口）。
        single { MachineNamer(::machineNames) }
        // 每台一条常驻流（进程级）；会话屏每台一份清单、抽屉「最近」一份，都经它问那台。
        single {
            val hosts = get<HostRepository>()
            val files = BackendFiles(androidContext())
            val cache = get<LocalCache>()
            HostBackends(
                get(),
                labelOf = { id -> hosts.machineName(id) },
                keptOf = cache::batches,
                saves = get(),
                backendSlots = files::slots,
            )
        }
        // 本地落盘：缓存（会话列表 · 记录页 · 续点，缓存库）· 这一端手上的（待发 · 草稿 · 在做的一组，状态库）。
        single { LocalCache(get(), get()) }
        single { HostConnector(get(), get(), get()) }
        // 保活服务的存活判据（会话 · 在飞轮次 · 核心里在传的）：服务照它自停，应用照它在「有活」那一下起服务。
        single { KeepAliveWork(get(), get(), get()) }
        single { DevSeeder(androidContext(), get(), get()) }
    }
