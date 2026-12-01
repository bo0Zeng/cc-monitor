# 帧形一览

由 `devsched-wire` 的类型生成，请勿手动修改；修改帧之后，带 `DEVSCHED_WIRE_BLESS=1` 重新运行 devsched-wire 的 frames_md 测试以重新生成。

协议指纹：`df19a0fb2e969317`

一条连接（标准输入 / 输出）上每行一个 JSON 对象，`t` 是帧名。类型中的 `T|null` 表示可省略的字段。

## hello

节点 → 调度端。连接建立后发送的第一帧；`proto` 与调度端的指纹不同时，调度端不分派作业。

| 键 | 类型 | 说明 |
|---|---|---|
| `heartbeat_timeout_s` | int | 心跳时限，秒 |
| `proto` | str | 协议指纹（本文件开头所列） |
| `root` | str | 节点的根目录（`--root`） |
| `root_id` | str | 根目录的属主标识（`<根>/state/root-id`）：与调度端上次记录的不同，表示该主机的根目录已更换（被清理或重启后丢失），调度端作废该主机的记录 |
| `version` | str | 节点版本 |

## facts

节点 → 调度端。资源事实：hello 之后发送一次，此后每收到一次 beat 回复一次；无法获取的字段为 null。

| 键 | 类型 | 说明 |
|---|---|---|
| `affinity` | null\|str | 本进程的 CPU 亲和集合（`0-63,96` 格式）；无法读取时为 null |
| `cgroup` | null\|str | 节点所在的 cgroup 路径（`/proc/self/cgroup` 中 `0::` 之后的部分）；无法读取时为 null |
| `cgroups` | array | 从节点所在层级向上到根的各级 cgroup 的限额与用量（每级一项） |
| `cgroups[]` | object | 每一项 |
| `cgroups[].cpu_max` | str | 该级 `cpu.max` 的原始内容；无此文件时为 null |
| `cgroups[].memory_current` | int | 该级 `memory.current`，字节；无此文件时为 null |
| `cgroups[].memory_high` | str | 该级 `memory.high` 的原始内容；无此文件时为 null |
| `cgroups[].memory_max` | str | 该级 `memory.max` 的原始内容；无此文件时为 null |
| `cgroups[].path` | str | 该级 cgroup 的路径（从节点所在层级向上到根） |
| `cpus` | int\|null | 可用核数（本进程的亲和集合与 cgroup 配额） |
| `cpus_online` | int\|null | 整机在线的核数；无法读取时为 null |
| `disk` | int\|null | 根目录所在磁盘的剩余空间，MiB；该文件系统设有用户配额且可读取时，与配额剩余取较小值 |
| `disk_quota` | int\|null | 根目录所在文件系统上本账号的配额剩余，MiB（`disk` 已与它取较小值）；无配额或无法读取时为 null |
| `io` | float\|null | io 压力 some avg60（`/proc/pressure/io`），百分数 |
| `jobs` | int | 该主机当前运行中的作业数 |
| `mem` | int\|null | 可用内存，MiB |
| `mem_total` | int\|null | 内存总量，MiB（`MemTotal` 与 cgroup `memory.max` 取较小值） |
| `nproc` | int\|null | RLIMIT_NPROC |
| `ours` | int\|null | 节点名下（含节点自身）的线程数 |
| `projects` | array | 各项目的占用 |
| `projects[]` | object | 每一项 |
| `projects[].disk_used` | int\|null | `<根>/projects/<项目>` 的占用，MiB；尚未测量时为 null |
| `projects[].name` | str | 项目名 |
| `projects[].ramdisk_used` | int\|null | 该项目在各内存盘目录中的占用，MiB；尚未测量时为 null |
| `psi` | float\|null | 内存压力 some avg10，百分数 |
| `ramdisk_max` | int\|null | 各内存盘目录生效上限之和，MiB（每个目录取主机表上限与「配额 − 本账号在该处的其他占用」中的较小值）；没有任何目录的上限已知时为 null |
| `ramdisk_used` | int\|null | devsched 在内存盘中的占用，MiB；节点本次启动后尚未测量时为 null |
| `root_used` | int\|null | 根目录合计占用，MiB；尚未测量时为 null |
| `threads` | int\|null | 本账号当前的线程数 |
| `tmp` | int\|null | /tmp 剩余空间，MiB |
| `usage_s` | int\|null | 根目录与各项目的占用是多少秒前测量的；尚未测量时为 null |

