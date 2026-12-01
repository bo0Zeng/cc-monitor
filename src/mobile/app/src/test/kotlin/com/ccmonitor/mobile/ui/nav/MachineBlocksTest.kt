package com.ccmonitor.mobile.ui.nav

import com.ccmonitor.mobile.core.wire.gen.FeatureState
import com.ccmonitor.mobile.core.wire.gen.Tier
import com.ccmonitor.mobile.ui.MOBILE_FEATURES
import org.junit.Assert.assertEquals
import org.junit.Test

/** 机器页（「{machine} 上的偏好」那一节末尾）插件的块：照登记处各行的 `machineBlocks` 摆，只摆那台答过、说开着的那几个插件的。 */
class MachineBlocksTest {
    @Test
    fun machineBlocksFollowTheRegistryAndOnlyTheOnesTheMachineSaysAreOn() {
        val translate = MOBILE_FEATURES.single { it.name == "translate" }
        assertEquals("translate 往机器页登一块（「译成」那一行）", 1, translate.machineBlocks.size)
        val on = listOf(FeatureState.On("translate", Tier.OPTIONAL, emptyList()))
        val off = listOf(FeatureState.Off("translate", Tier.OPTIONAL, emptyList()))
        assertEquals("开着 ⇒ 照登记处摆它的块", translate.machineBlocks, machineBlocksOn(MOBILE_FEATURES, on))
        assertEquals("关着 ⇒ 不摆", emptyList<Any>(), machineBlocksOn(MOBILE_FEATURES, off))
        assertEquals("那台还没答过 ⇒ 不摆（入口照摆，机器页的块等那台答了才有东西画）", emptyList<Any>(), machineBlocksOn(MOBILE_FEATURES, null))
    }
}
