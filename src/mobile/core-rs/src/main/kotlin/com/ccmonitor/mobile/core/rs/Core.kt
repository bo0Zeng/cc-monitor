package com.ccmonitor.mobile.core.rs

/**
 * 手机嵌的 Rust 核心（`libmobcore.so`）在 Kotlin 这一侧的唯一入口：手写 JNI、窄口、走消息。
 *
 * 一条**链路**就是拨号核心的那一条：[open] 交一份拨号请求（JSON，同后端 `link-open` 组好的那一形），之后上行字节经 [send]，
 * 下行字节（先是阶段行 ＋ 一行 ack，再按用法）经 [Sink.data] 回来，收工时回一个 `null`。改 PTY 窗口经 [resize]，收掉经 [close]。
 * 钥匙交进来回一个编号（[putPassword] · [putPem] · [putKeystore]，同样的一把只存一份），拨号请求的 `key_path` 写那个编号；
 * 每交一次 ＝ 握一份，[holdKey] 多握 / 放掉一份，最后一份放掉核心就删了它。
 *
 * 一台的**常驻流**（重连 · 握手 · 版本门 · 在看名单 · 一问一答，桌面同一份 `resident-client`）整条在核心里：[residentOpen] 看一台，
 * [residentSsh] 交 SSH 那层此刻的拨号请求，[residentCall] 问一句，[residentWatch] 报在看哪条，[residentKick] 叫它马上再接，[residentClose] 不看了；
 * 它交的事经 [Sink.resident] 回来（`state` · `empty` · `frame` · `unread` · `watch_from` · `ssh` · `reply` · `moved` · `deploy` · `batch` · `batch_keep` · `batch_local` · `busy`）。给一台装 / 更新后端经 [deploy]。
 * 分块传的循环也在核心里：拉进内存经 [transferRead]（字节走 [RawStreams.reserve] 占的那条流），走到哪经 `moved`、结局经 `reply` 回；上传那一组与下到本机那一组整组在核心里（[batchStart]）。
 *
 * 写字（[copyTextFlat] · [shortDuration]，取文口 `copyText` 与 `DurationFormat` 转调）· 送进终端的字节（[keyBytes]，`TermKeys` 转调）·
 * 几台并一份的那几样（[chatsColumn] · [groupsMerge]，core-claude 那几个读口经 `ResidentCore` 交进来）· 逐台问一圈再合的那两样（[needsAll] · [searchAll]）也在这里：
 * 认识这份 .so 的 Kotlin 只有这一个对象。第一次碰到时才加载；JVM 单测加载同一个 crate 的宿主编译（根 `build.gradle.kts` 指好 `java.library.path`）。
 */
object Core {
    init {
        System.loadLibrary("mobcore")
    }

    /** 核心回调 Kotlin 的三个口（在核心的工作线程上调；不许阻塞太久，不许抛）。 */
    interface Sink {
        /** 一条链路的下行字节；`null` ⇒ 这条链路收工了。 */
        fun data(
            handle: Long,
            bytes: ByteArray?,
        )

        /** 用 Keystore 里 [alias] 那把 P-256 对 [data] 签名，回 DER；签不了 ⇒ `null`。 */
        fun sign(
            alias: String,
            data: ByteArray,
        ): ByteArray?

        /** 一台常驻流交的事：[kind] 是 `state` · `frame` · `unread` · `watch_from` · `reply` · `moved`，[body] 是那一段文本（JSON 或原样一帧）。 */
        fun resident(
            handle: Long,
            kind: String,
            body: String,
        )

        /** 一条原样字节流（[streamOpen]）交来一段字节；回 Kotlin 这头还在不在。照编号交给 [RawStreams]；只许入队、不许阻塞。 */
        fun streamBytes(
            handle: Long,
            bytes: ByteArray,
        ): Boolean = RawStreams.bytes(handle, bytes)