## job

调度端 → 节点。分派作业：节点在 `<根>/projects/<project>/<tree>/<rel>` 中启动 `argv`，环境为 `env` 加上节点设置的 TMPDIR、HOME、PATH（`path` 在前）、服务的套接字变量与 DEVSCHED_JOB（本次作业的标识）。

| 键 | 类型 | 说明 |
|---|---|---|
| `argv` | array | 命令数组 |
| `argv[]` | str | 每一项 |
| `env` | map<str,str> | 传给作业的环境变量（名 → 值，空值也会设置） |
| `job` | int | 作业编号（同一连接内唯一） |
| `nice` | int\|null | nice 值 |
| `path` | array | 排在 PATH 最前面的若干路径（该主机上的绝对路径），其后接 env 中的 PATH，未提供时接节点自身的 PATH |
| `path[]` | str | 每一项 |
| `project` | str | 项目名 |
| `ramdisk` | null\|object | 构建产物目录放在内存盘中；null 表示仍放在树中 |
| `ramdisk.builds` | array | 相对 `<根>/projects/<project>/` 的构建产物目录：启动作业前替换为指向 `<dir>/<project>/<相同相对路径>` 的链接 |
| `ramdisk.builds[]` | str | 每一项 |
| `ramdisk.dir` | str | 该主机的内存盘目录（绝对路径） |
| `ramdisk.max` | int | devsched 在其中的合计上限，MiB（节点再与用户配额取较小值）：超出时先从最久未使用的一份开始删除，直到低于上限；无法删除（其余均在使用中）时，本次作业改用磁盘，并先在标准错误输出一行途中说明 |
| `rel` | str | 树中的相对目录（为空表示树根） |
| `sandbox` | null\|object | 本次作业在沙箱中启动；null 表示直接启动。`tree` 为空的环境作业（核对、补装、删除）也会携带，`rw` 为空；预热作业不携带 |
| `sandbox.prog` | str | 启动沙箱的程序名（主机表 `sandbox=` 的值）：节点在作业的 PATH 中查找，找不到时拒绝本次作业，停止原因为 spawn；环境作业找不到时直接启动（核对正是为了安装它） |
| `sandbox.rw` | array | 可写路径，相对 `<根>/projects/<project>/`（树与树外的构建产物目录）；另外本次作业的临时目录、`<根>/cache`、内存盘中该项目的目录也可写，环境作业另有 `<根>/env` 与 `<根>/projects/<project>`；其余路径只读，家目录被遮蔽 |
| `sandbox.rw[]` | str | 每一项 |
| `services` | array | 本次作业需要的常驻服务：按 key 去重，未运行时启动一份（仅主节点），节点退出时才停止；因内存或内存压力条件停止作业时一并停止 |
| `services[]` | object | 每一项 |
| `services[].cmd` | str | 传给 `sh -c` 的命令字符串 |
| `services[].env` | map<str,str> | 服务的环境变量（另有 HOME 与 PATH） |
| `services[].key` | str | 去重键 |
| `services[].path` | array | 服务 PATH 最前面的若干路径 |
| `services[].path[]` | str | 每一项 |
| `services[].sock` | null\|str | 设置后，节点分配一个节点专用的 Unix 套接字路径，经此变量传给服务及使用该服务的作业（不开放 TCP 端口） |
| `tree` | str | 树名；为空时在 `<根>/env` 中启动（环境核对与补装），忽略 project 与 rel |

## out

节点 → 调度端。作业的一段输出（非 UTF-8 的字节以替换字符写出）。

| 键 | 类型 | 说明 |
|---|---|---|
| `data` | str | 该段输出 |
| `job` | int | 作业编号 |
| `stream` | str：stderr · stdout | 输出流 |

## exit

节点 → 调度端。作业结束：仅当 `stop` = done 时，`code` 是命令自身的退出码。

