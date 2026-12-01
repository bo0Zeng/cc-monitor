#!/usr/bin/env bash
# 快检：交给门禁之前的那一圈。不拿门禁锁、不代替门禁。
# 用法：在仓里任一处 `bash tests/scripts/quick-check.sh [--plan | --only <段>]`
#   恒跑（便宜）：两棵 Rust 树的排版 · tsc · 门禁里只读盘上文本的那几格（名单是 ci.yml 里 `static-gate` 那个 job 的 GATE_ONLY，经 gate.sh 跑）·
#     后端那棵改到的包跑 clippy（照门禁 `clippy-backend` 的参数；系统钟 · 定时器那几类 lint 定成 deny，测试拦不住）·
#     壳那棵改到的包同样跑 clippy（clippy-shell：壳 · 文件窗口 · 通信那三个包；禁用名单住 `src/frontend/clippy.toml` · `src/comms/clippy.toml`）·
#     凭据那份共享 crate 开 `harden` 那一档（creds-harden：壳那棵不开它，后端那棵不跑它的测试）· 末尾生成物有没有落在提交外（generated-drift.sh）。
#   重的四段：后端那棵 `cargo test --workspace --lib`（只编各包的测试库；bin 与 bench 由 clippy 守编译、门禁与 CI 跑）· 壳那棵 `cargo test --workspace --lib` · 整套 vitest ·
#     手机那一套（ktlint · detekt · 各模块 JVM 单测，经 heavy.sh、gradle 带 --no-daemon）。这棵树（连没提交的）相对起点改到的路径
#     交给 gate-affected/plan.py 照 gate-affected/map 判（与 gate-affected 同一张表）：挑上那一段的格（backend · cargo · npm · mobile）才跑；
#     前三段在表里恒跑（@suites：它们都扫全仓），手机那一段按改动挑。表不认识的路径、找不到起点、plan.py 停了 ⇒ 各段全跑。
#     起点是 base.sh 印的那一个（分支上游，没设就 origin/main）。
#   rest 里与门禁同名的那几格（fmt · fmt-backend · tsc · creds-harden · fmt-devsched · devsched · clippy-devsched）不另写命令：挑上的一并 `GATE_ONLY=<格> bash tests/scripts/gate.sh`。
#   轻的三段同样照挑：win-check（两棵树的库在 Windows 目标上 `cargo check`；工具链没装那个目标算红，编译机上由环境声明装上）
#     只在两棵 Rust 树的编译组挑上（winchk · winchk-backend）时跑；devsched-line 只在 devsched 那格挑上时跑；
#     rest 只在它包的格挑上时跑、里面每一步也只在它那一格挑上时跑（段 → 格的表是下面的 `segs`）。static 恒跑（只读文本），
#     末了一步 map-known（`plan.py --unknown`）：表不认识仓里任一条被跟踪的路径就红（不认识的路径会把每趟快检拖成全量）。
#   改了哪些 · 跑哪几段只在本机算：作业外起的那一趟先调 tree-facts.sh 写树况（`.ccm-tree/`，随源码送到编译机），照它的 changes 挑好段写进
#     `.ccm-tree/quick-plan`；派到编译机的各段（作业里，那里没有 .git）读这两样，一句 git 都不问。作业里树况不在 ⇒ 退 2。
#   `--plan` 只印各段跑不跑、为什么；`--only <段>` 只跑那一段（照挑）。
#   「加了子命令要打版本号」那一条在各路树上必红（版本号合并时打：bump-build-id.sh）⇒ 单列成「待打版本号」，不算红。
# 环境：每一步经 session-scrub.sh 摘掉会话继承来的变量（表在 session-vars）；HOME 与 TMUX_TMPDIR 指到 `.build/` 下一次性沙箱目录。
#   cargo 那几步的 TMPDIR 是外面临时目录下一个一次性的空目录，收尾判它还是空的（tmp-left：测试进程退出时删自己的沙箱根，见 test-home）。
#   tmp-left 另判一格：`/tmp` 底下本账号的、名字 `ccm-<pid>`、比这一趟起头新、那个进程已不在的一个都没有（清了环境重起的子测试进程
#   拿不到上面那个 TMPDIR，沙箱根落在 `/tmp`；经 test-home 的 rerun 起的不会）。判在这一段跑的那台；同台同账号另一趟漏的也算红。
#   cargo / rustup / npm 的家照外面的 CARGO_HOME / RUSTUP_HOME / npm_config_cache，没设就是真家目录下的默认位置（换 HOME 之前定下）。
#   手机工具链：外面给了 JAVA_HOME 与 ANDROID_HOME 就用；没给就照 src/mobile/scripts/env.sh 探真家目录下的 android-dev。
# 红了：每条失败测试的 panic 原话印出来；整趟输出存 `.build/quick-check/<时刻>.log`（只跑一段 `--only <段>` 时 `<时刻>-<段>.log`，vitest 切了段时 `<时刻>-vitest-<i>.log`）。
# 逐条耗时：cargo 那几段存 `.build/quick-check/cargo-times.tsv`（只跑一段时 `cargo-times-<段>.tsv`；从慢到快，收尾印最慢三条），vitest 存 `vitest-times.json`（切了段时 `vitest-times-<i>.json`）。
# 按历史耗时切（切法只住 tests/scripts/test-shards.py）：backend · shell 两段编一回之后，照这一台这棵树上一回各测试程序的耗时
#   （`.build/quick-check/test-shards-<段>.tsv`）分组并起，量不到 ⇒ 一回 cargo test；vitest 照本机近几份整趟记录里它的墙钟
#   切成 `vitest-1..N` 几个调度段（各带 `--only vitest --shard <i>/<N>`），读不到 ⇒ 一段 `vitest`。
# 分段派（开发调度，src/devsched）：直接敲本脚本、PATH 上有 devsched
#   ⇒ 照 `--segs` 印的清单交给 `devsched --segs`：重的四段里挑上的（backend · shell · vitest · mobile，各带申请：核 · 内存 · 能力）·
#   worktree-ro（测试不往仓工作树写：worktree-ro.sh 判 shell · backend · vitest 里挑上的那几段，要 bwrap · strace 与那几段要的；不分段时也跑）· 挑上的 rest（其余各格）·
#   static（每趟都列）· 挑上的 win-check（照环境声明的能力 shellcheck · wingnu 挑台）· 挑上的只本机的 devsched-line（线程线测试判整个账号的线程数）各是一段、
#   各挑各的台；每段就是 `--only <段>`。各段输出带 `[段名]` 回来，整趟照旧落 `.build/quick-check/<时刻>.log`、末行照旧 `QUICK:`。
#   直接敲 `--only <段>` 同样交：清单只有那一段的那一行（vitest 切了段 ⇒ `vitest-1..N` 各行，带 `--shard <i>/<N>` ⇒ 只 `vitest-<i>` 那一行；那一段没挑上 ⇒ 原地说一声不跑）。
#   整趟在调度的一趟作业里（有 `DEVSCHED_JOB`：被套进了 `devsched -- …`）也照样交，调度当场退 2、说直接敲、别套；
#   `--only <段>` 在作业里（调度派来的那一段）、或 PATH 上没有 devsched ⇒ 原地跑。
# 编之前删 `.build`（只跑一段 ⇒ 那一段的产物目录）各档 `incremental/` 下改动时刻早于两天的增量副本（同组只剩它一份也删；不关增量编译）。
# 收尾修剪 `.build`：每棵 cargo 树每一档的 `incremental/` 下同一个 crate 的会话目录、同名的测试二进制（无扩展名的可执行文件，
#   连同它的 `.d`；cargo 1.100 之前落在 `deps/`，之后落在 `build/<包>/<哈希>/out/`，两处都认、按「那一档 ＋ 名字」成组）按名字成组，比同组最新那一份旧出 6 小时的删掉。同一个 crate 同时有几种现役变体（lib · lib 测试 · clippy · 各 bin），
#   同一趟编出来、时刻挨着，所以按窗口留、不只留最新一份；锁或特性集一变换了哈希的旧变体落在窗口外。`.fingerprint` · `build/` · rlib 不碰。
set -uo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# 树况（tree-facts.sh）：作业外在本机问 git 写好，作业里（编译机上没有 .git）只读；印出来的是仓根
root=$(bash "$HERE/tree-facts.sh") || exit 2
cd "$root" || exit 2
facts=$root/.ccm-tree
mode=all; only=; shard=
case "${1:-}" in
  --only) only=${2:-}; shift 2 || shift
    case "$only" in backend|shell|vitest|mobile|worktree-ro|win-check|static|devsched-line|rest) ;; *) echo "quick-check --only 要 backend · shell · vitest · mobile · worktree-ro · win-check · static · devsched-line · rest 之一" >&2; exit 2 ;; esac
    # vitest 切成几段时（见 segs_list）每段带 `--shard <i>/<N>`
    if [ "${1:-}" = --shard ]; then
      shard=${2:-}; shift 2 || shift
      if [ "$only" != vitest ] || ! [[ $shard =~ ^([1-9][0-9]*)/([1-9][0-9]*)$ ]] || [ "${BASH_REMATCH[1]}" -gt "${BASH_REMATCH[2]}" ]; then
        echo "quick-check --shard 只跟在 --only vitest 后面，写成 <i>/<N>（1 ≤ i ≤ N）" >&2; exit 2
      fi
    fi ;;
  --plan) mode=plan; shift ;;
  --segs) mode=segs; shift ;;
  '') ;;
  *) echo "quick-check：不认识的参数 $1（只认 --plan · --segs · --only <段>）" >&2; exit 2 ;;