        /** 那条流的核心那一侧给了额度（Kotlin 还能往那边写多少，累加）。 */
        fun streamCredit(
            handle: Long,
            more: Long,
        ): Boolean = RawStreams.credit(handle, more)

        /** 那条流结束了，恰好一次：[said] 为空 ＝ 好好关了，否则是核心写好的那一句。 */
        fun streamEnd(
            handle: Long,
            said: String?,
        ): Boolean = RawStreams.end(handle, said)
    }

    /**
     * 记下 [sink]、装上手机那一套（只认第一次）：主机钥匙那份库（OpenSSH known_hosts）在 [knownHosts]（App 私有目录），
     * 会话列表副本在 [lists] 那个目录（App 缓存目录，一台一份文件）。
     */
    external fun init(
        sink: Sink,
        knownHosts: String,
        lists: String,
    )

    /**
     * 这台（[host] 是机器 id）手上那一份会话列表（`history-list` 不带筛选那一问，核心照那台的答换好、存着的那一份），
     * 摊成整份那一答（`SyncPatch` JSON，`whole`，记号是下次带着问的那个）；没问过 ⇒ 空串。
     */
    external fun listingHeld(host: String): String

    /** 那台那一问的回包（`data` 的 JSON）交核心换上、存盘 ⇒ 换好的整份（同 [listingHeld] 那一形）；读不动 ⇒ 空串，手上那一份不动。 */
    external fun listingKeep(
        host: String,
        reply: String,
    ): String

    /** 删了一台：它的会话列表副本一并丢掉。 */
    external fun listingForget(host: String)

    /** 忘掉这台的主机钥匙（「钥匙变了」页上点了才调）；写不成 ⇒ `false`。 */
    external fun forgetHost(
        host: String,
        port: Int,
    ): Boolean

    /** 握一份密码，回它的编号；读不动 ⇒ `null`。 */
    external fun putPassword(password: String): String?

    /** 握一份私钥 PEM（[passphrase] 是它的口令），回编号；读不动 ⇒ `null`。 */
    external fun putPem(
        pem: ByteArray,
        passphrase: String?,
    ): String?

    /** 握一份 Keystore 钥匙（[point] = P-256 公钥的未压缩点 `04 ‖ X ‖ Y`），回编号；认不出那个点 ⇒ `null`。 */
    external fun putKeystore(
        alias: String,
        point: ByteArray,
    ): String?

    /** 编号 [id] 那把钥匙多握一份（[holding]）/ 放掉一份；编号不在 ⇒ `false`。 */
    external fun holdKey(
        id: String,
        holding: Boolean,
    ): Boolean

    /** 一段私钥 PEM（不带口令）⇒ 它的公钥：JSON `SshPublicKey`（那一行 · 算法名 · 指纹，指纹是拨号核心写的）；认不出 ⇒ `null`。 */
    external fun publicKeyOf(
        pem: ByteArray,
        comment: String,
    ): String?

    /** Keystore 那把（[point] = P-256 公钥的未压缩点 `04 ‖ X ‖ Y`）⇒ 它的公钥：同 [publicKeyOf] 那一形；点坏了 ⇒ `null`。 */
    external fun publicKeyOfPoint(
        point: ByteArray,
        comment: String,
    ): String?

    /** 钥匙屏一行的第二行：照那把公钥（OpenSSH 一行）写好的「算法 · SHA256:前4…后2」；读不出 ⇒ 「公钥无法读取」那一句。 */
    external fun keyLine(publicKeyOpenSsh: String): String

    /** 现生成一把软件 Ed25519：JSON `KeyPair`（私钥 openssh-key-v1 无口令 · 公钥同 [publicKeyOf] 那一形）；生成不了 ⇒ `null`。 */
    external fun generateEd25519(comment: String): String?

    /** 一段 `~/.ssh/config` 文本 ⇒ 可导入主机的 JSON 数组（`alias` · `host_name` · `port` · `user` · `identity_file`）。 */
    external fun parseSshConfig(text: String): String

