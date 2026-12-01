# cc-monitor 手机端（Android）

Claude Code 的手机前端：长得像 Claude app 的聊天，背后是用户自己服务器上的 Claude Code。不做云同步。

它是 cc-monitor 的一个**输出适配层**（出口）：判定与写字都在后端核心，手机端只挑格、排版、装运（见 [`../doc/ARCHITECTURE.md`](../doc/ARCHITECTURE.md)「核心与适配层」一节）。它经 SSH 连服务器上那份常驻后端（`~/.cc-monitor/bin/ccm`）：直接开一条长连接 `--resident-attach`（双向帧协议，和桌面连远端同一条路），接不上才 `--resident-ensure` 起常驻；一问一答与会话帧都走它。版本门同桌面那一份：attach 回话说那台相对手上这一版的新旧，同或新照接；旧 ⇒ 照接、说要更新，人按［安装］/［更新］才从包里那两份 Linux 后端装上去（手机不在重连循环里自己装）；能不能用逐条命令按形状指纹判；与桌面端共用同一份后端，一台服务器装一次。

版本号跟仓里的走：`versionName` 就是仓根 `package.json` 的 `version`，`versionCode` 由它算（主 × 1_000_000 ＋ 次 × 1_000 ＋ 修订），都在 `app/build.gradle.kts` 里构建时现读，手机这边不另写一份。包名与 `applicationId` 是 `com.ccmonitor.mobile`（与桌面端的 `com.ccmonitor.app` 同一个根）。

## 模块

| 模块 | 管什么 |
|---|---|
| `app` | 屏与导航、注入、前台保活、主机连接的生死（只经 `ssh/HostConnector.kt`）；终端屏（手机一条 shell 命令都不拼：进哪儿 · 建会话 · 恢复 · 接回一问那台 `session-open`、原样敲回来的那一行；列会话 · 结束 · 抓屏 · 推公钥也都问那台核心）；聊天屏起会话 · 送字 · 正文都走那台核心（`ui/sessions/record/ChatSession.kt`）；文件屏（`ui/files/`）读写都问那台后端的 `files-*`（列 · 读 · 存回 · 新建 · 改名 · 删 · 改权限 · 分块上传 / 下载，入参照桌面文件窗口） |
| `core-claude` | `link/`：那台常驻流交来的事落成手机这一侧的几条流（接 · 重连 · 握手 · 版本门 · 一问一答整条在 `core-rs` 里那份 `resident-client`，桌面同一份；会话簿 · 活卡在核心里照共享核心 `face-core` 那一份折好再交）；回包 · 核心交上来的几样事都照 `core-wire` 那份生成的类解（缺格报两端契约对不上）；手机里没有任何一家 agent 的知识：哪几家 · 叫什么 · 能换哪些模型都问那台 `session-open-facts`；`model/RecordUnits.kt` 把核心的通用记录映射成渲染单元 |
| `core-wire` | 线上契约（`src/common/cmd-wire`）的 Kotlin 那一头：生成的类与编解码（`gen/`，`tests/scripts/gen-kotlin-wire.mjs` 从 ts-rs 导出的声明生成，不手改）＋ `Wire` 那几口；不放判定。回包金样 `RepliesGoldenTest` 解再写回与 Rust 逐字节同 |
| `core-ssh` | 终端 · 文件走的那层连接（按机器单飞；自己不拨重连、不判死、不退避，跟着常驻流那条循环换连接）与 `RustTransport`：SSH 本身走 `core-rs` 那份 Rust 核心（竞速 · 跳板 · SFTP · host key · 鉴权都在核心里）；`~/.ssh/config` 导入与钥匙派生也经它 |
| `core-rs` | 手机嵌的 Rust 核心 `libmobcore.so`：与后端同一份的拨号核心（`src/comms/ssh-dial`）的 FFI 外壳，手写 JNI、窄口、走消息；Rust 源在 `core-rs/rust/`（后端那一棵 cargo workspace 的成员），Gradle 调 cargo 编。Kotlin 认识这份 `.so` 的只有 `Core`（判据 `tests/mobile/core-rs/jni_surface_tests.rs`）；取文口 `copyText` 与时长格式 `DurationFormat`（包 `core.copy`）也住这里，上屏有字的模块经 `core-ui` 拿到；手机生产源码不写死界面中文，判据 `app/src/test/kotlin/com/ccmonitor/mobile/copy/MobileLiteralsTest.kt` |
| `core-data` | Room 库 |
| `core-terminal` | 终端引擎（termlib） |
| `core-ui` | 共用主题与反馈 |
| `baselineprofile` | Baseline Profile 的生成器与量测（Macrobenchmark，`com.android.test` 模块，驱动 `app`）：录「冷启到主屏」「打开长会话往上滑」两条路，见下文「Baseline Profile」 |

## 技术栈

Jetpack Compose ＋ Material3 · Koin · Room（KSP）· termlib（libvterm，JNI）· 手机嵌的 Rust 核心（russh，手写 JNI）· 助手正文照后端解析好的块树用 Compose 排版（公式经 JLaTeXMath）· Tink ＋ Android Keystore。Kotlin 2.3 · AGP 8.13 · Gradle 8.14 · JDK 21 · compileSdk 36 · minSdk 26。

termlib `0.1.2` 已放进仓内 maven 仓 `libs/m2/`（预编好的，编它不用 NDK）。那份 aar 是上游打了补丁编的，补丁与重编步骤在 [`libs/termlib-patches/`](libs/termlib-patches/README.md)；改 termlib 原生代码要照那里另外构建，再更新 `libs/m2/`。