esac
# 后端那棵 workspace 的包 → 编进它的路径（git 路径规格，空格分隔）
#   每个后端成员一行（路径照它的目录）；主 crate 那一行排除拆出去的那几个包的目录。
# shellcheck disable=SC2034  # 两张包表都经 clippy_step 的 nameref 读
clippy_pkgs=("cc-monitor-backend:src/backend/ tests/backend/ :(exclude)src/backend/deploy/ :(exclude)src/backend/platform/ :(exclude)src/backend/common/ :(exclude)src/backend/plugin/ :(exclude)src/backend/test-meters/ :(exclude)src/backend/agents/ :(exclude)src/backend/relay/ :(exclude)src/backend/stderr_log/ :(exclude)src/backend/wire/ :(exclude)src/backend/dial/ :(exclude)src/backend/host/ :(exclude)src/backend/history/ :(exclude)src/backend/accounts/ :(exclude)src/backend/assets/ :(exclude)src/backend/control/ :(exclude)src/backend/observe/ :(exclude)src/backend/footprint/ :(exclude)src/backend/plan/ :(exclude)src/backend/faces/ :(exclude)src/backend/text-guards/ :(exclude)src/backend/files/ :(exclude)src/backend/screens/"
  "backend-faces:src/backend/faces/ tests/backend/faces/"
  "backend-files:src/backend/files/ tests/backend/files/"
  "backend-screens:src/backend/screens/ tests/backend/screens/"
  "backend-text-guards:src/backend/text-guards/ tests/backend/agent_boundary_guard.rs tests/backend/allocator_guard.rs tests/backend/cap_over_guard.rs tests/backend/no_timer_guard.rs tests/backend/serde_rename_guard.rs tests/backend/single_stream_guard.rs tests/backend/text_guards_tests.rs"
  "backend-plan:src/backend/plan/ tests/backend/plan/"
  "backend-footprint:src/backend/footprint/ tests/backend/footprint/"
  "backend-observe:src/backend/observe/ tests/backend/observe/"
  "backend-control:src/backend/control/ tests/backend/control/"
  "backend-assets:src/backend/assets/ tests/backend/assets/ tests/backend/agents/on_assets_tests.rs tests/backend/accounts/manage/library_any_os_tests.rs tests/backend/common/door_wire_tests.rs"
  "backend-accounts:src/backend/accounts/ tests/backend/accounts/ tests/backend/relay/creds_guard.rs tests/backend/relay/egress_tests.rs tests/backend/relay/member_tests.rs tests/backend/relay/upstream_selection_guard.rs tests/backend/relay/wire_golden.rs"
  "backend-history:src/backend/history/ tests/backend/history/ tests/backend/lineage_tests.rs tests/backend/agents/on_history_tests.rs"
  "backend-dial:src/backend/dial/ tests/backend/dial/ tests/backend/dial_tests.rs tests/backend/dial_probe_tests.rs tests/backend/dial_known_hosts_tests.rs tests/backend/dial_known_hosts_disk_tests.rs tests/backend/dial_forwards_tests.rs tests/backend/dial_opened_windows_tests.rs tests/backend/dial_ssh_config_tests.rs tests/backend/dial_terminal_tests.rs tests/backend/dial_terminal_processes_tests.rs tests/backend/dial_sftp_rig_host.rs tests/backend/stream/remote_ask_tests.rs tests/backend/stream/remote_ask_peers.rs"
  "backend-host:src/backend/host/ tests/backend/host/"
  "backend-wire:src/backend/wire/ tests/backend/wire/wire_tests.rs tests/backend/wire/listen_tests.rs tests/backend/wire/wire_support.rs tests/backend/wire/typed_support.rs tests/backend/ccm_line/argv_support.rs tests/backend/ccm_line/argv_tests.rs"
  "backend-agents:src/backend/agents/ tests/backend/agents/ tests/backend/agents_tests.rs"
  "backend-relay:src/backend/relay/ tests/backend/relay/"
  "backend-stderr-log:src/backend/stderr_log/ tests/backend/stderr_log_tests.rs"
  "backend-platform:src/backend/platform/ tests/backend/platform/ tests/backend/tmux_sandbox.rs"
  "backend-common:src/backend/common/ tests/backend/common/ tests/backend/heard.rs"
  "backend-plugin:src/backend/plugin/ tests/backend/plugin/ tests/backend/plugin_layer_guard.rs"
  "test-meters:src/backend/test-meters/ tests/backend/alloc_probe.rs tests/backend/alloc_probe_tests.rs tests/backend/golden.rs tests/backend/heard.rs"
  "ssh-dial:src/comms/ssh-dial/ src/comms/clippy.toml" "deploy:src/backend/deploy/" "egress:src/comms/egress/ src/comms/clippy.toml" "mobcore:src/mobile/core-rs/rust/")
