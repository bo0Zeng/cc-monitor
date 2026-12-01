package com.ccmonitor.mobile.ui.machines

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.ccmonitor.mobile.core.claude.link.Busy
import com.ccmonitor.mobile.core.claude.link.Deploying
import com.ccmonitor.mobile.core.claude.link.deployFix
import com.ccmonitor.mobile.core.copy.copyText
import com.ccmonitor.mobile.core.data.db.Host
import com.ccmonitor.mobile.core.ui.button.SecondaryButton
import com.ccmonitor.mobile.core.ui.feedback.ErrorLine
import com.ccmonitor.mobile.core.ui.feedback.LocalAppSnackbar
import com.ccmonitor.mobile.core.ui.feedback.clearOfNotice
import com.ccmonitor.mobile.core.ui.icon.BackButton
import com.ccmonitor.mobile.core.ui.icon.Ph
import com.ccmonitor.mobile.core.ui.icon.PhIcon
import com.ccmonitor.mobile.core.ui.icon.PhIconButton
import com.ccmonitor.mobile.core.ui.sheet.ActionSheet
import com.ccmonitor.mobile.core.ui.sheet.SheetAction
import com.ccmonitor.mobile.core.ui.theme.LocalAppTokens
import com.ccmonitor.mobile.core.ui.theme.Touch
import com.ccmonitor.mobile.core.ui.theme.monoSmall
import com.ccmonitor.mobile.core.wire.gen.FirstRunAct
import com.ccmonitor.mobile.core.wire.gen.FirstRunGo
import com.ccmonitor.mobile.core.wire.gen.FirstRunStep
import com.ccmonitor.mobile.core.wire.gen.FirstRunStepId
import com.ccmonitor.mobile.core.wire.gen.LinkLine
import com.ccmonitor.mobile.core.wire.gen.MachineDot
import com.ccmonitor.mobile.core.wire.gen.Tone
import com.ccmonitor.mobile.link.HostBackends
import com.ccmonitor.mobile.ssh.HostLogin
import com.ccmonitor.mobile.ssh.login
import com.ccmonitor.mobile.ssh.machineCheck
import com.ccmonitor.mobile.ssh.machineNameOf
import com.ccmonitor.mobile.ssh.machineNames
import com.ccmonitor.mobile.ui.common.BusyLine
import com.ccmonitor.mobile.ui.common.CopyDetailButton
import com.ccmonitor.mobile.ui.common.HostLink
import com.ccmonitor.mobile.ui.common.HostRowLook
import com.ccmonitor.mobile.ui.common.StatusDot
import com.ccmonitor.mobile.ui.common.barOf
import com.ccmonitor.mobile.ui.common.deployLabel
import com.ccmonitor.mobile.ui.common.rememberDeployPress
import com.ccmonitor.mobile.ui.nav.settingsGroupScreenInsets
import kotlinx.coroutines.launch
import org.koin.androidx.compose.koinViewModel
import org.koin.compose.koinInject
import java.util.UUID

/**
 * 服务器列表那一屏的标题。没有机器时冷启动落在这一屏，它是新用户看到的第一屏。
 * 「SSH 主机」在界面上一律叫「服务器」。
 */
val HOSTS_SCREEN_TITLE: String get() = copyText("detail.label.machine")

/**
 * 钥匙（SSH 密钥）那一屏的标题，以及通往它那颗按钮的字。
 * 叫「钥匙」不叫「身份」，免得与账号身份撞名。
 */
val IDENTITY_SCREEN_TITLE: String get() = copyText("mobIdentity.page.title")

/**
 * 服务器列表。[onConnect] 进这台上空的新对话（`AppNavHost.freshLanding`，哪一家都一样）。
 */
