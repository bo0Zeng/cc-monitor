package com.ccmonitor.mobile.ui.common

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.ui.Glyphs
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.monoBody

/*
 * 底部选择面板那几样小件：外壳 · 头 · 一行 · 号牌 · 「默认」小标。新建会话 · 账号 · 用量 · 轮换 · 设置都用。
 * 一行 52 dp 起（两行 64）；勾选那一颗是字（不在图标表里）。
 */

/** 底部抽屉的外壳（`--card` 底、上两角圆）。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Sheet(
    onDismiss: () -> Unit,
    content: @Composable () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = MaterialTheme.colorScheme.surfaceContainer) {
        Column(
            Modifier
                .fillMaxWidth()
                .heightIn(max = 640.dp)
                .verticalScroll(rememberScrollState())
                .padding(bottom = 16.dp),
        ) { content() }
    }
}

/** 抽屉头：标题（16 · 600）＋ 右边机器名（灰）。 */
@Composable
internal fun SheetHead(
    title: String,
    machine: String?,
) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 4.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
        machine?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
}

/**
 * 抽屉里的一行：行首 · 一二行字 · 行尾。选中 ⇒ 淡底 ＋ 勾；[enabled] 为假 ⇒ 灰（照样能长按、行尾的按钮照样能点）。
 * 52 dp 起（两行 64）。
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun PickRow(
    title: String,
    tag: String,
    modifier: Modifier = Modifier,
    second: String? = null,
    selected: Boolean = false,
    enabled: Boolean = true,
    mono: Boolean = false,
    onClick: () -> Unit = {},
    onLongClick: (() -> Unit)? = null,
    lead: (@Composable () -> Unit)? = null,
    trail: (@Composable RowScope.() -> Unit)? = null,
) {
    val tokens = LocalAppTokens.current
    val bg = if (selected) tokens.selectedBg else Color.Transparent
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = if (second == null) 52.dp else 64.dp)
            .background(bg)
            .combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .padding(horizontal = 20.dp, vertical = 8.dp)
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val dim = Modifier.alpha(if (enabled) 1f else DIM)
        lead?.let { Box(dim) { it() } }
        Column(dim.weight(1f)) {
            Text(
                title,
                style = if (mono) monoBody else MaterialTheme.typography.bodyLarge,
                maxLines = 1,
                overflow = TextOverflow.StartEllipsis,
            )
            second?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1) }
        }
        trail?.invoke(this)
        // 勾用强调色（今天的主题槽里强调色在 `primary`）。
        if (selected) Text(Glyphs.CHECK, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.titleMedium)
    }
}

/** 号牌：号色那一格做底、号牌字照那台写好的（[text]）。那台没给号色 ⇒ 中性底（不猜一格像真的色）；没给这个号 ⇒ 字写「—」。 */
@Composable
internal fun AccountBadge(
    text: String?,
    color: Int?,
    size: Int = 22,
) {
    val acct = LocalAppTokens.current.acct
    val (bg, ink) = color?.let { acct.getOrNull(it) }?.let { it.bg to it.ink } ?: (MaterialTheme.colorScheme.surfaceContainerHighest to MaterialTheme.colorScheme.onSurfaceVariant)
    Box(Modifier.size(size.dp).background(bg, RoundedCornerShape(4.dp)), contentAlignment = Alignment.Center) {
        Text(text ?: copyText("acct.val.none"), color = ink, fontSize = 10.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, maxLines = 1)
    }
}

/** 「默认」小标（号名旁边那一格）。 */
@Composable
internal fun DefaultTag() {
    Surface(
        shape = RoundedCornerShape(4.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Text(
            copyText("resumeSelect.option.defaultBare"),
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
        )
    }
}

private const val DIM = 0.45f