# 壳那棵 workspace 里带禁用名单的包 → 编进它的路径（连它读的那份 clippy.toml）
# shellcheck disable=SC2034
shell_clippy_pkgs=("monitor:src/frontend/shell/ tests/frontend/shell/ src/frontend/clippy.toml" "cc-monitor-filewin:src/frontend/filewin/ tests/frontend/filewin/ src/frontend/clippy.toml" "resident-client:src/comms/resident-client/ tests/comms/resident-client/ src/comms/clippy.toml" "comms-inward:src/comms/inward/ tests/comms/inward/ src/comms/clippy.toml" "comms-outward:src/comms/outward/ tests/comms/outward/")
# 起点（树况的 base：`<提交> <对着谁>`；找不到 ⇒ 空）
base_line=$(cat "$facts/base")
base_ref=${base_line#* }
# 这棵树（连没提交的）相对起点改到的、落在这几个路径下的第一条（空 = 没改到；`?` = 找不到起点，照跑）。
#   改动读树况的 changes（改名的新旧两头都算）；路径是目录（`/` 结尾）⇒ 它底下的都算，`:(exclude)<目录>` 摘掉它底下的
touched() {
  [ -n "$base_line" ] || { echo '?'; return; }
  awk -F '\t' -v specs="$*" '
    function hit(p, x) { return substr(x, length(x)) == "/" ? index(p, x) == 1 : (p == x || index(p, x "/") == 1) }
    BEGIN { n = split(specs, s, " ") }
    { for (i = 2; i <= NF; i++) { inc = 0; exc = 0
        for (j = 1; j <= n; j++) {
          if (index(s[j], ":(exclude)") == 1) { if (hit($i, substr(s[j], 11))) exc = 1 }
          else if (hit($i, s[j])) inc = 1 }
        if (inc && !exc) { print $i; exit } } }' "$facts/changes"
}
# 照挑的段：段名 → 它包的门禁格（plan.py 挑的是格；挑上其中任一格才跑这一段）。前四段是重的；static 恒跑、worktree-ro 照它判的段，不在表里。
#   devsched 那一格分在两段：线程线那三条测试只本机（devsched-line），其余在 rest；这一格挑上 ⇒ 两段都跑
segs=(backend:backend shell:cargo vitest:npm mobile:mobile
  win-check:winchk,winchk-backend devsched-line:devsched
  rest:fmt,fmt-backend,tsc,clippy-backend,clippy,creds-harden,fmt-devsched,devsched,clippy-devsched,generated)
# 每段跑不跑：seg_why[段] = 跑的理由；没有这一项 = 不跑
declare -A seg_why
# 挑上的格：` 格 格 … `；全量 · 找不到起点 · plan.py 停了 ⇒ all（每一格都算挑上）
cells=all
cell_on() { [ "$cells" = all ] || [[ $cells == *" $1 "* ]]; }
plan_all() { local s; for s in "${segs[@]}"; do seg_why[${s%%:*}]=$1; done; }
# 挑段只在作业外的本机算一次：照树况的 changes 交 plan.py，原样写进 .ccm-tree/quick-plan（停了 ⇒ 空的一份）；
#   作业里（派到编译机的各段）读这一份，不另算
if [ -z "${DEVSCHED_JOB:-}" ] && [ -n "$base_line" ]; then
  python3 "$HERE/gate-affected/plan.py" "$root" --quiet < "$facts/changes" > "$facts/quick-plan" || : > "$facts/quick-plan"
elif [ -z "${DEVSCHED_JOB:-}" ]; then : > "$facts/quick-plan"; fi
[ -f "$facts/quick-plan" ] || { echo "quick-check：树况里没有挑好的段（$facts/quick-plan）—— 判不了：快检直接敲，别套 devsched --" >&2; exit 2; }
if [ -z "$base_line" ]; then plan_all "找不到起点（没有上游 · origin/main · main）"
else
  plan=$(cat "$facts/quick-plan")
  case "$(sed -n 's/^PLAN-MODE: //p' <<< "$plan")" in
    '') plan_all "plan.py 停了（表与 gate.sh 对不上？），照全跑" ;;
    full) plan_all "改到 $(sed -n 's/^PLAN-WHY: FULL //p' <<< "$plan")，表说这条要全量" ;;
    *) cells=" $(sed -n 's/^PLAN-CELLS: //p' <<< "$plan") "
       for s in "${segs[@]}"; do
         IFS=, read -ra seg_cells <<< "${s#*:}"
         for c in "${seg_cells[@]}"; do
           cell_on "$c" || continue
           why=$(sed -n "s/^PLAN-WHY: $c //p" <<< "$plan")
           seg_why[${s%%:*}]=$( [[ $why == @* ]] && echo "恒跑（gate-affected/map 的 $why）" || echo "改到 $why"); break
         done
       done ;;
  esac
fi
skip_why="相对 $base_ref 的改动没有一条落在它读的面上（gate-affected/map）"
if [ "$mode" = plan ]; then
  for s in "${segs[@]}"; do s=${s%%:*}
    if [ -n "${seg_why[$s]:-}" ]; then echo "${s^^}: 跑 —— ${seg_why[$s]}"; else echo "${s^^}: 不跑 —— $skip_why"; fi
  done
  echo "STATIC: 跑 —— 恒跑（只读文本）"
  exit 0
fi
# 分段清单（开发调度 `--segs` 的格式：`<段名> [申请词…] [build=<目录>,…] -- <命令>`）：各段要什么由这里声明，调度不认识快检
#   申请词：cpus=<核> mem=<G> need=<能力>,… local（调度照它装箱挑台）；核与内存是起始值，照日志里各段的实测往上调
#   build= 是那一段编进的产物目录（调度照它锁：同一台上不相干的几段同时跑）；rest 编壳 · 后端 · 开发调度三棵，用那三棵的目录
#   跑到 gate-affected/plan.py 的两段（backend 里的流程脚本判据 · vitest 里的截图挑法与 CI 挑 job）要 python ≥ 3.11（tomllib）；
#   shell 段经 test-shards.py 跑，同样要 python
#   vitest 里的截图台架起 bwrap 沙箱（要认 --clearenv 的那一版）；mobile 跑 gradle，命令前带 GRADLE_OPTS 限 worker 数
seg_needs=("backend:cargo,tmuxnew,python311" "shell:cargo,gui,tmuxnew,python311" "vitest:nodejs,tmux,python311,bwrap" "mobile:jdk,android,cargo")
declare -A seg_size=([backend]="cpus=8 mem=6" [shell]="cpus=8 mem=6" [vitest]="cpus=4 mem=4" [mobile]="cpus=8 mem=8"
  [worktree-ro]="cpus=8 mem=6" [rest]="cpus=8 mem=6" [static]="cpus=2 mem=2" [win-check]="cpus=4 mem=4" [devsched-line]="cpus=4 mem=3")
declare -A seg_pre=([mobile]="env GRADLE_OPTS=-Dorg.gradle.workers.max=8 ")
declare -A seg_build=([backend]=.build/backend [shell]=.build/shell [vitest]=.build/vitest [mobile]=.build/mobile
  [worktree-ro]=.build/worktree-ro [rest]=.build/shell,.build/backend,.build/devsched
  [static]=.build/static [win-check]=.build/backend,.build/shell [devsched-line]=.build/devsched)