    /**
     * 这一端的机器表（[table]：一台一个拨号核心的 `Host`，JSON 数组）里叫 [name] 的那一台 ⇒ 组拨号的结局（`DialPlan`）：
     * 跳板一路照表找（多跳）；成环 · 找不到 · 那一台不成立 ⇒ 拒那一句，不回落直连。每一跳的 `key_path` 是那一行交进来的原值。
     */
    external fun dialPlan(
        table: String,
        name: String,
    ): String

    /** 机器表 ⇒ 一台一行（`MachineRow`：拨号核心算的名字 ＋ 那一台原样）；读不懂 ⇒ 空串。 */
    external fun machines(table: String): String

    /** 编辑页那张表（连正在编的那一台，第 [at] 行）⇒ 判得怎样 ＋ 那一台展开的拨号地址（`MachineCheck`；判法与桌面同一处）。 */
    external fun machineCheck(
        table: String,
        at: Int,
    ): String

    /** 文件页选中这几项（`files-ls` 的原行，JSON 数组）· 此刻那一台（[residentOpen] 的编号）⇒ `{bar, more, tap}`。 */
    external fun pickMenu(
        handle: Long,
        rows: String,
    ): String

    /** 改权限那一框 `{names, modes}`（逐项读回来的权限位，读不到 ⇒ `null`）⇒ `ChmodAsk {title, line, prefill}`；读不动 ⇒ 空串。 */
    external fun chmodAsk(want: String): String

    /**
     * 几台搜内容问一圈、合成一份：`{q, hosts: [{handle, origin}], withinMs}`（[residentOpen] 的编号 · hostId）⇒ `Merged`（本机后端扇出完调的同一份合并）；
     * 等各台都有结局才回（不在主线程上调）；读不动 ⇒ 空串。
     */
    external fun searchAll(data: String): String

    /** 会话屏勾上的那几台并成一列：`ChatsColumnAsk` ⇒ `ChatsColumn`（JSON，`face_core::column`）；读不动 ⇒ 空串。 */
    external fun chatsColumn(ask: String): String

    // 待发（`face_core::outbox` 那一份，桌面同一份）：每一口一行 JSON 进、一行 JSON 出（形状是生成的 `Outbox*`），读不动 ⇒ 空串。

    /** 投一句的回包 `OutboxPutReply` ⇒ 那一问的结局 `OutboxPutTry`（`cut` ⇒ 读那台名单去，再交 [outboxSettle]）。 */
    external fun outboxPutTry(reply: String): String

    /** 交一次的结局落到那一句上：`OutboxSettleAsk` ⇒ `OutboxSettle`。 */
    external fun outboxSettle(ask: String): String

    /** 那台接上，逐句重交 · 接着问撤 · 不动：`OutboxDueAsk` ⇒ `OutboxDues`。 */
    external fun outboxDue(ask: String): String

    /** 撤一句问不问那台：`OutboxItem` ⇒ `OutboxWithdraw`。 */
    external fun outboxWithdrawPlan(item: String): String

    /** 撤那一问的答复 ⇒ 结局：`OutboxWithdrawAsk` ⇒ `OutboxWithdrawEnd`。 */
    external fun outboxWithdrawEnd(ask: String): String

    /** 输入框上方那一排：`OutboxRowsAsk` ⇒ `OutboxRows`。 */
    external fun outboxRows(ask: String): String

    /** 编辑框［回退并发送］灰不灰：`OutboxEditsAsk` ⇒ `OutboxEdits`。 */
    external fun outboxEdits(ask: String): String

    /** 几台的组合成一份：`{answered: [{origin, reply}]}` ⇒ `GroupsRead`（JSON，`face_core::groups::merge`）；读不动 ⇒ 空串。 */
    external fun groupsMerge(data: String): String

    /**
     * 几台的需手动问一圈、合成一份：`{hosts: [{handle, origin}], withinMs}` ⇒ `NeedsMerged`（JSON，`face_core::needs::merge_needs`）；
     * 等各台都有结局才回（不在主线程上调）；读不动 ⇒ 空串。
     */
    external fun needsAll(data: String): String