@Composable
fun HostListScreen(
    onConnect: (String) -> Unit,
    onAddHost: () -> Unit,
    onIdentities: () -> Unit,
    onFiles: (String) -> Unit = {},
    onEdit: (String) -> Unit = {},
    onBack: (() -> Unit)? = null,
) {
    val vm = koinViewModel<HostViewModel>()
    val hosts by vm.hosts.collectAsState()
    val looks by vm.rowLooks.collectAsState()
    val tokens = LocalAppTokens.current
    val snackbar = LocalAppSnackbar.current

    // 按 groupId 分组：命名组按名排序在前，未分组的放最后。
    val groups = remember(hosts) { hostGroups(hosts) }
    val showHeaders = groups.any { it.first != null }

    // `MainActivity` 开着 `enableEdgeToEdge()`，不垫 inset 标题会压在状态栏下、FAB 压在手势条上。
    // 垫在最外层 Box 上，FAB 的 `BottomEnd` 也跟着让开。
    Box(Modifier.fillMaxSize().settingsGroupScreenInsets()) {
        Column(Modifier.fillMaxSize()) {
            HostListHeader(vm, onIdentities, onBack)
            if (hosts.isEmpty()) {
                Box(Modifier.fillMaxSize().padding(24.dp), Alignment.Center) { StartCard(zeroHostStart(), onAddHost) }
            } else {
                LazyColumn(Modifier.fillMaxSize()) {
                    groups.forEach { (group, groupHosts) ->
                        if (showHeaders) {
                            item(key = "hdr-${group ?: "__none__"}") {
                                Text(
                                    group ?: copyText("mobHosts.list.ungrouped"),
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                                )
                            }
                        }
                        items(groupHosts, key = { it.host.id }) { (host, name) ->
                            HostRow(
                                name,
                                look = looks[host.id],
                                // 种类跟着 hostId 一起交出去，见本屏头注。
                                onClick = { onConnect(host.id) },
                                onFiles = { onFiles(host.id) },
                                onEdit = { onEdit(host.id) },
                                onDelete = {
                                    val gone = vm.deleteHost(host)
                                    snackbar.showUndo(copyText("machineList.remove.done", "machine" to name)) {
                                        gone.await()?.let { vm.restoreHost(it) }
                                    }
                                },
                            )
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        }
                    }
                }
            }
        }
        // 悬浮按钮：这一屏唯一的主动作，`--accent-strong`（primaryContainer）、圆角 10。
        FloatingActionButton(
            onClick = onAddHost,
            modifier =
                Modifier
                    .align(Alignment.BottomEnd)
                    .clearOfNotice()
                    .padding(24.dp)
                    .semantics { contentDescription = copyText("mobHosts.fab.aria") },
            shape = RoundedCornerShape(tokens.radius.xl),
        ) { PhIcon(Ph.Plus, contentDescription = null) }
    }
}

/**
 * 零台时那一屏的「开始用」：照桌面 `first-run` 那一形（`FirstRunStep`），手机只一步「加一台机器」。
 * 机器表住这部手机、手上就知道是零台，不为这一步另问谁。
 */
internal fun zeroHostStart(): List<FirstRunStep> =
    listOf(
        FirstRunStep(
            id = FirstRunStepId.REMOTE,
            done = false,
            name = copyText("beFirstRun.remote.name"),
            hint = copyText("beFirstRun.phone.hint"),
            act = FirstRunAct(copyText("mobHosts.fab.aria"), FirstRunGo.ADD_MACHINE),
        ),
    )