# worktree-ro 那一段判的是 shell · backend · vitest 里挑上的那几段（段名与 worktree-ro.sh 收的同名）
ro_segs() { local s; for s in shell backend vitest; do [ -n "${seg_why[$s]:-}" ] && echo "$s"; done; }
# vitest 跨台切几段：test-shards.py 照本机近几份整趟记录里 vitest 各段的墙钟定 N（读不到 ⇒ 1，照旧一段）；
#   N ≥ 2 ⇒ vitest-1 … vitest-N 各一行，申请词与产物目录同 vitest 那一行，命令带 `--shard <i>/<N>`
segs_list() {
  local s n ro caps need=bwrap,strace i vn
  vn=$(python3 -I "$HERE/test-shards.py" segs .build/quick-check vitest 2>/dev/null) && [[ $vn =~ ^[1-9]$ ]] || vn=1
  for s in "${seg_needs[@]}"; do
    [ -n "${seg_why[${s%%:*}]:-}" ] || continue
    if [ "${s%%:*}" = vitest ] && [ "$vn" -ge 2 ]; then
      for ((i = 1; i <= vn; i++)); do
        echo "vitest-$i ${seg_size[vitest]} need=${s#*:} build=${seg_build[vitest]} -- bash tests/scripts/quick-check.sh --only vitest --shard $i/$vn"
      done
      continue
    fi
    echo "${s%%:*} ${seg_size[${s%%:*}]} need=${s#*:} build=${seg_build[${s%%:*}]} -- ${seg_pre[${s%%:*}]:-}bash tests/scripts/quick-check.sh --only ${s%%:*}"
  done
  ro=" $(ro_segs | paste -sd' ') "
  if [ "$ro" != "  " ]; then
    for s in "${seg_needs[@]}"; do
      [[ $ro == *" ${s%%:*} "* ]] || continue
      IFS=, read -ra caps <<< "${s#*:}"
      for n in "${caps[@]}"; do [[ ,$need, == *",$n,"* ]] || need+=",$n"; done
    done
    echo "worktree-ro ${seg_size[worktree-ro]} need=$need build=${seg_build[worktree-ro]} -- bash tests/scripts/quick-check.sh --only worktree-ro"
  fi
  # 以下各段只 static 每趟都列，其余挑上了才列
  # rest 里与门禁同名的那几格经 gate.sh 跑（它起跑先换 tmux 目录、测试格进无网沙箱）⇒ 要 bwrap
  [ -n "${seg_why[rest]:-}" ] && echo "rest ${seg_size[rest]} need=cargo,nodejs,tmuxnew,gui,bwrap build=${seg_build[rest]} -- bash tests/scripts/quick-check.sh --only rest"
  # 只读文本的几格要 shellcheck 与 python；Windows 目标的编译核对要 Windows gnu 的 std 与 C 交叉编译器（都照环境声明装）
  echo "static ${seg_size[static]} need=shellcheck,python311 build=${seg_build[static]} -- bash tests/scripts/quick-check.sh --only static"
  [ -n "${seg_why[win-check]:-}" ] && echo "win-check ${seg_size[win-check]} need=cargo,wingnu build=${seg_build[win-check]} -- bash tests/scripts/quick-check.sh --only win-check"
  # 线程线测试判的是整个账号的线程数：编译机上同账号别的作业搅进来判不准 ⇒ 只本机
  [ -n "${seg_why[devsched-line]:-}" ] && echo "devsched-line local ${seg_size[devsched-line]} build=${seg_build[devsched-line]} -- bash tests/scripts/quick-check.sh --only devsched-line"
  return 0
}
[ "$mode" = segs ] && { segs_list; exit 0; }
mkdir -p .build/quick-check
log="$root/.build/quick-check/$(date +%Y%m%d-%H%M%S)${only:+-$only}${shard:+-${shard%/*}}.log"
# 交给开发调度分段派（见头注）：PATH 上有 devsched，且不是作业里的一段（整趟在作业里也交）。`--only <段>` 同样交，
#   清单只留 segs_list 里那一段的一行；那一段没挑上（清单里没有它）⇒ 原地跑，只说一声不跑
list="$log.segs"
# 段清单退出时都删（Ctrl-C · 调用方没了也删）；下面沙箱那两条 trap 接手之前清单已删
trap 'rm -f "$list"' EXIT
trap 'rm -f "$list"; exit 130' INT TERM
if { [ -z "${DEVSCHED_JOB:-}" ] || [ -z "$only" ]; } && command -v devsched >/dev/null 2>&1 \
   && segs_list | awk -v s="$only" -v i="${shard%/*}" 's == "" || (i == "" && $1 == s) || (s == "vitest" && (i == "" ? $1 ~ /^vitest-[0-9]+$/ : $1 == "vitest-" i))' > "$list" && [ -s "$list" ]; then
  echo "快检 $(cut -c1-60 "$facts/head") —— 分段交给开发调度：$(cut -d' ' -f1 "$list" | paste -sd' ')"
  t_all=$SECONDS
  # 一段红了印回来的整份记录（两行记号之间，见 verdict）写回本机它说的那个路径，不进终端与整趟记录；本机已有那一份 ⇒ 是本机跑的，丢掉。
  #   记号是编译机说了算的：路径只认快检自己起名的那一形（.build/quick-check/<日期>-<时刻>[-<段>].log），别的不当记号、照旧进两处；
  #   判「本机已有」用 awk 自己读，不经 shell
  devsched --segs "$list" 2>&1 | awk -v root="$root" -v whole="$log" '
    { pfx = ""; body = $0; if (match($0, /^\[[^]]+\] /)) { pfx = substr($0, 1, RLENGTH); body = substr($0, RLENGTH + 1) } }
    pfx in to { if (index(body, "════ 整份输出止 ") == 1) { if (to[pfx] != "") close(to[pfx]); delete to[pfx] } else if (to[pfx] != "") print body > to[pfx]; next }
    index(body, "════ 整份输出起 ") == 1 {
      p = substr(body, length("════ 整份输出起 ") + 1)
      if (p ~ /^\.build\/quick-check\/[0-9]+-[0-9]+(-[a-z][a-z0-9-]*)?\.log$/) {
        f = root "/" p; had = ((getline _l < f) >= 0); close(f); to[pfx] = had ? "" : f; next } }
    { print; print > whole; fflush() }'; rc=${PIPESTATUS[0]}
  rm -f "$list"
  echo "  墙钟 $((SECONDS-t_all))s · 整趟输出 ${log#"$root"/}"
  pending=$(grep -oE '待打版本号|待合并树重打' "$log" | sort -u | paste -sd' ')
  pending=${pending:+（$pending）}
  if [ "$rc" -eq 0 ]; then echo "QUICK: OK ${pending} —— 可以排队跑门禁"; exit 0; fi
  echo "QUICK: 红 —— $(grep -E '^\[devsched\] ' "$log" | tail -1)"; exit 1