## 构建

要 JDK 21、Android SDK（`platforms;android-36`、`build-tools;36.0.0`）与 NDK（版本住 `gradle.properties` 的 `ccm.ndkVersion`，今天 `27.3.13750724`），
再加 Rust 与两个 android target（`rustup target add aarch64-linux-android x86_64-linux-android`）：`:core-rs` 由 Gradle 调 cargo 编那份 .so，NDK 只给它 clang 与链接器。
每个构建类型只出一个 ABI（`gradle.properties` 的 `ccm.abi.*`）：release（发出去的包，真机也用它）只有 arm64-v8a，debug（模拟器 · androidTest · 冒烟）只有 x86_64；minified（混淆过的包、调试签名，只给冒烟装进模拟器）也只有 x86_64；32 位机不装。
打完包 `:app:verify<变体>Abis` 读 APK 核「恰好那一个 ABI、Rust 核心在里面」。`scripts/env.sh` 在当前 shell 里激活一套工具链：设了 `CCM_ANDROID_DEV` 只认那个根；外面已给了可用的 `JAVA_HOME` 与 `ANDROID_HOME`（或 `ANDROID_SDK_ROOT`）就照用（开发调度的作业就是这样给的）；都没有就找隔离的那一套（默认 `$HOME/android-dev`，Gradle 缓存也放那里；Windows 用 `scripts/env.ps1`，装一套用 `scripts/bootstrap-android-env.ps1`，见 [`scripts/README.md`](scripts/README.md)）。

```sh
cd src/mobile
. ./scripts/env.sh
./gradlew :app:assembleDebug      # debug 包
./gradlew :app:assembleRelease    # release（R8）；签名读 gitignored 的 keystore.properties，没有就产出未签名的包
./gradlew :app:assembleMinified   # 混淆照 release、调试签名（不读 keystore）：冒烟的第二趟装它
```

构建输出不落在 `src/mobile` 里：各模块的 `build/` 在仓根 `.build/mobile/<模块>/`，Gradle 的项目缓存在 `.build/mobile/.gradle/`（仓里另有几族判据走磁盘扫 `src/`，产物落在源码树里会把它们的人群淹掉）。

## 测试

```sh
./gradlew ktlintCheck detektDebug :app:lintDebug testDebugUnitTest :core-claude:test :core-claude:detektMain :core-wire:test :core-wire:detektMain
bash scripts/gate-count.sh            # 刚跑完上面那条之后看条数（读 .build/mobile/*/test-results）
```

`:core-claude`、`:core-wire` 是纯 JVM 模块，`testDebugUnitTest` 不覆盖，要显式带上。

- **门禁**：仓根 `tests/scripts/gate.sh` 的 `mobile` 格跑的就是上面这几条 ＋ `:app:assembleRelease` ＋ `:app:assembleDebug`（两趟各编 Rust 核心那一个 ABI、各核一次包里的 ABI；CI 的 `mobile` job 调同一格，Linux 上跑，不起模拟器）。
- **要设备的 instrumentation 测（androidTest）进全量门禁、不进 CI**：门禁的 `android-device` 那一格起一台封了内存的模拟器跑它（CI 的 runner 上没有 KVM 模拟器）；手跑时接好模拟器或真机后跑 `bash scripts/android-test.sh`（先装 app、`pm clear` 清数据，清不掉就停）。其中 `:core-ssh` 的 `RustTransportTest` 要一台私起的 sshd（冒烟台架 `tests/mobile-smoke/rig.sh`），不给 `sshHost` · `sshKey` 就整份跳过（入口脚本就是这样跑的）；连台架的跑法见它的头注。
- **Android Lint**（`:app:lintDebug`）在上面那条里：error 一条就红，warning 不拦。

## Baseline Profile

`app/src/main/generated/baselineProfiles/baseline-prof.txt` 进仓，正式包带上（侧装的包由 `androidx.profileinstaller` 首启后台装）：冷启与第一次打开长会话那一屏少走解释执行。
它由 `:baselineprofile` 的生成器在模拟器或真机上录两条路得来：冷启到主屏 · 抽屉 → 会话 → 点开一条长会话往上滑几屏。
数是造的：插件派生的量测那两族构建类型（`nonMinified*` · `benchmark*`）里多一个 `BenchSeedActivity`，写一台不可达的机器（TEST-NET 地址、不带钥匙）与一条 120 条记录的会话进本地库，点开照缓存画；不连机器、不登账号。正式包 · 调试包 · 冒烟包都不带它。
只用 `minified` 派生的那一支（x86_64，本机模拟器装得上）；`release` 派生的两支 ABI 是 arm64-v8a。

```sh
CCM_SMOKE_ADB_PORT=… CCM_SMOKE_EMU_PORT=… bash scripts/baseline-profile.sh gen     # 重录（界面大改之后）
CCM_SMOKE_ADB_PORT=… CCM_SMOKE_EMU_PORT=… bash scripts/baseline-profile.sh bench   # 冷启 · 往上滑，不预编译与照 profile 各 5 趟
```

脚本经 `tests/mobile-smoke/emu.sh` 起无头模拟器（私有 adb 口），收场关掉；`CCM_BP_DEVICE=1` 改用 adb 连着的真机。CI 不跑（runner 上没有 KVM）。
JVM 单测 `BaselineProfileTest` 核进仓那一份还盖着两条路的类、app 带着 profileinstaller；界面改名改到那几个类就红，照上面重录。

## License

MIT，与仓根 `LICENSE` 相同。