/** 「开始用」卡：标题 ＋ 一步一行（圈 · 名字 · 一句 · 按钮）；字都是那一步写好的，按钮去处只有加机器那一处。 */
@Composable
private fun StartCard(
    steps: List<FirstRunStep>,
    onAddHost: () -> Unit,
) {
    val tokens = LocalAppTokens.current
    Column(
        Modifier.fillMaxWidth().background(tokens.card, RoundedCornerShape(tokens.radius.l)).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(copyText("firstRun.head.title"), style = MaterialTheme.typography.titleMedium, modifier = Modifier.align(Alignment.CenterHorizontally))
        steps.forEach { st ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                PhIcon(if (st.done) Ph.Check else Ph.Circle, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Column(Modifier.weight(1f)) {
                    Text(st.name, style = MaterialTheme.typography.bodyLarge)
                    Text(st.hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                if (!st.done && st.act.go == FirstRunGo.ADD_MACHINE) Button(onClick = onAddHost) { Text(st.act.label) }
            }
        }
    }
}

/** 列表头部：返回（有上一屏才有）· 标题 · 动作行。 */
@Composable
private fun HostListHeader(
    vm: HostViewModel,
    onIdentities: () -> Unit,
    onBack: (() -> Unit)?,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = Touch.topBar).padding(start = if (onBack == null) 16.dp else 4.dp, end = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        onBack?.let { BackButton(it) }
        Text(HOSTS_SCREEN_TITLE, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
        HostListActions(vm, onIdentities)
    }
}

/** 导入按钮与对话框，状态自管。 */
@Composable
private fun ImportSshConfigButton(vm: HostViewModel) {
    val snackbar = LocalAppSnackbar.current
    val scope = rememberCoroutineScope()
    var show by remember { mutableStateOf(false) }
    PhIconButton(Ph.UploadSimple, copyText("mobIdentity.import.ok"), onClick = { show = true }, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    if (show) {
        ImportSshConfigDialog(
            onDismiss = { show = false },
            onImport = { text ->
                scope.launch {
                    val n = vm.importSshConfig(text)
                    val msg = if (n > 0) copyText("mobHosts.import.added", "n" to n) else copyText("mobHosts.import.none")
                    snackbar.show(msg)
                    show = false
                }
            },
        )
    }
}

/** 粘贴 ssh config 文本导入主机。 */
@Composable
private fun ImportSshConfigDialog(
    onDismiss: () -> Unit,
    onImport: (String) -> Unit,
) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        // 这条路一次填好地址、端口、用户名、钥匙四个字段，多台一起。
        // 文案不提文件名与协议名；也不说「问那台要」，因为实际要手工把那段字粘过来。
        title = { Text(copyText("mobHosts.import.title")) },
        text = {
            Column {
                Text(
                    copyText("mobHosts.import.hint"),
                    style = MaterialTheme.typography.bodySmall,
                )
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 140.dp, max = 300.dp).padding(top = 8.dp),
                    placeholder = { Text(copyText("mobHosts.import.sample")) },
                )
            }
        },
        confirmButton = { SecondaryButton(onClick = { onImport(text) }, enabled = text.isNotBlank()) { Text(copyText("mobIdentity.import.ok")) } },
        dismissButton = { SecondaryButton(onClick = onDismiss) { Text(copyText("kit.dialog.cancel")) } },
    )
}

/** 列表里的一台，带它的名字。 */
internal data class NamedHost(
    val host: Host,
    val name: String,
)

private fun groupOf(host: Host): String? = host.groupId?.trim()?.ifBlank { null }

/** 按 groupId 分组：命名组按名排序在前，未分组的放最后。名字照核心对整张表取的那一份（[machineNameOf]）。 */
internal fun hostGroups(hosts: List<Host>): List<Pair<String?, List<NamedHost>>> {
    val name = machineNameOf(hosts)
    val byGroup = hosts.map { NamedHost(it, name(it.id)) }.groupBy { groupOf(it.host) }
    return buildList {
        byGroup.keys
            .filterNotNull()
            .sorted()
            .forEach { add(it to byGroup.getValue(it)) }
        byGroup[null]?.let { add(null to it) }
    }
}