fi
rm -f "$list"
box=$(mktemp -d "$root/.build/qc-box.XXXXXX") || exit 2
: > "$log"
real_home=$HOME
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}
npm_cache=${npm_config_cache:-$HOME/.npm}
ctmp=$(mktemp -d "${TMPDIR:-/tmp}/qc.XXXXXX") || exit 2
trap 'rm -rf "$box" "$ctmp"' EXIT
trap 'rm -rf "$box" "$ctmp"; exit 130' INT TERM
mkdir -p "$box/home" "$box/tmux"
touch "$box/started"
# 每路测试的并行数：几路快检同时跑时，每路的测试按默认各起满核数的线程 / worker，互相挤（10-15 量过：
#   每路 8 个比默认省一到三成 CPU、墙钟持平；4 个墙钟变长）⇒ Rust 测试线程 · vitest worker · gradle worker
#   都拿「核数 ÷ heavy 槽位数」那一份（槽位数照 HEAVY_SLOTS，默认与 heavy.sh 同一个数）。外面设了 RUST_TEST_THREADS /
#   GATE_VITEST_WORKERS 就听外面的。
share=$(( $(nproc) / ${HEAVY_SLOTS:-3} )); [ "$share" -ge 1 ] || share=1
box_env=(env HOME="$box/home" TMUX_TMPDIR="$box/tmux"
  CARGO_HOME="$cargo_home" RUSTUP_HOME="$rustup_home"
  CARGO_BUILD_JOBS="$(bash "$HERE/cargo-jobs.sh")"
  RUST_TEST_THREADS="${RUST_TEST_THREADS:-$share}" GATE_VITEST_WORKERS="${GATE_VITEST_WORKERS:-$share}")
run() { bash "$HERE/session-scrub.sh" "${box_env[@]}" "$@"; }
# 每路 cargo 并行数照 cargo-jobs.sh（4 与可用核数取小；外面设了 CARGO_BUILD_JOBS 照它）。
# cargo 那几步不按墙钟判 ⇒ 降到 nice 10，机器忙时给别处按墙钟判的测试让路（vitest / tsc 不降）。
runcargo() { run env TMPDIR="$ctmp" nice -n 10 "$@"; }
fails=(); notes=()
t_all=$SECONDS
# 失败测试的 panic 原话：`panicked at` 那一行起、到空行为止（cargo 的格式）。
panics() { awk '/panicked at /{p=1} p&&/^$/{p=0; print "       ──"} p{print "       " $0}' | head -60; }
# 跑测试的那几步：输出里一个「N passed」都没有 ⇒ 读不到跑了几条，照红记（退出码 0 也不当绿）；其余几步（排版 · lint · 编译核对）本来就不印条数。
counted_steps=" shell vitest mobile devsched-line doc-shared "
# 输出里各处「N passed」的合计（一处都没有 ⇒ 空）。不靠 bc（编译机上未必装）
passed_sum() { grep -oE '[0-9]+ passed' | awk '{ s += $1 } END { if (NR) print s }'; }
step() { local name=$1; shift; local t0=$SECONDS out
  out=$("$@" 2>&1); local rc=$?
  { echo "════ $name（rc=$rc）"; printf '%s\n' "$out"; } >> "$log"
  printf '%s\n' "$out" | cargo_times "$name"
  local n; n=$(printf '%s\n' "$out" | passed_sum)
  if [ $rc -eq 0 ] && [ -z "$n" ] && [[ $counted_steps == *" $name "* ]]; then printf '  红   %-16s 输出里读不到跑了几条（没有「N passed」）\n' "$name"; fails+=("$name"); return; fi
  if [ $rc -eq 0 ] && [ "${n:-1}" = 0 ]; then printf '  红   %-16s 0 条跑到\n' "$name"; fails+=("$name"); return; fi
  if [ $rc -eq 0 ]; then printf '  ok   %-16s %ss%s\n' "$name" $((SECONDS-t0)) "${n:+ · $n 条}"
  else printf '  红   %-16s %ss\n' "$name" $((SECONDS-t0))
    red_lines "$out" "^ FAIL |^  \\| .*(✗|error|FAIL)|FAILED|panicked|Diff in|^error|error\[E|error TS|AssertionError|^UNKNOWN: |^GATE: FAIL"
    printf '%s\n' "$out" | panics; fails+=("$name"); fi; }
# 红了印哪几条：认法只一份（test-fails.py，worktree-ro.sh 也用它）；一条都没认出 ⇒ 照第二个参数挑行，再没有就末 5 行。
#   认法自己挂了照实说一行再退回挑行（不然又成了「红了说不出是哪条」还看不出认法坏了）
red_lines() {
  local found hit err
  err=$(mktemp) || return 0
  if ! found=$(printf '%s\n' "$1" | python3 -I "$HERE/test-fails.py" - 2>"$err"); then
    # Python 挂了的那一句在末行（头一行多是 `Traceback …`）
    printf '       test-fails.py 自己出错：%s\n' "$(grep . "$err" | tail -1 | grep . || echo '（没有错误原文）')"; found=
  fi
  rm -f "$err"
  found=$(printf '%s' "$found" | cut -f2 | head -25)
  hit=$(printf '%s\n' "$1" | grep -E "$2" | head -25)
  printf '%s\n' "${found:-${hit:-$(printf '%s\n' "$1" | tail -5)}}" | sed 's/^/       /'
}