    /** 取文（`copy-core::copy_text`，表编译期内嵌）：[args] 按「名 · 值 · 名 · 值 …」平铺；表里没有的键写成〔键〕。 */
    external fun copyTextFlat(
        key: String,
        args: Array<String>,
    ): String

    /** 毫秒 ⇒ 短时长（`copy-core::short_duration`）；负数按 0。 */
    external fun shortDuration(ms: Long): String

    /** 会走的钟此刻的字（`copy-core::clock`）：[text] 里头一个 `{dur}` 填（[to] 或 [now]）− [from] 的短时长；起点比终点还晚 ⇒ 按 0。 */
    external fun clock(
        text: String,
        from: Long,
        to: Long?,
        now: Long,
    ): String

    /** ［复制详情］放进剪贴板的那一段（`copy-core::detail::one`：那一句 ＋ 换行 ＋ 详情）；详情缺 · 空 · 只有空白 ⇒ null（那颗不画）。 */
    external fun detailBody(
        said: String,
        detail: String?,
    ): String?

    /** 几下（`TermKeys` 的记号）⇒ 送进终端的字节，一下接一下拼起来；有一个记号读不出 ⇒ null。 */
    external fun keyBytes(tokens: Array<String>): ByteArray?

    /**
     * 聊天输入框上方那一排附件（那一圈在核心里，`attach.rs`）：[op] 是 `AttachDo` 那一行 ⇒ `AttachDone` 那一行；
     * 那一排每变一次经 `Sink.resident(handle, "attach", AttachShown)` 交回。读不动 ⇒ 空串。
     */
    external fun attach(
        handle: Long,
        op: String,
    ): String

    /** 开一条链路，回编号；请求读不动 ⇒ 0。 */
    external fun open(request: String): Long

    external fun send(
        handle: Long,
        bytes: ByteArray,
    ): Boolean

    external fun resize(
        handle: Long,
        cols: Int,
        rows: Int,
    )

    external fun close(handle: Long)

    /**
     * 开一条原样字节流（经 [RawStreams.open] 用）：[request] 同 [open]，[machine] 是那台的名字（结束那一句里点名），
     * [credit] 是一开始给核心的额度。回编号；请求读不动 ⇒ 0。之后开成 ＝ 头一回 [Sink.streamCredit]，没开成 ⇒ 一次 [Sink.streamEnd]。
     */
    external fun streamOpen(
        machine: String,
        request: String,
        credit: Long,
    ): Long

    /**
     * 看一块远端屏（经 [RawStreams.screen] 用）：[handle] 是那台的常驻编号（[residentOpen]），核心照它此刻的拨号请求开画面那一形、
     * 跑那台的 `--screen-attach`。回编号；屏名读不动 ⇒ 0。那头说了第一句才算开成（头一回 [Sink.streamCredit]）；
     * 之前就关了 ⇒ 一次 [Sink.streamEnd]，句子是「那台为什么没接上」那一句。
     */
    external fun screenView(
        handle: Long,
        screen: String,
        hold: Boolean,
    ): Long

    /** 往那条流写一段（不超过手上的额度；超了两头都按坏了关）。 */
    external fun streamBytes(
        handle: Long,
        bytes: ByteArray,
    )

    /** 读走了 [more] 字节：还给核心那么多额度。 */
    external fun streamCredit(
        handle: Long,
        more: Long,
    )

    /** 关那条流：[ok] ⇒ 好好关，否则 ⇒ 撤了。 */
    external fun streamShut(
        handle: Long,
        ok: Boolean,
    )

    /** 看一台：[machine] 是它在屏上的名字（句子里称呼它）· [mine] 手上这一版的身份（版本门的对照物）· [tz] 看的这一台的时区。回编号。 */
    external fun residentOpen(
        machine: String,
        mine: String?,
        tz: String,
    ): Long