/** 主机列表头部动作（导入 ssh config / 钥匙）。设置从抽屉底行 ⚙ 进；终端标签页从抽屉「终端」与终端工具条进，这里都不另给。 */
@Composable
private fun HostListActions(
    vm: HostViewModel,
    onIdentities: () -> Unit,
) {
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        // 顶栏两颗图标按钮：导入 · 钥匙；字只当无障碍名。
        ImportSshConfigButton(vm)
        PhIconButton(Ph.Key, IDENTITY_SCREEN_TITLE, onClick = onIdentities, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** 行首那颗点的读屏名：成品那个词；通着时成品不写词 ⇒ 在线（与桌面机器页同一句）。 */
private fun hostDotLabel(look: HostRowLook): String = look.word ?: copyText("ccBus.check.online")

@OptIn(ExperimentalFoundationApi::class) // combinedClickable：点行连接，长按 ＝ ⋯（手机的右键菜单）
@Composable
private fun HostRow(
    name: String,
    look: HostRowLook?,
    onClick: () -> Unit,
    onFiles: () -> Unit,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
) {
    var showMenu by remember { mutableStateOf(false) }
    if (showMenu) {
        val items = hostMenuItems()
        HostRowMenu(name, items, onEdit, onFiles, onDelete, onDismiss = { showMenu = false })
    }
    Column(
        Modifier
            .fillMaxWidth()
            .heightIn(min = Touch.rowDouble)
            // 点行连接；长按 ＝ ⋯。
            .combinedClickable(onClick = onClick, onLongClick = { showMenu = true })
            .padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            StatusDot(look?.dot, look?.takeIf { it.dot != null }?.let(::hostDotLabel))
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.titleSmall)
                // 第二行只照那台状态成品的那个词（连接中 · 要更新 · 离线 …），颜色随点；没有 ⇒ 不出。地址在编辑页里。
                look?.word?.let { w ->
                    val tokens = LocalAppTokens.current
                    val ink =
                        when (look.dot) {
                            MachineDot.FAILED -> tokens.errorText
                            MachineDot.WARN -> tokens.warn
                            else -> MaterialTheme.colorScheme.onSurfaceVariant
                        }
                    Text(w, style = MaterialTheme.typography.bodySmall, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            PhIconButton(Ph.DotsThree, copyText("mobHosts.row.more", "label" to name), onClick = { showMenu = true }, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** 一台的 ⋯ 里有哪几项、照什么先后。 */
enum class HostMenuItem {
    Edit,
    Files,
    Delete,
}

/** 一台的 ⋯：编辑 · 文件 · 删除，恒列（文件属内核 files，不过插件开关）。 */
fun hostMenuItems(): List<HostMenuItem> = HostMenuItem.entries

/** 一台的 ⋯：行尾「编辑 · 文件」收进这里，删除也在这里（只删本机这条配置、撤得回 ⇒ 不弹框，删后给撤销）。项照 [hostMenuItems]。 */
@Composable
private fun HostRowMenu(
    name: String,
    items: List<HostMenuItem>,
    onEdit: () -> Unit,
    onFiles: () -> Unit,
    onDelete: () -> Unit,
    onDismiss: () -> Unit,
) {
    ActionSheet(
        title = name,
        actions =
            items.map {
                when (it) {
                    HostMenuItem.Edit -> SheetAction(Ph.PencilSimple, copyText("rsFilewinEditor.label.edit"), onClick = onEdit)
                    HostMenuItem.Files -> SheetAction(Ph.FolderSimple, copyText("mobDrawer.item.files"), onClick = onFiles)
                    HostMenuItem.Delete ->
                        SheetAction(Ph.Trash, copyText("mobHosts.delete.title"), danger = true, onClick = {
                            onDismiss()
                            onDelete()
                        })
                }
            },
        onDismiss = onDismiss,
    )
}

private enum class HostEditLoad { Loading, Loaded, NotFound }

/**
 * 主机编辑器。[hostId] 非空是编辑（载入回显，保留 id 等不可编辑字段），空是新建。
 */
@Composable
fun HostEditorScreen(
    hostId: String?,
    onDone: () -> Unit,
    // 新加的一台写进库之后调用（加完进这台上空的新对话）。null 则保存后照 onDone 退回。只对新建生效。
    onAdded: ((Host) -> Unit)? = null,
) {
    val vm = koinViewModel<HostViewModel>()
    val saveScope = rememberCoroutineScope()
    val identities by vm.identities.collectAsState()
    val allHosts by vm.hosts.collectAsState() // 跳板机候选（排除自身）

    var existing by remember { mutableStateOf<Host?>(null) }
    var label by remember { mutableStateOf("") }
    var host by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("") } // 空 ⇒ 库里那一行的缺省
    var user by remember { mutableStateOf("") }
    var authRef by remember { mutableStateOf<String?>(null) }
    val fresh = remember { hostEditStart(null) }
    var authIsPassword by remember { mutableStateOf(fresh.authIsPassword) } // 认证方式：密码 / 钥匙
    var moreOpen by remember { mutableStateOf(fresh.moreOpen) } // 「更多设置」展没展开
    var password by remember { mutableStateOf("") } // 明文密码，保存时加密
    var addressText by remember { mutableStateOf("") }
    var workingDir by remember { mutableStateOf("") }
    var autoReconnect by remember { mutableStateOf(true) }
    var group by remember { mutableStateOf("") }
    var jump by remember { mutableStateOf("") } // 经跳板机（表里另一台的名字；空 = 直连）
    // 新建直接 Loaded；编辑先 Loading，载入后转 Loaded 或 NotFound（防首帧空表，也防查无时静默新建）。
    var load by remember { mutableStateOf(if (hostId == null) HostEditLoad.Loaded else HostEditLoad.Loading) }

    // 编辑模式：载入现有主机回显全部字段。
    LaunchedEffect(hostId) {
        if (hostId != null) {
            val h = vm.getHost(hostId)
            if (h == null) {
                load = HostEditLoad.NotFound // 已被删除或 id 对不上，不落回「新建」路径
            } else {
                existing = h
                label = h.label
                host = h.host
                port = h.port?.toString().orEmpty()
                user = h.username
                authRef = h.authRef
                val start = hostEditStart(h)
                authIsPassword = start.authIsPassword
                moreOpen = start.moreOpen
                if (h.passwordEnc != null) password = vm.hostPassword(h) ?: "" // 回显解密后的密码
                addressText = h.addresses.joinToString("\n")
                workingDir = h.defaultWorkingDir ?: ""
                autoReconnect = h.autoReconnect
                group = h.groupId ?: ""
                jump = h.jump
                load = HostEditLoad.Loaded
            }
        }
    }

    if (load == HostEditLoad.Loading) {
        Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator() }
        return
    }
    if (load == HostEditLoad.NotFound) {
        Box(Modifier.fillMaxSize().padding(24.dp), Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                ErrorLine(copyText("mobHostEdit.load.missing"))
                SecondaryButton(onClick = onDone) { Text(copyText("mobKit.act.back")) }
            }
        }
        return
    }

    // 正在编的这一台（存的时候新建的那一台才换上新 id）；连同表里别的几台交核心判（判法与桌面同一处）· 展开地址。
    val blank = Host(id = "", label = "", host = "", username = "")
    val draft =
        (existing ?: blank).copy(
            label = label.ifBlank { host },
            host = host.trim(),
            port = port.toIntOrNull(),
            username = user.trim(),
            authRef = if (authIsPassword) null else authRef, // 密码认证与 authRef 互斥
            addresses = addressText.lines().map { it.trim() }.filter { it.isNotEmpty() },
            defaultWorkingDir = workingDir.trim().ifBlank { null },
            autoReconnect = autoReconnect,
            groupId = group.trim().ifBlank { null },
            jump = jump,
        )
    val others = allHosts.filter { it.id != existing?.id }
    // 正在编的那一台排最后交核心判（毛病 ＋ 那一台展开的地址）。
    val check = remember(others, draft) { machineCheck(others + draft, others.size) }

    Column(
        Modifier
            .fillMaxSize()
            // inset 垫在滚动之前：键盘弹起时缩的是可滚视口，滚动范围跟着变。这张表很长，键盘弹起后只看得见一小半。
            .settingsGroupScreenInsets()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(if (hostId == null) copyText("mobHosts.fab.aria") else copyText("mobHostEdit.page.editTitle"), style = MaterialTheme.typography.titleLarge)
        // 上面四格：地址 · 用户 · 密码 · 名称（空 ⇒ 用地址）；别的都在「更多设置」里。
        OutlinedTextField(
            host,
            { host = it },
            label = { Text(copyText("machineForm.field.host")) },
            placeholder = { Text(copyText("mobHostEdit.field.hostHint")) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(user, { user = it }, label = { Text(copyText("machineForm.field.user")) }, singleLine = true, modifier = Modifier.fillMaxWidth())
        if (authIsPassword) {
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text(copyText("mobHostEdit.auth.password")) },
                supportingText = { Text(copyText("mobHostEdit.auth.passwordHint")) },
                visualTransformation = PasswordVisualTransformation(),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        OutlinedTextField(label, { label = it }, label = { Text(copyText("machineForm.field.name")) }, singleLine = true, modifier = Modifier.fillMaxWidth())

        MoreToggle(open = moreOpen) { moreOpen = !moreOpen }
        if (moreOpen) {
            OutlinedTextField(port, { v -> port = v.filter { it.isDigit() } }, label = { Text(copyText("machineForm.field.port")) }, supportingText = { Text(copyText("addMachine.field.portHelp")) }, singleLine = true, modifier = Modifier.fillMaxWidth())

            // 多地址：每行一个 host / host:port / [IPv6]:port，连接时与主地址并发竞速，先连通者胜。
            OutlinedTextField(
                addressText,
                { addressText = it },
                label = { Text(copyText("machineForm.field.addresses")) },
                placeholder = { Text(copyText("mobHostEdit.field.addressesHint")) },
                minLines = 2,
                modifier = Modifier.fillMaxWidth(),
            )
            if (addressText.isNotBlank()) {
                Text(
                    copyText("mobHostEdit.field.extraPreview", "n" to check.shown.size, "addresses" to check.shown.joinToString(", ")),
                    style = monoSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            OutlinedTextField(
                workingDir,
                { workingDir = it },
                label = { Text(copyText("mobHostEdit.field.workDir")) },
                placeholder = { Text(copyText("mobHostEdit.field.workDirHint")) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(group, { group = it }, label = { Text(copyText("mobHostEdit.field.group")) }, singleLine = true, modifier = Modifier.fillMaxWidth())
            SwitchRow(copyText("mobHostEdit.switch.reconnect"), autoReconnect) { autoReconnect = it }

            // 认证方式：密码（上面那一格）或已有的一把钥匙，二选一。
            Text(copyText("mobHostEdit.auth.title"), style = MaterialTheme.typography.labelMedium)
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                ChoiceRow(copyText("mobHostEdit.auth.password"), authIsPassword) { authIsPassword = true }
                ChoiceRow(copyText("mobIdentity.page.title"), !authIsPassword) { authIsPassword = false }
            }
            if (!authIsPassword) {
                identities.forEach { id ->
                    ChoiceRow(id.label, authRef == id.id, Modifier.fillMaxWidth()) { authRef = id.id }
                }
            }

            ProxyJumpPicker(
                candidates = others,
                selected = jump,
                onSelect = { jump = it },
            )
        }

        // 机器表那一道没过（重名 · 端口 · `-` 打头 …）：说那一句、不许存。地址 · 用户还空着时只灰着存按钮，不先报错。
        val fault = check.fault?.takeIf { host.isNotBlank() && user.isNotBlank() }
        fault?.let { ErrorLine(it.said) }

        // 那台的 cc-monitor：装 / 更新（成品给了才摆；只对已保存的主机给：要它的连接）。
        existing?.let { BackendRow(it.id) }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SecondaryButton(onClick = onDone) { Text(copyText("kit.dialog.cancel")) }
            Button(
                onClick = {
                    val chosen = if (existing == null) draft.copy(id = "host-" + UUID.randomUUID()) else draft
                    // 密码模式加密进 passwordEnc；钥匙模式清空 passwordEnc（encryptPassword(_, null) 统一处理）。
                    val saving = vm.saveHost(vm.encryptPassword(chosen, if (authIsPassword) password else null))
                    val added = onAdded?.takeIf { existing == null }
                    if (added == null) onDone() else saveScope.launch { saving.join().also { added(chosen) } }
                },
                // 密码模式必须填密码；钥匙模式只走基本校验；机器表那一道没过不许存。
                enabled = host.isNotBlank() && user.isNotBlank() && (!authIsPassword || password.isNotBlank()) && fault == null,
            ) { Text(copyText("rsFilewinShell.editor.save")) }
        }
    }
}

/** 编辑页起手那两样：认证缺省是不是密码 · 「更多设置」展不展开。 */
internal data class HostEditStart(
    val authIsPassword: Boolean,
    val moreOpen: Boolean,
)

/**
 * 编辑页起手（[host] 为空 ⇒ 新建：密码登录、收着）。编辑一台：照它实际登的那一种（[login]）；
 * 更多设置里有不是缺省值的格 ⇒ 展开，免得那一格的值藏在折叠里。
 */
internal fun hostEditStart(host: Host?): HostEditStart {
    if (host == null) return HostEditStart(authIsPassword = true, moreOpen = false)
    val password = host.login() == HostLogin.Password
    val fresh = Host(id = "", label = "", host = "", username = "")
    val more =
        host.port != null ||
            host.addresses.isNotEmpty() ||
            host.defaultWorkingDir != null ||
            host.groupId != null ||
            host.jump != fresh.jump ||
            host.autoReconnect != fresh.autoReconnect ||
            !password
    return HostEditStart(authIsPassword = password, moreOpen = more)
}

/** 「更多设置」那一行：整行可点，▸ / ▾ 跟着展没展开。 */
@Composable
private fun MoreToggle(
    open: Boolean,
    onToggle: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = Touch.rowSingle).clickable(role = Role.Button, onClick = onToggle),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        PhIcon(if (open) Ph.CaretDown else Ph.CaretRight, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(copyText("mobHostEdit.more.title"), style = MaterialTheme.typography.labelLarge)
    }
}

/** 选一台已存主机作跳板机（ssh -J；存的是它的名字，名字是核心算的），或「无（直连）」。 */
@Composable
private fun ProxyJumpPicker(
    candidates: List<Host>,
    selected: String,
    onSelect: (String) -> Unit,
) {
    val names = remember(candidates) { machineNames(candidates) }
    Text(copyText("machineForm.field.jump"), style = MaterialTheme.typography.labelMedium)
    ChoiceRow(copyText("hostKey.compare.none"), selected.isEmpty(), Modifier.fillMaxWidth()) { onSelect("") }
    candidates.zip(names).forEach { (j, name) ->
        ChoiceRow("$name (${j.host})", selected == name, Modifier.fillMaxWidth()) { onSelect(name) }
    }
}

/** 单选里的一项：整行（圆圈 ＋ 字）都能点，按单选的角色报给无障碍；圆圈只画状态，不自己接点击。 */
@Composable
private fun ChoiceRow(
    label: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    onSelect: () -> Unit,
) {
    Row(
        modifier.selectable(selected = selected, role = Role.RadioButton, onClick = onSelect),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected = selected, onClick = null)
        Text(label, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun SwitchRow(
    label: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().clickable { onChange(!checked) },
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f).padding(end = 8.dp))
        // 开关开 ＝ `--accent`（不是主按钮那个 `--accent-strong`）。
        Switch(checked = checked, onCheckedChange = onChange, colors = SwitchDefaults.colors(checkedTrackColor = LocalAppTokens.current.accent))
    }
}

/** 测试标签（冒烟按它点）。 */
object HostEditTags {
    const val DEPLOY = "host-edit-deploy"
}

/** 怎么连过去的那一句（核心写好的 `route` 原样：经跳板 · 经代理）；直连不经代理 · 还没有那一行 ⇒ `null`，不画。 */
internal fun routeLine(link: LinkLine?): String? = link?.machine?.route

/** 主机设置里那一行：标题 ＋ 一颗按钮（成品给的那一颗：安装 / 更新；没给 ⇒ 不摆）＋ 过程与结局（核心写好的话）。 */
@Composable
private fun BackendRow(hostId: String) {
    val backends = koinInject<HostBackends>()
    val feed = remember(hostId) { backends.of(hostId) }
    val link by feed.state.collectAsState()
    val deploying by feed.deploying.collectAsState()
    val deploy = rememberDeployPress(hostId)
    val conn = deploy.held
    val fix = link.deployFix()
    // 忙不忙 · 带不带进度照成品条那一格（`strip`：正在连 · 装 · 更新 ⇒ 忙，装 / 更新那一段带进度），不照态另挑。
    val busy = barOf(link)?.takeIf { it.tone == Tone.BUSY }?.let { Busy(it.text, it.progress) }
    Text(copyText("needs.windowTitle.base"), style = MaterialTheme.typography.labelMedium)
    deployLabel(fix)?.let { label ->
        SecondaryButton(
            onClick = deploy.press,
            enabled = busy == null && conn != HostLink.Connecting,
            modifier = Modifier.testTag(HostEditTags.DEPLOY),
        ) { Text(label) }
    }
    (conn as? HostLink.Failed)?.let {
        Text(it.problem.text, color = MaterialTheme.colorScheme.error)
        CopyDetailButton(it.problem.text, it.problem.detail)
    }
    routeLine(link)?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = LocalAppTokens.current.textFaint) }
    busy?.let { return BusyLine(it) }
    (deploying as? Deploying.Done)?.let { Text(it.text, style = monoSmall, color = LocalAppTokens.current.textFaint) }
    // 给了［安装］/［更新］⇒ 成品那一句（没有后端 · 要更新 · 上次没做成为什么）与复制详情，语气照成品机器条那一行。
    val m = link?.machine?.takeIf { fix != null && it.said.isNotEmpty() } ?: return
    val tokens = LocalAppTokens.current
    val color =
        when (m.strip?.tone) {
            Tone.FAIL -> tokens.errorText
            Tone.WARN -> tokens.warn
            else -> tokens.textFaint
        }
    Column {
        Text(m.said, color = color)
        CopyDetailButton(m.said, m.detail)
    }
}