# cargo 测试的逐条耗时（找慢测试时读它）：libtest 的 `--report-time` 是不稳定选项，只在测试程序跑起来那一下开 ——
#   runner 给测试进程设 RUSTC_BOOTSTRAP=1，编译那一步看不见它（不重编，依赖的 build.rs 也不因它改判）。
#   那两段因此不带 -q：逐条一行 `test 名 ... ok <秒>`，收尾抽出来、从慢到快存 `$times`（`.build/quick-check/cargo-times[-<段>].tsv`：秒 · 段 · 测试程序 · 名）。
host=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p'); host=${host^^}; host=${host//-/_}
timed=(env "CARGO_TARGET_${host}_RUNNER=env RUSTC_BOOTSTRAP=1")
times=.build/quick-check/cargo-times${only:+-$only}.tsv
: > "$times.part"
cargo_times() { awk -v seg="$1" '
  /^ *Running /{ b=$NF; gsub(/[()]/, "", b); sub(/.*\//, "", b); sub(/-[0-9a-f]+$/, "", b) }
  /^test .* <[0-9.]+s>$/{ t=$NF; gsub(/[<>s]/, "", t); print t "\t" seg "\t" b "\t" $2 }' >> "$times.part"; }
times_line() {
  sort -t "$(printf '\t')" -k1,1gr "$times.part" > "$times"; rm -f "$times.part"
  [ -s "$times" ] || return 0
  printf '  --   %-16s 最慢：%s · 整份 %s\n' cargo-times "$(head -3 "$times" | awk -F '\t' '{printf "%s%s %ss", (NR>1?" · ":""), $4, $1}')" "$times"
}

# 照挑的段（segs）：挑上了才跑（见头注），跑不跑与为什么各印一行。
ran=(); skipped=()
seg_go() {
  if [ -n "${seg_why[$1]:-}" ]; then printf '  --   %-16s 跑：%s\n' "$1" "${seg_why[$1]}"; ran+=("$1"); return 0; fi
  printf '  --   %-16s 不跑：%s\n' "$1" "$skip_why"; skipped+=("$1"); return 1
}
# 手机那一段：条数读这一趟 .build/mobile/*/test-results（先清掉旧的）。手机读的仓外路径由判据 flow_scripts_guard 对着手机树里字面写到的核表。
mobile_step() {
  seg_go mobile || return 0
  step mobile run env REAL_HOME="$real_home" bash "$HERE/heavy.sh" bash -c '
    out="$PWD/.build/mobile"; cd src/mobile || exit 1
    if [ -z "${JAVA_HOME:-}" ] || [ -z "${ANDROID_HOME:-}" ]; then
      export CCM_ANDROID_DEV="${CCM_ANDROID_DEV:-$REAL_HOME/android-dev}"
      . ./scripts/env.sh >/dev/null || { echo "mobile: 找不到 Android 工具链（JDK ＋ SDK）—— 判不了"; exit 1; }
    else export GRADLE_USER_HOME="${GRADLE_USER_HOME:-$REAL_HOME/.gradle}"; fi
    rm -rf "$out"/*/test-results
    ./gradlew --no-daemon --console=plain --max-workers='"$share"' ktlintCheck detektDebug testDebugUnitTest \
      :core-claude:test :core-claude:detektMain :core-wire:test :core-wire:detektMain :detekt-rules:test || exit $?
    # 条数 = 各 <testsuite> 头的 tests − skipped（记成跳过的不算跑到；不靠 bc）
    n=$(cat "$out"/*/test-results/*/*.xml 2>/dev/null | grep -oE "<testsuite [^>]*>" | grep -oE " (tests|skipped)=\"[0-9]+\"" \
      | awk -F\" "{ if (\$1 ~ /tests=/) s += \$2; else { s -= \$2; k += \$2 } } END { if (NR) print s + 0, k + 0 }")
    echo "mobile: ${n%% *} passed${n:+ · 记成跳过 ${n#* } 条}"'
}
# 一棵树的 clippy：改到的包才跑（见头注）。clippy_step <格名> <树的目录> <哪棵树（不跑时那一句）> <包表的变量名>
clippy_step() {
  local name=$1 dir=$2 tree=$3 spec paths pkgs=()
  local -n table=$4
  for spec in "${table[@]}"; do
    read -ra paths <<< "${spec#*:}"
    [ -n "$(touched "${paths[@]}")" ] && pkgs+=(-p "${spec%%:*}")
  done
  if [ ${#pkgs[@]} -eq 0 ]; then printf '  --   %-16s 不跑：相对 %s 没改到%s的包\n' "$name" "$base_ref" "$tree"; return; fi
  step "$name" runcargo bash -c 'cd "$1" && shift && cargo clippy --all-targets "$@"' _ "$dir" "${pkgs[@]}"
}
# 共享包的文档测试（`compile_fail` 那几条钉的是「这样写编不过」）：壳那棵只跑 --lib，这几份也不在后端那棵 ⇒ 单跑 --doc。改到的包才跑。
#   名单只列有文档测试的包：一条都没有的包单独改到时 step 报「0 条跑到」。
doc_pkgs=("relay-route-core:src/common/relay-route-core/")
doc_step() {
  local spec paths pkgs=()
  for spec in "${doc_pkgs[@]}"; do
    read -ra paths <<< "${spec#*:}"
    [ -n "$(touched "${paths[@]}")" ] && pkgs+=(-p "${spec%%:*}")
  done
  if [ ${#pkgs[@]} -eq 0 ]; then printf '  --   %-16s 不跑：相对 %s 没改到带文档测试的共享包\n' doc-shared "$base_ref"; return; fi
  step doc-shared runcargo bash -c 'cd src/frontend/shell && cargo test --doc "$@"' _ "${pkgs[@]}"
}
# Windows 目标的编译核对（只 check、不链接）：非 unix 那一臂的可见性 · 签名只在 Windows 目标上编得到，Linux 上的测试与 clippy 看不见。
#   后端那棵只主包的库（它从外面调拆出去的各包，那几包的 Windows 臂跟着编到）· 壳那棵整棵的库。
#   编译机上这个目标与 C 交叉编译器由环境声明装（能力 wingnu）。目标没装 ⇒ 照实报没装、算红。
win_target=x86_64-pc-windows-gnu
win_check_step() {
  seg_go win-check || return 0
  local sysroot; sysroot=$(rustc --print sysroot 2>/dev/null)
  if [ -z "$sysroot" ] || [ ! -d "$sysroot/lib/rustlib/$win_target" ]; then
    printf '  红   %-16s 本机工具链没装 %s 目标（rustup target add %s）—— 判不了\n' win-check "$win_target" "$win_target"; fails+=(win-check); return
  fi
  step win-check runcargo bash -c '
    (cd src/backend && cargo check --target "$1" -p cc-monitor-backend --lib) && (cd src/frontend/shell && cargo check --target "$1" --workspace --lib)' _ "$win_target"
}
# 便宜的静态格：只读盘上文本，合计十来秒（shellcheck 按核数并起）。名单只住 ci.yml `static-gate` 那个 job 的 GATE_ONLY。
#   编译机上的 shellcheck 照环境声明装（能力 shellcheck）。
#   头一步 map-known：表认识仓里每一条被跟踪的路径（plan.py --unknown 读树况的索引；不认识的路径一改就把快检拖成全量）
static_step() {
  local static
  step map-known python3 "$HERE/gate-affected/plan.py" "$root" --unknown
  static=$(awk '/^  static-gate:/{f=1} f&&/GATE_ONLY:/{sub(/.*GATE_ONLY:[[:space:]]*/,""); print; exit}' .github/workflows/ci.yml 2>/dev/null)
  [ -n "$static" ] || { printf '  红   %-16s ci.yml 里读不到 static-gate 那个 job 的 GATE_ONLY（job 改名了？）\n' static; fails+=(static); return 0; }
  step static run env GATE_ONLY="$static" bash tests/scripts/gate.sh
}
# 开发调度那一棵的线程线测试：判的是整个账号的线程数，编译节点上同账号别的作业搅进来就判不准 ⇒ 只本机的 devsched-line 那一段跑（rest 里门禁的
#   devsched 那一格跳过它们）。跑哪几份照 `tests/devsched/node/thread_cap*.rs` 现列（测试目标名 = 文件名去掉 .rs；门禁照同一组文件现列它跳过的测试名）
devsched_line_step() {
  seg_go devsched-line || return 0
  local f targets=()
  for f in tests/devsched/node/thread_cap*.rs; do [ -f "$f" ] && f=${f##*/} && targets+=(--test "${f%.rs}"); done
  if [ ${#targets[@]} -eq 0 ]; then printf '  红   %-16s tests/devsched/node/ 里没有 thread_cap*.rs —— 判不了\n' devsched-line; fails+=(devsched-line); return; fi
  step devsched-line runcargo bash -c 'cd src/devsched && cargo test -p devsched-node "$@" --offline --no-fail-fast -q' _ "${targets[@]}"
}
# 修剪（见头注）：同组（路径去掉末尾 `-<哈希>`）最新那一份往前 6 小时之外的删掉
prune_step() {
  local t0=$SECONDS victims=() p kb
  # 只跑一段（--only，分段派的一段）只修剪那一段声明的产物目录（seg_build）：别的段可能正在别的目录上编
  local roots=(.build) depth=(-mindepth 3 -maxdepth 4)
  [ -n "$only" ] && [ -n "${seg_build[$only]:-}" ] && { IFS=, read -ra roots <<< "${seg_build[$only]}"; depth=(-mindepth 2 -maxdepth 3); }
  mapfile -t victims < <(find "${roots[@]}" "${depth[@]}" -type d -name incremental 2>/dev/null | while IFS= read -r inc; do
      find "$inc" -mindepth 1 -maxdepth 1 -type d -printf '%T@\t%p\n'
      [ -d "${inc%/incremental}/deps" ] && find "${inc%/incremental}/deps" -maxdepth 1 -type f -perm -u+x ! -name '*.*' -printf '%T@\t%p\n'
      [ -d "${inc%/incremental}/build" ] && find "${inc%/incremental}/build" -mindepth 4 -maxdepth 4 -path '*/out/*' -type f -perm -u+x ! -name '*.*' -printf '%T@\t%p\n'
    done | awk -F '\t' -v win=$((6 * 3600)) '
      { k = $2; sub(/-[^-\/]+$/, "", k)
        # 新布局 <档>/build/<包>/<哈希>/out/<名>-<哈希>：组键去掉中间那两层，跟旧布局一样按「那一档 ＋ 名字」成组
        if (match(k, /\/build\/[^\/]+\/[^\/]+\/out\//)) k = substr(k, 1, RSTART) "build-out/" substr(k, RSTART + RLENGTH)
        t[NR] = $1; p[NR] = $2; g[NR] = k; if (!(k in m) || $1 > m[k]) m[k] = $1 }
      END { for (i = 1; i <= NR; i++) if (t[i] < m[g[i]] - win) print p[i] }')
  if [ ${#victims[@]} -eq 0 ]; then printf '  ok   %-16s 没有同组旧出 6 小时的增量会话与测试二进制\n' prune; return; fi
  kb=$(du -csk "${victims[@]}" 2>/dev/null | tail -1 | cut -f1)
  for p in "${victims[@]}"; do rm -rf -- "$p"; [ -f "$p.d" ] && rm -f -- "$p.d"; done
  printf '  ok   %-16s %ss · 删了 %s 份同组旧出 6 小时的增量会话与测试二进制 · 腾出 %s\n' prune $((SECONDS-t0)) ${#victims[@]} "$(numfmt --to=iec $((${kb:-0} * 1024)))"
}
# 编之前：产物目录（只跑一段 ⇒ 那一段声明的）各档 `incremental/` 下改动时刻早于两天的 `<crate>-<哈希>` 删掉，同组只剩它一份也删
#   （增量副本只增不减：组里换了哈希的旧副本若一直是最新那一份，收尾的修剪留着它）。只删、不关增量编译
prune_old_step() {
  local roots=(.build) depth=(-mindepth 3 -maxdepth 4) old=() kb p
  [ -n "$only" ] && [ -n "${seg_build[$only]:-}" ] && { IFS=, read -ra roots <<< "${seg_build[$only]}"; depth=(-mindepth 2 -maxdepth 3); }
  mapfile -t old < <(find "${roots[@]}" "${depth[@]}" -type d -name incremental 2>/dev/null | while IFS= read -r inc; do
      find "$inc" -mindepth 1 -maxdepth 1 -type d -mmin +2880; done)
  [ ${#old[@]} -eq 0 ] && return
  kb=$(du -csk "${old[@]}" 2>/dev/null | tail -1 | cut -f1)
  for p in "${old[@]}"; do rm -rf -- "$p"; done
  printf '  ok   %-16s 编之前删了 %s 份两天前的增量副本 · 腾出 %s\n' incr-old ${#old[@]} "$(numfmt --to=iec $((${kb:-0} * 1024)))"
}
verdict() {
  prune_step
  times_line
  left=$(ls -A "$ctmp")
  if [ -z "$left" ]; then printf '  ok   %-16s cargo 那几步跑完临时目录是空的\n' tmp-left
  else printf '  红   %-16s cargo 那几步跑完临时目录里留下（建的那一处改成随作用域删）：\n' tmp-left
    printf '%s\n' "$left" | sed 's/^/       /'; fails+=(tmp-left); fi
  strays=$(find /tmp/ -maxdepth 1 -user "$(id -u)" -name 'ccm-[0-9]*' -newer "$box/started" 2>/dev/null | while read -r d; do
    pid=${d#/tmp/ccm-}; case $pid in (*[!0-9]*) continue;; esac
    kill -0 "$pid" 2>/dev/null || echo "$d"; done)
  if [ -z "$strays" ]; then printf '  ok   %-16s /tmp 里没有这一趟跑完留下的 ccm-<pid>\n' tmp-left
  else printf '  红   %-16s /tmp 里留下了建它的进程已不在的 ccm-<pid>（清环境重起本测试二进制改经 test_home::rerun）：\n' tmp-left
    printf '%s\n' "$strays" | sed 's/^/       /'; [[ " ${fails[*]} " == *" tmp-left "* ]] || fails+=(tmp-left); fi
  echo
  echo "  照挑的段：跑了 ${ran[*]:-（无）}；没跑 ${skipped[*]:-（无）}"
  echo "  墙钟 $((SECONDS-t_all))s · 负载 $(cut -d' ' -f1-3 /proc/loadavg 2>/dev/null) · 整趟输出 ${log#"$root"/}"
  if [ ${#fails[@]} -eq 0 ]; then echo "QUICK: OK ${notes[*]:+（${notes[*]}）} —— 可以排队跑门禁"; exit 0; fi
  # 在调度的一趟作业里只跑一段、红了 ⇒ 整份记录夹在两行记号之间印出来：交调度那一处把它写回本机同一个路径（那台的原文不留在那台）
  if [ -n "$only" ] && [ -n "${DEVSCHED_JOB:-}" ]; then
    echo "════ 整份输出起 ${log#"$root"/}"; cat "$log"; echo "════ 整份输出止 ${log#"$root"/}"
  fi
  echo "QUICK: 红 —— ${fails[*]}"; exit 1
}

# 后端那棵整套 --lib；版本号那一条若是唯一红的 ⇒ 记「待打版本号」（worktree-ro 那一段同样认它）
build_id_test=build_id_guard::tests::adding_a_subcommand_forces_a_build_id_bump
backend_step() {
  seg_go backend || return 0
  t0=$SECONDS
  # 只编各包的测试库：带上 bin 与 bench 会让主库再按非测试形编一遍。bin 与 bench 编不编得过由 clippy `--all-targets` 守，
  # bench 的冒烟档（要 spawn 真二进制，进不了库的测试段）由门禁与 CI 的 `cargo test --workspace` 跑。`--workspace` 带上拆出的几个包。
  #   编一回之后照上回的耗时把各测试程序分组并起（test-shards.py；量不到 ⇒ 照旧一回 cargo test）
  out=$(runcargo "${timed[@]}" python3 -I "$HERE/test-shards.py" cargo src/backend .build/quick-check/test-shards-backend.tsv -- -Z unstable-options --report-time 2>&1); rc=$?
  { echo "════ backend（rc=$rc）"; printf '%s\n' "$out"; } >> "$log"
  printf '%s\n' "$out" | cargo_times backend
  n=$(printf '%s\n' "$out" | passed_sum)
  failed=$(printf '%s\n' "$out" | awk '/^failures:$/{f=1; next} f && /^    [A-Za-z0-9_:]+$/{print $1} /^test result:/{f=0}' | sort -u)
  if [ $rc -eq 0 ] && [ "${n:-0}" -gt 0 ]; then printf '  ok   %-16s %ss · %s 条\n' backend $((SECONDS-t0)) "$n"
  elif [ $rc -ne 0 ] && [ "$failed" = "$build_id_test" ]; then
    printf '  待   %-16s %ss · %s 条；子命令集变了，合并时打版本号（不算红）\n' backend $((SECONDS-t0)) "${n:-?}"; notes+=("待打版本号")
  else printf '  红   %-16s %ss\n' backend $((SECONDS-t0))
    red_lines "$out" "FAILED|panicked|^error|error\[E"
    printf '%s\n' "$out" | panics; fails+=(backend); fi
}
shell_step() {
  seg_go shell || return 0
  step shell runcargo "${timed[@]}" python3 -I "$HERE/test-shards.py" cargo src/frontend/shell .build/quick-check/test-shards-shell.tsv -- -Z unstable-options --report-time
}
# node_modules 没装好（新树 · lock 比上回装的新）⇒ npm ci（要 node 的那几步之前）
node_modules_ready() {
  # 判与补都只一份（node-modules-ready.sh，门禁同用）：同一棵树上几段同时跑时一次一个装，后来的等它装完、装好了就不再装
  run env npm_config_cache="$npm_cache" bash "$HERE/node-modules-ready.sh" "$root" >/dev/null 2>&1 && return 0
  printf '  红   %-16s npm ci 失败\n' npm-ci; fails+=(npm-ci); return 1
}
vitest_step() {
  seg_go vitest || return 0
  node_modules_ready || return 0
  # 逐条耗时另存一份（找慢测试时读它）
  step vitest run node_modules/.bin/vitest run ${shard:+--shard="$shard"} --reporter=dot --reporter=json --outputFile.json=.build/quick-check/vitest-times${shard:+-${shard%/*}}.json
}
# 测试不往仓工作树写：tests/scripts/worktree-ro.sh（仓只读挂载 ＋ strace，怎么判只在那一份里）判挑上的那几段；退非 0 都红（判不了不当绿），
#   只一处例外：退 3（没往仓里写、有别的红）而别的红只有版本号那一条 ⇒ 同 backend 记「待打版本号」
worktree_ro_step() {
  local picked t0=$SECONDS out rc others; mapfile -t picked < <(ro_segs)
  if [ ${#picked[@]} -eq 0 ]; then printf '  --   %-16s 不跑：shell · backend · vitest 一段都没挑上\n' worktree-ro; return; fi
  # 不套快检的沙箱家（它在仓的 .build/ 里，只读挂载时是单独挂的一块，测试在家里与别处之间改名就撞 EXDEV、被当成写仓）；脚本自己摘会话变量
  out=$(bash "$HERE/worktree-ro.sh" "${picked[@]}" 2>&1); rc=$?
  { echo "════ worktree-ro（rc=$rc）"; printf '%s\n' "$out"; } >> "$log"
  # 脚本列「别的红」：一行一条、缩进 9 格（「有别的红」那一行之后）
  others=$(printf '%s\n' "$out" | awk '/有别的红/{f=1; next} f && /^         [^ ]/{print $1; next} {f=0}' | sort -u)
  if [ $rc -eq 0 ]; then printf '  ok   %-16s %ss · 没有往仓里写的\n' worktree-ro $((SECONDS-t0))
  elif [ $rc -eq 3 ] && [ "$others" = "$build_id_test" ]; then
    printf '  待   %-16s %ss · 没有往仓里写的；子命令集变了，合并时打版本号（不算红）\n' worktree-ro $((SECONDS-t0)); notes+=("待打版本号")
  else printf '  红   %-16s %ss\n' worktree-ro $((SECONDS-t0))
    printf '%s\n' "$out" | sed 's/^/     /'; fails+=(worktree-ro)
    # 各段的测试输出也进整份记录（在编译机上红了，整份记录随结果回本机，见 verdict）
    local s; for s in "${picked[@]}"; do
      [ -f ".build/worktree-ro/$s.log" ] && { echo "════ worktree-ro $s 的测试输出"; cat ".build/worktree-ro/$s.log"; } >> "$log"
    done; fi
}
# 生成物：这棵树里前面几步现写过的 generated/ 与 HEAD 比，逐份印出（写生成物的是 cargo test：整趟 · rest · shell 收尾各判一次；它要编壳、要 gui，backend 段不带 gui ⇒ 不判）
#   生成物只在合并树里重打、提交（合并分支登在 tree-facts.sh，树况的 merge-tree）：施工树上对不上是常态 ⇒ 逐份印出、记「待合并树重打」，不算红；
#   合并树上对不上、或判不了 ⇒ 红
generated_step() {
  local t0=$SECONDS out rc
  out=$(bash "$HERE/generated-drift.sh" 2>&1); rc=$?
  { echo "════ generated（rc=$rc）"; printf '%s\n' "$out"; } >> "$log"
  if [ $rc -eq 0 ]; then printf '  ok   %-16s %ss · generated/ 与提交的一致\n' generated $((SECONDS-t0))
  elif [ $rc -eq 1 ] && ! [ -s "$facts/merge-tree" ]; then
    printf '  待   %-16s 这几份生成物与提交的不同：生成物只在合并树重打（不在这里提交，不算红）：\n' generated
    printf '%s\n' "$out" | sed 's/^/       /'; notes+=("待合并树重打")
  else printf '  红   %-16s %s\n' generated "$( [ $rc -eq 1 ] && echo '合并树里这几份生成物与 Rust 源不一致（npm run gen:types 重打，一起提交）：' || echo '判不了：')"
    printf '%s\n' "$out" | sed 's/^/       /'; fails+=(generated); fi
}
# rest 里的一步：它那一格（门禁里同名）挑上了才跑。cell_step <格> <step 的参数…>
cell_step() {
  if cell_on "$1"; then shift; step "$@"; else printf '  --   %-16s 不跑：%s\n' "$1" "$skip_why"; fi
}
# 其余各格（重的四段与 static · win-check · devsched-line 之外的）：分段时是 rest 那一段。每一步只在它那一格挑上时跑（clippy 两步另照改到的包）
# 与门禁同名的那几格（排版三棵 · tsc · creds-harden · 开发调度的测试与 clippy）：命令只住 gate.sh，这里把挑上的那几格一并交给它跑一趟
#   （`GATE_ONLY=<挑上的>`；裁决 PARTIAL、退出码 0 = 点到的全绿），不另抄一份。TMPDIR 同 cargo 那几步，收尾照判它是空的。
gate_same_cells=(fmt fmt-backend tsc creds-harden fmt-devsched devsched clippy-devsched)
rest_step() {
  seg_go rest || return 0
  node_modules_ready || return 0
  local c picked=()
  for c in "${gate_same_cells[@]}"; do
    if cell_on "$c"; then picked+=("$c"); else printf '  --   %-16s 不跑：%s\n' "$c" "$skip_why"; fi
  done
  [ ${#picked[@]} -eq 0 ] || step gate-cells run env TMPDIR="$ctmp" GATE_ONLY="${picked[*]}" bash tests/scripts/gate.sh
  clippy_step clippy-backend src/backend 后端那棵 clippy_pkgs
  clippy_step clippy-shell src/frontend/shell 壳那棵 shell_clippy_pkgs
  doc_step
}

echo "快检 $(cut -c1-60 "$facts/head")"
prune_old_step
if [ -n "$only" ]; then
  "${only//-/_}_step"
  # 生成物那一格要编壳（导线上类型）⇒ 只在带 gui 的段尾跑；backend 段不带 gui，不跑（rest 包着 generated 那一格、覆盖得到）
  case "$only" in rest|shell) generated_step ;; esac
  verdict
fi
rest_step
static_step
backend_step
shell_step
win_check_step
vitest_step
worktree_ro_step
mobile_step
generated_step
verdict
