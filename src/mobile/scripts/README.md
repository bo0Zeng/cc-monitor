# scripts

## env.sh / env.ps1 — 在当前 shell 里激活隔离的 Android 工具链

```bash
. ./scripts/env.sh                             # Linux / macOS / Git Bash
```
```powershell
. .\scripts\env.ps1                            # PowerShell
```

设当前 shell 的 `JAVA_HOME` / `ANDROID_HOME` / `ANDROID_SDK_ROOT` / `PATH`；工具链取自一个根目录时，还把 `ANDROID_USER_HOME` 与 `GRADLE_USER_HOME` 指进那个根（不写 `~/.android` · `~/.gradle`）。退出 shell 一切复原。

认工具链的先后：设了 `CCM_ANDROID_DEV` 就只认那个根；没设时，外面已给了可用的 `JAVA_HOME` 与 `ANDROID_HOME`（或只 `ANDROID_SDK_ROOT`）就照它们用（开发调度的作业照环境声明给的就是这几格），`GRADLE_USER_HOME` · `ANDROID_USER_HOME` 给了就留着；再没有，`env.sh` 按序探测 `$HOME/android-dev`、`/e/android-dev`（Git Bash 下的 `E:\`），取第一个 `jdk` 与 `sdk` 都在的；`env.ps1` 默认 `E:\android-dev`。找不到可用的工具链就报错返回非零，一个变量都不改。SDK 里没有 `cmdline-tools/latest`、SDK 旁边有 `cmdline-tools/bin/avdmanager`（调度装的那一形）⇒ 那一格进 `PATH`，`AVDMANAGER_OPTS` 把 avdmanager 的 SDK 根指回 `ANDROID_HOME`。

`env.sh` 必须 `source`；直接 `bash scripts/env.sh` 会提示用法并退出。

## bootstrap-android-env.ps1 — 装一套隔离的 Android 工具链（Windows）

```powershell
.\scripts\bootstrap-android-env.ps1            # 默认装到 E:\android-dev
.\scripts\bootstrap-android-env.ps1 -Root D:\android-dev
```

装 Temurin JDK 21 与 Android SDK（cmdline-tools、platform-tools、`platforms;android-36`、`build-tools;36.0.0`）与 NDK（版本读 `gradle.properties` 的 `ccm.ndkVersion`：手机嵌的 Rust 核心由 cargo 编，NDK 给它 clang 与链接器）。不装 CMake（termlib 用仓内 `libs/m2/` 里的包），也不装 Rust：两个 android target 照结尾印的那一行 `rustup target add` 另装。幂等，已存在的组件跳过。

## gate-count.sh — 门禁条数

```bash
. ./scripts/env.sh && ./gradlew ktlintCheck testDebugUnitTest :core-claude:test :core-wire:test
bash scripts/gate-count.sh
```

只读仓根 `.build/mobile/<模块>/test-results/` 里已有的结果（构建输出不落在 `src/mobile` 里）：逐目录打印条数、失败数、最后写入时间，再求和；有失败退出码非零。它只在刚跑完全量门禁时准，用 `--tests` 过滤跑过之后数会偏小。