| 键 | 类型 | 说明 |
|---|---|---|
| `breach` | null\|str：disk · idle · io · lost · mem · procs · psi · threads | 节点因 `--on` 中哪一种条件停止（与写法中的种类名完全一致）；不是因条件停止时为 null |
| `code` | int\|null | 退出码；被信号终止时折算为 128 ＋ 信号值；stop ≠ done 时为 null |
| `cpu_ms` | int\|null | 实测：本次作业整个进程组消耗的 CPU 毫秒数（垫片收集其下全部进程的 rusage）；未能运行时为 null |
| `job` | int | 作业编号 |
| `mem_mib` | int\|null | 实测：监控时（每 2 秒一次）测得的本次作业整个进程组常驻内存最大值，MiB；未测得时为 null |
| `stop` | str：breach · done · heartbeat · spawn · stopped · threads · tmp_path | 停止原因：done 正常结束；stopped 被停止；breach 触发资源条件（内存、内存压力、磁盘、io）；threads 触发线程或进程数条件，或作业无法创建子进程；spawn 无法启动进程；heartbeat 心跳中断；tmp_path 临时目录路径过长 |
| `threads` | int\|null | 实测：监控时（每 2 秒一次）测得的本次作业整个进程组线程数最大值；未测得时为 null |

## stop

调度端 → 节点。停止作业：整个进程组一并停止，回复 exit（stop = stopped）。

| 键 | 类型 | 说明 |
|---|---|---|
| `job` | int | 作业编号 |

## beat

调度端 → 节点。心跳，调度端每 5 秒发送一次；节点超过 hello 中报告的时限仍未收到时，停止该连接上的作业。

无其他键。

## cancel

调度端 → 节点。取消该连接上的全部作业（调用方已退出或调度进程收到信号）：节点按停止作业的方式整组停止，各回复 exit（stop = stopped）；此后该连接断开或心跳超时均不视为断线（不记录 `state/lost`）。

无其他键。

## clean

调度端 → 节点。删除 `<根>/projects/<project>/<tree>` 及该树的构建产物目录。

| 键 | 类型 | 说明 |
|---|---|---|
| `project` | str | 项目名 |
| `tree` | str | 树名 |

## clean_cache

调度端 → 节点。删除 `<根>/cache/<name>`（单项缓存）；有作业或服务的变量指向它或其子路径时不删除，回复 error。

| 键 | 类型 | 说明 |
|---|---|---|
| `name` | str | 缓存项名（单段目录名） |

## fetch

调度端 → 节点。让节点把 `archives` 下载到 `<根>/env/<dir>/`：下载、校验 sha256、按 strip 解包，`.conda` 将占位前缀替换为该目录（不启动外部程序）；开始前清空该目录，任一步失败即删除该目录；完成后回复 fetched。`feed` 为 true 时，字节由调度端随后经 feed 帧发送，节点不自行下载。

| 键 | 类型 | 说明 |
|---|---|---|
| `archives` | array | 若干归档包，按顺序解包到同一个目录 |
| `archives[]` | object | 每一项 |
| `archives[].sha256` | str | 64 位小写十六进制 |
| `archives[].strip` | int | 解包时去掉的前导目录层数 |
| `archives[].url` | str | https://、http:// 或 file://；按后缀决定解包方式（支持的种类见 devsched-fetch 的 kind） |
| `dir` | str | 环境项的目录名（单段目录名） |
| `feed` | bool | true 表示字节由调度端经 feed 帧发送（该主机无法自行下载时），false 表示节点自行下载 |
| `id` | int | 请求编号（同一连接内唯一），fetched 以它回复 |

## feed

调度端 → 节点。为 `feed` 模式的 fetch 发送一段字节，按 `archives` 的顺序逐个归档包发送；节点收到后写入该归档包的临时文件，发送完毕后按与自行下载相同的流程校验并解包；连接断开时该归档包未传输完成，回复 fetched 并附原因。

| 键 | 类型 | 说明 |
|---|---|---|
| `data` | str | 该段原始字节的 base64（最多 `FEED_CHUNK` 字节） |
| `end` | null\|str | null 表示该归档包还有后续；"" 表示该归档包已发送完毕；其他值为调度端发送失败的完整原因，之后不再发送 |
| `id` | int | 所属 fetch 的编号 |

## fetched

节点 → 调度端。回复 fetch：`error` 为 null 表示已下载并解包；否则为完整的原因说明（哪一个归档包、哪一步、原因）。

| 键 | 类型 | 说明 |
|---|---|---|
| `error` | null\|str | null 表示成功；否则为完整的原因说明 |
| `id` | int | 所回复的 fetch 的编号 |

## error

双向。无法以响应帧表达的错误；能确定所属作业时带 `job`。

| 键 | 类型 | 说明 |
|---|---|---|
| `job` | int\|null | 作业编号；无法确定时为 null |
| `msg` | str | 说明 |