    /** SSH 那层此刻的连接（拨号请求 JSON，同 [open] 那一形，不带用法）；`null` ⇒ 没通。请求读不动 ⇒ `false`。 */
    external fun residentSsh(
        handle: Long,
        request: String?,
    ): Boolean

    /** 问一句（流没通就先等它接上，等的那一段也算在 [withinMs] 里）；回问答编号，结局经 [Sink.resident] 的 `reply` 回来。这台不在 ⇒ 0。 */
    external fun residentCall(
        handle: Long,
        cmd: String,
        args: String,
        withinMs: Long,
    ): Long

    /** 多一处（[holding]）/ 少一处在看 [sid] 这条会话。 */
    external fun residentWatch(
        handle: Long,
        sid: String,
        holding: Boolean,
    )

    /** [sid] 那条会话的主线外清单冷读完了：读到记录 [path] 的第 [at] 条、摘要 [sum]（最后一页那一格）。核心记下、重报名单。 */
    external fun residentBranchRead(
        handle: Long,
        sid: String,
        path: String,
        at: Long,
        sum: String,
    )

    /** [retry] ⇒ ［重试］：断开这一条、马上整份重来；否则（回前台 · 网络变了）断着才马上再接。 */
    external fun residentKick(
        handle: Long,
        retry: Boolean,
    )

    /** 重启那台的常驻（停掉再整份重接）；结局经 `Sink.resident(…, "restart", …)` 交回。那台不在 ⇒ `false`。 */
    external fun residentRestart(handle: Long): Boolean

    external fun residentClose(handle: Long)

    /**
     * 拉进内存那一半：那台的 [path]（线上 `WirePath` 的 JSON）逐块读回、过 [cap]（门给的上限）就停。读回的原样字节写进
     * [stream] 那一条流（[streamReserve] 占的号；头一回额度是核心那一侧的一段，Kotlin 不另给数），读完好好关。回问答编号：
     * 每块之后一行 `moved`，结局 `reply`：成了 ⇒ `data {bytes, undecodable}`。这台不在 ⇒ 0（那一条流自己关）。
     */
    external fun transferRead(
        handle: Long,
        path: String,
        cap: Long,
        withinMs: Long,
        stream: Long,
    ): Long

    /** 占一条原样字节流的编号（还没挂上；登记好再交给 [transferRead]）。 */
    external fun streamReserve(): Long

    /** 撤问答编号 [id] 那一趟（［停］）：在问的那一块当场丢下，本机那一份不再写；之后不回结局。 */
    external fun transferStop(id: Long)

    /**
     * 起一组一条命令（[want]：删 · 改权限 · 复制到 · 重试 · 撤销，JSON；入参由核心拼；`{kept}` ⇒ 接回落盘的那一组）。回编号，
     * 走到哪 · 同名那一问 · 结局经 [Sink.resident] 的 `batch` 那一种回来（字是核心写好的），落盘那一份经 `batch_keep`。这台不在 · 读不动 ⇒ 0。
     */
    external fun batchStart(
        handle: Long,
        want: String,
    ): Long

    /** 同名那一问的答（`{all}` · `{each}`；`null` ⇒ 取消）。没人在等 ⇒ `false`。 */
    external fun batchAnswer(
        id: Long,
        answer: String?,
    ): Boolean

    /** 撤那一组（同一张票发 `files-batch-stop`）。 */
    external fun batchStop(id: Long): Boolean

    /**
     * 给那台装 / 更新后端（判定与做法是桌面后端同一份 `deploy`）：[slots] = 包里那几格解到的文件
     * （JSON `[{os, arch, id, path}]`）。走到哪 · 结局 · 失败经 [Sink.resident] 的 `deploy` 那一种回来（话是核心写好的）。
     * 那台不在 · 正在装 ⇒ `false`。
     */
    external fun deploy(
        handle: Long,
        slots: String,
    ): Boolean
}
