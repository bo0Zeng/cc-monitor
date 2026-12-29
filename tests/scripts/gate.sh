#!/usr/bin/env bash
# 出货前的唯一闸门：各格跑一遍，末尾只吐一行裁决（`GATE: OK` / `GATE: PARTIAL` / `GATE: FAIL …`）。
# 用法：先跑它、看见 `GATE: OK`，再单独提交。它故意不提交任何东西 —— 读数与动作不焊在同一条命令里。
# 跑哪几格以行首的 `run_gate` / `run_gate_sum` / `run_e2e` 与 `if gate_wants <名>` 为准；格数与名单从这一趟现算。
# CI 的 Linux job 调本脚本（`GATE_ONLY=<格>`）；
# 留在 Windows job 里的几步由 `coverage` · `audit` 两格从 `ci.yml` 按步骤名现取原样跑。
# Windows 那一维由 `winchk` · `winchk-backend` · `winlink` 交叉编译盖；真 Windows 上的行为判不了（见 `GATE_BLIND`）。
# 格分进几条「道」（`gate_lane`）：道内一格接一格，道与道同时跑；跑完按本文件里的顺序逐格判、逐格打印。
# ── 派到编译机：`gate.sh --segs` 印开发调度的分段清单（`devsched --segs <(bash tests/scripts/gate.sh --segs)`）─────
# 编译机（开发机以外的那几台）上不跑的格只住下面这一份：weak-net 要 docker · android-device 要 KVM · mobile 要 gradle 与安卓 SDK ·
#   androidbuild 要安卓目标 · muslbuild 要 zig · winchk · winchk-backend · winlink 要 Windows 目标。
#   far 那一段带 `GATE_SKIP=<这几格>`（跳过的照 skip 记、裁决 PARTIAL），near 那一段 `GATE_ONLY=<这几格>`（外面给了 GATE_ONLY 就取交集），
#   申请照能力挑台（安卓 · JDK · KVM · Windows 目标 · zigbuild（musl 静态包）· winlink（Windows 真链接）· docker（weak-net）都报着的可信台），不派开发机本机（本机跑门禁会把进程数与 inotify 实例耗尽）。
#   两段各带申请（核 · 内存 · 能力，调度照它装箱挑台）；near 跑 gradle，命令前带 `GRADLE_OPTS` 限 worker 数。
GATE_REMOTE_SKIP="weak-net android-device mobile androidbuild muslbuild winchk winchk-backend winlink"
if [ "${1:-}" = --segs ]; then
  only=${GATE_ONLY:-}; read -ra want <<< "${only//,/ }"
  read -ra cells <<< "$GATE_REMOTE_SKIP"
  near=()
  for c in "${cells[@]}"; do
    if [ ${#want[@]} -eq 0 ] || [[ " ${want[*]} " == *" $c "* ]]; then near+=("$c"); fi
  done
  far_only=$(IFS=,; echo "${want[*]}"); skip=$(IFS=,; echo "${cells[*]}")
  echo "far cpus=16 mem=16 need=cargo,nodejs,tmuxnew,gui,bwrap,python311 -- env ${far_only:+GATE_ONLY=$far_only }GATE_SKIP=$skip bash tests/scripts/gate.sh"
  [ ${#near[@]} -eq 0 ] || echo "near own cpus=8 mem=8 need=android,jdk,kvm,wingnu,gui,zigbuild,winlink,nodejs,python311,docker -- env GATE_ONLY=$(IFS=,; echo "${near[*]}") GRADLE_OPTS=-Dorg.gradle.workers.max=8 bash tests/scripts/gate.sh"
  exit 0
fi
# ── 起跑之前：整趟换进一层挂载命名空间，`/tmp/tmux-<uid>` 换成这一趟自己的目录 ─────────────
# 后端与不少测试裸调 `tmux`（不带 `-L` / `-S`），会落到缺省 server —— 开发机上那是用户正在用的那台。
# 用挂载而不靠环境变量：这一趟每个进程（含各格的无网沙箱、`env-sandbox` 的内层门禁）看到的都是同一个私有目录。
# 私有目录里先放一台假的缺省 server（一个会话 ＋ 几格已知钩子，`-v` 记下每个客户端），`tmux-default` 那一格判它没人碰。
# CI（`GITHUB_ACTIONS=true`）上不换：runner 上没有用户的 tmux。
gate_tmux_q() { env -i PATH="$PATH" tmux -S "$1" "${@:2}"; }
# 私有 tmux 目录 `$1` 里 `default` 之外还活着的 server：逐台印「名字（pid）」，按它的 socket 关掉（`-S <路径>`，绝不裸 `kill-server`）。
# 两处用：`tmux-default` 那一格判「各格收尾一台不留」；收场删目录之前兜一遍（目录一删 socket 就没了，那几台再也关不掉）。
gate_tmux_reap_left() {
  local t pid
  for t in "$1"/*; do
    [ -S "$t" ] && [ "${t##*/}" != default ] || continue
    pid="$(gate_tmux_q "$t" display -p '#{pid}' 2>/dev/null)" || continue
    printf '  · %s（pid %s）\n' "${t##*/}" "${pid:-?}"
    gate_tmux_q "$t" kill-server 2>/dev/null
  done
}
# 假 server 的快照：pid ＋ 全局钩子 ＋ 会话 ＋ 那个会话自己的选项与钩子（一个客户端连一次）。
gate_tmux_snap() {
  gate_tmux_q "$1" display -p '#{pid}' \; show-hooks -g \; list-sessions -F '#{session_name}' \
    \; show-options -t gate-fake \; show-hooks -t gate-fake 2>&1
}
# 换的是 `/tmp/tmux-<uid>`：`TMUX_TMPDIR` 一有值，裸调的 tmux 就去它指的那里找 server、绕开这一层。
unset TMUX_TMPDIR
if [ -z "${GATE_TMUX_HOME:-}" ] && [ "${GITHUB_ACTIONS:-}" != true ]; then
  command -v bwrap >/dev/null 2>&1 || { echo "GATE: FAIL —— 这台机器上没有 bwrap（装 bubblewrap）：换不了 tmux 目录，不许裸跑（测试会落到用户默认的 tmux 上）"; exit 2; }
  gate_tmux_uid="$(id -u)"
  gate_tmux_home="$(mktemp -d "${TMPDIR:-/tmp}/gate-tmux.XXXXXX")" || exit 2
  mkdir -p "$gate_tmux_home.log"
  # 挂载点要先在：宿主上还没有 `/tmp/tmux-<uid>` 时照 tmux 自己的样子建（0700），别让 bwrap 建出一个 tmux 不认的。
  [ -d "/tmp/tmux-$gate_tmux_uid" ] || mkdir -m 700 "/tmp/tmux-$gate_tmux_uid"
  ( cd "$gate_tmux_home.log" && gate_tmux_q "$gate_tmux_home/default" -v -f /dev/null \
      new-session -d -s gate-fake 'sleep 2147483647' \
      \; set-hook -g 'session-created[3]' 'run-shell -b true' \
      \; set-hook -g 'session-closed[3]' 'run-shell -b true' \
      \; set-hook -g 'session-renamed[3]' 'run-shell -b true' \
      \; set-hook -g 'session-closed[60]' "run-shell -b \"'$gate_tmux_home.log/none/ccm' -- --tmux-notify 1 1\"" ) \
    || { echo "GATE: FAIL —— 起不来假的默认 tmux server"; rm -rf -- "$gate_tmux_home" "$gate_tmux_home.log"; exit 2; }
  gate_tmux_snap "$gate_tmux_home/default" > "$gate_tmux_home.log/base"
  gate_tmux_pid="$(head -1 "$gate_tmux_home.log/base")"
  # 挂载那一层由一个占位进程撑着，门禁本体用 nsenter 进去跑：直接当 bwrap 的子进程跑的话，AppArmor
  #（`unpriv_bwrap`）不许它再建命名空间，各格的无网沙箱就起不来了。
  bwrap --dev-bind / / --bind "$gate_tmux_home" "/tmp/tmux-$gate_tmux_uid" --die-with-parent -- \
    sh -c 'echo $$ > "$1"; exec sleep infinity' _ "$gate_tmux_home.log/hold" </dev/null >/dev/null 2>&1 &
  for _ in $(seq 1 50); do [ -s "$gate_tmux_home.log/hold" ] && break; sleep 0.1; done
  gate_tmux_hold="$(cat "$gate_tmux_home.log/hold" 2>/dev/null)"
  trap 'gate_tmux_reap_left "$gate_tmux_home" >/dev/null; kill ${gate_tmux_hold:+"$gate_tmux_hold"} "$gate_tmux_pid" 2>/dev/null; rm -rf -- "$gate_tmux_home" "$gate_tmux_home.log"' EXIT
  [ -n "$gate_tmux_hold" ] || { echo "GATE: FAIL —— 撑挂载那一层的占位进程起不来（bwrap）"; exit 2; }
  nsenter -t "$gate_tmux_hold" -U -m --preserve-credentials -- env GATE_TMUX_HOME="$gate_tmux_home" \
    bash -c 'cd -- "$1" && shift && exec bash "$@"' _ "$PWD" "$0" "$@"
  exit $?
fi
if [ -n "${GATE_TMUX_HOME:-}" ] && [ "$(stat -c %d:%i "/tmp/tmux-$(id -u)/default" 2>/dev/null)" != "$(stat -c %d:%i "$GATE_TMUX_HOME/default" 2>/dev/null)" ]; then
  echo "GATE: FAIL —— GATE_TMUX_HOME=$GATE_TMUX_HOME 在，而 /tmp/tmux-$(id -u)/default 不是它那台假 server：tmux 目录没换成，不跑"
  exit 2
fi

# ── 换进挂载之后第一件事：无条件摘掉从开发机会话继承来的环境变量（表在同目录 `session-vars`，全仓只那一张）─────────────────
# 那几样是外面那个会话的状态（指真 `~/.cc-monitor`、真端口、真账号），测试一继承就会动到真东西。只印名字，不印值（里面有令牌）。
gate_scrubbed=()
for gate_v in $(bash "$(dirname "$0")/session-scrub.sh" --list) ; do gate_scrubbed+=("$gate_v"); unset "$gate_v"; done
unset gate_v
# 摘完之后带上「这是一次沙箱跑」的标记（`relay_route_core::SANDBOX_ENV`）：门禁里起的常驻后端若要占本账号真家目录里的门牌就拒绝起。
export CCM_SANDBOX=1
set -uo pipefail

# 仓根 = 本脚本的上两级（`tests/scripts/gate.sh` ⇒ `../..`）。
cd "$(dirname "$0")/../.." || exit 2
# 树况（tests/scripts/tree-facts.sh）：作业外起的这一趟（CI · 经 heavy.sh）在本机问 git 写好；派到编译机的那一段（作业里，那里没有 .git）只读
bash tests/scripts/tree-facts.sh >/dev/null || exit 2
fails=()
printf '  ·    %-14s %s\n' "环境" "摘掉了 ${#gate_scrubbed[@]} 个从开发机会话继承来的变量：${gate_scrubbed[*]:-（一个都没有）}"

# ── 无网沙箱：会起后端 / ccm / tmux 的格，测试进程跑在新网络命名空间里（`bwrap --unshare-net`）─────
# 开发机回环上住着用户真在跑的服务（中转口、常驻后端的监听口），测试退到默认口就会连上它们。
# GitHub Actions 上不包（runner 一次性）；其余一律包，bwrap 不在或起不来 ⇒ 要包的格全红并说原因，不退回裸跑。
# 包的格：每一套 e2e · `cargo` · `backend`。`env-sandbox` 由它的内层门禁去包；`weak-net` 在 docker 里自己造网。
GATE_NONET=(bwrap --dev-bind / / --proc /proc --unshare-net --die-with-parent --)
GATE_NONET_WHY=""
if [ "${GITHUB_ACTIONS:-}" = true ]; then
  GATE_NONET=()
  printf '  ·    %-14s %s\n' "无网沙箱" "不包（GITHUB_ACTIONS=true：CI runner 上没有用户的服务）"
elif ! command -v bwrap >/dev/null 2>&1; then
  GATE_NONET_WHY="这台机器上没有 bwrap（装 bubblewrap）"
elif ! gate_v="$("${GATE_NONET[@]}" true 2>&1)"; then
  GATE_NONET_WHY="bwrap 起不来新网络命名空间：${gate_v}"
fi
unset gate_v
if [ -n "$GATE_NONET_WHY" ]; then
  printf '  ·    %-14s %s\n' "无网沙箱" "用不了 —— ${GATE_NONET_WHY}；要包的格一律判红"
elif [ "${#GATE_NONET[@]}" -gt 0 ]; then
  printf '  ·    %-14s %s\n' "无网沙箱" "e2e · cargo · backend 跑在新网络命名空间里（bwrap --unshare-net），连不到这台机器上的任何口"
fi
if [ -n "${GATE_TMUX_HOME:-}" ]; then
  printf '  ·    %-14s %s\n' "tmux 目录" "整趟看到的 /tmp/tmux-$(id -u) 是这一趟自己的（$GATE_TMUX_HOME），缺省 server 是一台假的"
else
  printf '  ·    %-14s %s\n' "tmux 目录" "不换（GITHUB_ACTIONS=true：runner 上没有用户的 tmux）"
fi
# 在无网沙箱里跑一条命令；沙箱用不了时不跑，印原因、退非零。
gate_nonet() {
  if [ -n "$GATE_NONET_WHY" ]; then
    printf '无网沙箱用不了 —— %s。这一格会起后端 / ccm / tmux，本机不许裸跑（会连上开发机上真在跑的服务）\n' "$GATE_NONET_WHY"
    return 125
  fi
  ${GATE_NONET[@]+"${GATE_NONET[@]}"} "$@"
}
# cargo 的测试格：先在沙箱外把测试编出来（缺依赖时下载要网），再进沙箱跑。`$1` 是 cargo 工程目录，其余原样给 `cargo test`。
gate_cargo_test_nonet() {
  local dir="$1" out rc
  shift
  [ -z "$GATE_NONET_WHY" ] || { gate_nonet; return; }
  out="$(cd "$dir" && gate_yield cargo test --no-run "$@" 2>&1)"; rc=$?   # 编那一半不按墙钟判 ⇒ 让路
  if [ "$rc" -ne 0 ]; then printf '%s\n' "$out"; return "$rc"; fi
  gate_nonet bash -c 'cd "$1" && shift && cargo test "$@" 2>&1' _ "$dir" "$@"
}
# e2e 那几套：无网沙箱里再换一个这一套自己的 `/tmp`（几套写死了 `/tmp/e2e-remote` 之类的目录，同时跑会互相踩），
# 这一趟的 tmux 目录绑回 `/tmp/tmux-<uid>`（私有 socket 照旧落在那里，裸调 `tmux` 的照旧连到假的缺省 server）。
# 没换 tmux 目录（CI）时退回 `gate_nonet`：那时也不并跑。
gate_nonet_e2e() {
  local t rc
  if [ -n "$GATE_NONET_WHY" ] || [ "${#GATE_NONET[@]}" -eq 0 ] || [ -z "${GATE_TMUX_HOME:-}" ]; then
    gate_nonet "$@"; return
  fi
  t="$(mktemp -d "$GATE_CELL_DIR/tmp.XXXXXX")" || return 1
  "${GATE_NONET[@]:0:${#GATE_NONET[@]}-1}" --bind "$t" /tmp --bind "$GATE_TMUX_HOME" "/tmp/tmux-$(id -u)" -- "$@"
  rc=$?
  rm -rf -- "$t"
  return "$rc"
}

# ── `GATE_ONLY` 子集 ─────────────────────────────────────────────────────
# 裁决从这一趟现算：真判过的格（`GATE_RAN`）· 被挡掉的格（`GATE_SKIPPED`）；不落盘。
# `GATE_ONLY`：空格分隔的格名（e2e 用套件短名，或组名 `e2e`），只跑那几格。
#   ① 名字不是盘上的格 ⇒ 红；② 跳过的格逐个印出；③ 跳过了一格裁决就是 `GATE: PARTIAL` —— `GATE: OK` 只表示每格都跑过；
#   ④ 自检探针不受它影响（`gate_selftest*` 里 `local GATE_PROBE=1`，动态作用域）。探针跑在 `$( )` 里，进不了那两张表。
GATE_ONLY="${GATE_ONLY:-}"; GATE_ONLY="${GATE_ONLY//,/ }"
# `GATE_SKIP`：空格或逗号分隔的格名，这一趟不跑（照 skip 记，裁决因此 PARTIAL）；派到编译机的那一段带它（见上面 `--segs`）
GATE_SKIP="${GATE_SKIP:-}"; GATE_SKIP="${GATE_SKIP//,/ }"
# 要 node_modules 的那几格（tsc · npm · coverage · mobile：手机包的屏幕一格要从里面拷 noVNC 查看器）这一趟有一格要跑 ⇒ 先补（新树 · 送去编译机的树都不带它）；补法只一份，快检同用。
gate_needs_node_modules() {
  local c
  for c in tsc npm coverage mobile; do
    if [ -n "$GATE_ONLY" ]; then case " $GATE_ONLY " in *" $c "*) ;; *) continue ;; esac; fi
    case " $GATE_SKIP " in *" $c "*) continue ;; esac
    return 0
  done
  return 1
}
if gate_needs_node_modules && ! bash tests/scripts/node-modules-ready.sh "$PWD"; then
  echo "  ·    node_modules 补不上（npm ci 没成，原文见上）⇒ tsc · npm · coverage · mobile 照跑，会红在找不到工具上"
fi
GATE_DECLARED=()   # 盘上声明过的格（短名，现算）
GATE_GROUPS=()     # 盘上声明过的组名（`GATE_ONLY` 里写组名 = 点名组里每一格；今天只有 `e2e`）
GATE_RAN=()        # 这一趟**命令真的执行过并被判过**的格（规范名，现算）
GATE_SKIPPED=()    # 这一趟被 GATE_ONLY 挡掉的格（短名，现算）
declare -A GATE_MS=()   # 这一趟每格的墙钟（毫秒，规范名 → 数），进墙钟那一行
GATE_WIN=()        # 这一趟每格的起止（`<起 ms> <止 ms> <规范名>`）：`tmux-default` 拿它说外来连接出在哪一格
GATE_PREP_MS=0          # e2e 前置那一趟 cargo build 的墙钟（不是格，单记）
# 这一趟现发现的「跑了却没判到」（`键|说明`，判的那半往里加）：e2e 套件收尾记的 SKIP=k · JUnit 报告里记成跳过的条数。
#   绿行上的条数已经不含它们；裁决那一段跟射程一起印出来（`gate_print_blind`），不让「跳过」悄悄算成「过了」。
GATE_BLIND_RUN=()
# e2e 那几套跑的后端二进制：前置那一趟编完当场留的那一份（`gate_exec_prep`；`ccm-shim.sh` 照它）。住仓里 `.build/`：无网沙箱换了 `/tmp`。
export CCM_E2E_BACKEND_BIN="$PWD/.build/e2e-backend/cc-monitor-backend"
GATE_T0=""              # 整趟起点，下面定义完 `gate_now_ms` 就取

# 现在的毫秒数（`EPOCHREALTIME` 是微秒精度；去掉小数点那一位，与 locale 的小数点写法无关）。
gate_now_ms() { local t="${EPOCHREALTIME//[!0-9]/}"; printf '%s' "$(( t / 1000 ))"; }
gate_fmt_ms() { printf '%d.%d 秒' "$(( $1 / 1000 ))" "$(( $1 % 1000 / 100 ))"; }
GATE_T0="$(gate_now_ms)"
# 一格判完：记进 `GATE_RAN`，墙钟记进 `GATE_MS`。`$2` / `$3` 是这一格跑的那半的起止（`gate_now_ms`）。
gate_ran() { GATE_RAN+=("$1"); GATE_MS["$1"]=$(( $3 - $2 )); GATE_WIN+=("$2 $3 $1"); }
gate_took() { gate_fmt_ms "${GATE_MS[$1]:-0}"; }

# ── 道：并发跑的那一层 ─────────────────────────────────────────────────────────
# `gate_lane <道> [after <格>…]`：往下的格排进这条道；`after` 只许点本行之前已声明的格（道与道之间因此不会互等成环），
#   被 `GATE_ONLY` 挡掉的不等。`gate_lanes_run`：各道同时起跑、等齐，再按格在本文件里的顺序逐格判。
# 每格分「跑」与「判」两半：跑的那半把输出、退出码、起止写进这一格自己的文件（并发输出不交错），
#   判的那半在本进程里读回来做判定、记进 `GATE_RAN`。不排进道时（自检探针 · `GATE_SERIAL=1` · 没有无网沙箱，CI 即如此）跑完立刻判。
# 并发靠的独立资源：每格一个网络命名空间 · e2e 每套一个 `/tmp`（`gate_nonet_e2e`）· 两棵 Rust 各一把 target 锁（同一棵的格同一条道）。
# 机器忙（一分钟负载 > 核数 × 0.6）时并行门禁会把按墙钟判的测试挤到超时 ⇒ 这一趟串跑；调用方设了 `GATE_SERIAL` 就照它。
#   判定住这个文件里：原先写在 gate-affected.sh 交给 heavy.sh 的 `bash -c '…'` 里，systemd scope 先把 `$load` 展开成空串，从没生效过。
#   `GATE_LOADAVG` · `GATE_CORES` 只给判据换负载文件与核数。
gate_serial_by_load() {
  [ -n "${GATE_SERIAL:-}" ] && return 0
  local load cores
  load="$(cut -d' ' -f1 "${GATE_LOADAVG:-/proc/loadavg}" 2>/dev/null)" || return 0
  cores="${GATE_CORES:-$(nproc 2>/dev/null || echo 1)}"
  if [ -n "$load" ] && awk -v l="$load" -v c="$cores" 'BEGIN{exit !(l > c*0.6)}'; then
    echo "gate: 负载 $load（${cores} 核）⇒ 这一趟串跑"
    GATE_SERIAL=1
  fi
}
gate_serial_by_load
GATE_PAR=0
if [ "${GATE_SERIAL:-0}" != 1 ] && [ -z "$GATE_NONET_WHY" ] && [ "${#GATE_NONET[@]}" -gt 0 ] && [ -n "${GATE_TMUX_HOME:-}" ]; then
  GATE_PAR=1
  printf '  ·    %-14s %s\n' "并行" "格按道并发跑（道内串、道间并）；每格输出写它自己的文件，跑完按本文件顺序逐格判"
else
  printf '  ·    %-14s %s\n' "并行" "不并（GATE_SERIAL=1 或没有无网沙箱 / 私有 tmux 目录）：逐格跑完立刻判"
fi
GATE_CELL_DIR="$(mktemp -d "${TMPDIR:-/tmp}/gate-cells.XXXXXX")" || { echo "GATE: FAIL —— 建不了各格的输出目录"; exit 2; }

# ── 机器忙时谁让路（10-08）──────────────────────────────────────────────────
# 拿锁那一刻看一次负载（`gate-affected.sh`）管不住跑起来之后才涨上来的负载 ⇒ 门禁自己分两手：
#
# ① **整套 vitest 分核**：`npm` 与 `coverage` 两格在两条道里同时各起一整套 vitest，各按默认（核数 − 1）起 worker
#    ⇒ 合起来近两倍核数，再叠 Rust 与 e2e，按墙钟判的用例被挤过期限。并跑时每格只拿「核数 ÷ 格数」个 worker
#    （经 `GATE_VITEST_WORKERS` 交给 `vitest.config.ts` 的 `maxWorkers`；CI 与平时不设这个变量，照 vitest 默认）。
#    不并跑时一次只有一格在跑，拿满核数。判据：`tests/frontend/ui/gate-vitest-workers.vitest.ts`（两格合起来不超过核数）。
# >>> vitest 分核
GATE_VITEST_CELLS=(npm coverage)
if [ "$GATE_PAR" = 1 ]; then GATE_VITEST_EACH=$(( $(nproc) / ${#GATE_VITEST_CELLS[@]} )); else GATE_VITEST_EACH=$(nproc); fi
[ "$GATE_VITEST_EACH" -ge 1 ] || GATE_VITEST_EACH=1
# <<< vitest 分核
gate_vitest_share() { ( export GATE_VITEST_WORKERS="$GATE_VITEST_EACH"; "$@" ); }
#
# ② **不按墙钟判的格让路**（`nice -n 10`：负载涨上来时 CPU 先给按墙钟判的那些）：
#    · 按墙钟判（有期限、超时即红 ⇒ 普通优先级）—— `npm` · `coverage`（vitest 每条有期限）· `cargo` · `creds-harden` · `backend`
#      · `rotation-500`（沙箱里的策略每判有墙钟兜底）
#      · `comm-boundary` · `test-tiers`（`cargo test` 里有带期限 / 等待上限的用例；这两格的 `cargo test --no-run` 那一半让路，
#      见 `gate_cargo_test_nonet`）· `ccbus-twophase`（真跑、带等待上限）· e2e 各套 · `env-sandbox` · `weak-net`
#      · `mobile`（手机端的 JVM 单测里有带等待上限的进程与协程用例）· `android-device`（模拟器上的设备测，带等待上限）；
#    · 不按墙钟判（只看编得过 / 诊断零条 / 盘上文本 / 两份对得上 ⇒ 让路）—— 编译类 `deadcode` · `deadcode-backend` · `clippy`
#      · `clippy-backend` · `appbuild` · `shotsshell` · `winchk` · `winchk-backend` · `winlink` · `muslbuild` · `androidbuild` · `tsc` · e2e 前置那趟 `cargo build`（`e2e-prep`）；
#      读文本类 `worktree-clean` · `shellcheck` · `e2e-smoke` · `release-gate` · `platform`
#      · `fmt` · `fmt-backend` · `audit` · `dep-advisories` · `generated` · `tmux-default`。
#    两张表与盘上的格两向相等（同一个判据文件钉）：新加一格就得在这里归一边。
GATE_WALL_CELLS=" npm coverage cargo creds-harden backend devsched rotation-500 comm-boundary test-tiers ccbus-twophase e2e env-sandbox weak-net mobile android-device "
GATE_YIELD_CELLS=" deadcode deadcode-backend clippy clippy-backend clippy-devsched appbuild shotsshell winchk winchk-backend winlink muslbuild androidbuild tsc e2e-prep worktree-clean shellcheck e2e-smoke release-gate platform fmt fmt-backend fmt-devsched audit dep-advisories generated tmux-default "
gate_yields() { case "$GATE_YIELD_CELLS" in *" $1 "*) return 0 ;; esac; return 1; }
# 只降调它所在的那个子 shell（`$BASHPID`）及其往后起的子进程；调用方负责把它放进子 shell 里。
gate_yield() { renice -n 10 -p "$BASHPID" >/dev/null 2>&1 || true; "$@"; }
GATE_LANE=""              # 现在往哪条道里排（空 = 不排）
GATE_LANES=()             # 道名，按声明顺序
GATE_LANE_PIDS=()         # 起跑后各道的 pid（中断时按 pid 收）
declare -A GATE_LANE_WAIT=()   # 道名 → 起跑前要等的格（序号，空格分隔）
GATE_STEPS=(e2e-prep)     # 不是格、但可以被 `after` 点名的步骤
GATE_Q=()                 # 排进道里、还没判的格（序号）
GATE_Q_N=0
GATE_Q_NAME=() GATE_Q_LANE=() GATE_Q_EXEC=() GATE_Q_JUDGE=()
GATE_K=""                 # 当前这一格的文件前缀（跑与判两半都读它）

# 收掉一棵进程树（只按 pid，不按名字）。
gate_kill_tree() {
  local c
  for c in $(ps -o pid= --ppid "$1" 2>/dev/null); do gate_kill_tree "$c"; done
  kill "$1" 2>/dev/null
}
gate_par_stop() {
  local p
  for p in ${GATE_LANE_PIDS[@]+"${GATE_LANE_PIDS[@]}"}; do gate_kill_tree "$p"; done
}
trap 'gate_par_stop; rm -rf -- "$GATE_CELL_DIR"' EXIT
trap 'echo "GATE: FAIL —— 被中断"; exit 130' INT TERM

gate_lane() {
  local lane="$1" dep i hit w="" known d
  shift
  if [ "${1:-}" = after ]; then shift; fi
  for dep in "$@"; do
    hit=""
    for ((i = 0; i < GATE_Q_N; i++)); do
      if [ "${GATE_Q_NAME[i]:-}" = "$dep" ]; then hit="$i"; fi
    done
    if [ -n "$hit" ]; then w="$w $hit"; continue; fi
    known=0
    for d in ${GATE_DECLARED[@]+"${GATE_DECLARED[@]}"} "${GATE_STEPS[@]}"; do
      if [ "$d" = "$dep" ]; then known=1; break; fi
    done
    if [ "$known" -ne 1 ]; then
      fails+=("gate_lane $lane（after 点名的 \`$dep\` 在本行之前没有声明过 —— 这条道等不到它，按红记）")
    fi
  done
  GATE_LANE="$lane"
  GATE_LANES+=("$lane")
  GATE_LANE_WAIT[$lane]="$w"
}

# 一格：`$1` 道依赖里认的短名 · `$2` 跑的那半 · `$3` 判的那半（都是 `printf %q` 拼好的命令串，读 `$GATE_K`）。
gate_cell() {
  local i="$GATE_Q_N"
  GATE_Q_N=$((i + 1))
  GATE_Q_NAME[i]="$1"
  if [ "$GATE_PAR" = 1 ] && [ -n "$GATE_LANE" ] && [ "${GATE_PROBE:-0}" != 1 ]; then
    GATE_Q+=("$i"); GATE_Q_LANE[i]="$GATE_LANE"; GATE_Q_EXEC[i]="$2"; GATE_Q_JUDGE[i]="$3"
    return 0
  fi
  GATE_K="$GATE_CELL_DIR/c$i-$BASHPID"
  eval "$2"
  eval "$3"
}

# 跑的那半：起止 ＋ 退出码 ＋ stdout/stderr 合在一个文件里。命令跑在子 shell 里（与命令替换同样隔离 `exit`）。
gate_exec_cmd() {
  gate_now_ms > "$GATE_K.t0"
  ( "$@" ) > "$GATE_K.out" 2>&1
  printf '%s' "$?" > "$GATE_K.rc"
  gate_now_ms > "$GATE_K.t1"
}
# 判的那半先读回来；跑的那半没留下退出码（它那条道半路死了）⇒ 这一格不算跑过，按红记。
gate_cell_read() {
  if [ ! -s "$GATE_K.rc" ] || [ ! -s "$GATE_K.t1" ]; then
    fails+=("$1（跑的那半没留下退出码与止点 —— 它那条道半路死了，这一格判不了，按红记）")
    return 1
  fi
  GATE_C_OUT="$(cat "$GATE_K.out" 2>/dev/null)"
  GATE_C_RC="$(cat "$GATE_K.rc")"
  GATE_C_T0="$(cat "$GATE_K.t0")"
  GATE_C_T1="$(cat "$GATE_K.t1")"
}

gate_lanes_run() {
  local lane i w pid line="" n waits
  local -A lane_pid=()
  GATE_LANE=""
  [ "${#GATE_Q[@]}" -gt 0 ] || return 0
  for lane in "${GATE_LANES[@]}"; do
    n=0
    for i in "${GATE_Q[@]}"; do if [ "${GATE_Q_LANE[i]}" = "$lane" ]; then n=$((n + 1)); fi; done
    [ "$n" -gt 0 ] || continue
    line="${line:+$line · }$lane（$n）"
    # 要等的格住的那条道已先起跑；那条道死了就不再等（等的那格判时按红记）。
    waits=""
    for w in ${GATE_LANE_WAIT[$lane]}; do waits="$waits $w:${lane_pid[${GATE_Q_LANE[w]}]:-0}"; done
    (
      for w in $waits; do
        until [ -e "$GATE_CELL_DIR/c${w%%:*}.done" ]; do
          kill -0 "${w#*:}" 2>/dev/null || break
          sleep 0.2
        done
      done
      for i in "${GATE_Q[@]}"; do
        [ "${GATE_Q_LANE[i]}" = "$lane" ] || continue
        GATE_K="$GATE_CELL_DIR/c$i"
        eval "${GATE_Q_EXEC[i]}"
        : > "$GATE_K.done"
      done
    ) </dev/null &
    pid=$!
    lane_pid[$lane]="$pid"
    GATE_LANE_PIDS+=("$pid")
  done
  printf '  ·    %-14s %s\n' "并行" "${#GATE_LANE_PIDS[@]} 条道同时起跑：$line"
  wait "${GATE_LANE_PIDS[@]}"
  GATE_LANE_PIDS=()
  for i in "${GATE_Q[@]}"; do
    GATE_K="$GATE_CELL_DIR/c$i"
    eval "${GATE_Q_JUDGE[i]}"
  done
  GATE_Q=()
}

# 这一格这一趟要不要跑。返回 0 = 跑。`$2`（可选）是它所在的组名。
# ⚠ 副作用：把短名记进 `GATE_DECLARED`、组名记进 `GATE_GROUPS`。
gate_wants() {
  if [ "${GATE_PROBE:-0}" = 1 ]; then return 0; fi
  GATE_DECLARED+=("$1")
  if [ -n "${2:-}" ]; then GATE_GROUPS+=("$2"); fi
  if [ -n "$GATE_ONLY" ]; then
    local hit=0
    case " $GATE_ONLY " in *" $1 "*) hit=1 ;; esac
    if [ -n "${2:-}" ]; then case " $GATE_ONLY " in *" $2 "*) hit=1 ;; esac; fi
    if [ "$hit" = 0 ]; then
      GATE_SKIPPED+=("$1")
      printf '  skip %-14s %s\n' "$1" "GATE_ONLY 没点它 ⇒ 这一格这一趟**没判**（裁决行因此不许是 GATE: OK）"
      return 1
    fi
  fi
  case " $GATE_SKIP " in
    *" $1 "*)
      GATE_SKIPPED+=("$1")
      printf '  skip %-14s %s\n' "$1" "GATE_SKIP 点了它 ⇒ 这一格这一趟**没判**（另一段补：GATE_ONLY=$1）"
      return 1 ;;
  esac
  return 0
}

# `GATE_ONLY` 里每一个名字都得是盘上真有的格 —— 拼错是**红**，不是「少跑一格」。
gate_check_only() {
  if [ -z "$GATE_ONLY" ]; then return 0; fi
  local tok d known
  for tok in $GATE_ONLY; do
    known=0
    for d in ${GATE_DECLARED[@]+"${GATE_DECLARED[@]}"} ${GATE_GROUPS[@]+"${GATE_GROUPS[@]}"}; do
      if [ "$tok" = "$d" ]; then known=1; break; fi
    done
    if [ "$known" -ne 1 ]; then
      fails+=("GATE_ONLY 里的 \`$tok\` 不是盘上任何一格的名字 —— \
拼错一个字就等于**静默少跑一格**，而少跑与跑过在终端上一模一样 ⇒ 一律按红记。\
盘上现打这几格（短名）：${GATE_DECLARED[*]}")
    fi
  done
}

# ── 失败诊断：红的那一格自带「为什么红」 ────────────────────────────────
# 同一个退出码装着几件事（cargo 的 101：测试红 · 编译错 · 被 OOM 杀 · 环境不满足），只有输出分得开。印三段：
#   ① 关键行：匹配 `GATE_DIAG_PAT` 的行（`-A1` 带一行下文），封顶 `GATE_DIAG_KEY` 行。模式按形状选：cargo 的 `error…`
#      （被信号杀也走它）· panic 落点 · `failures:` · `test result: FAILED` · 正在跑的测试二进制（被杀时说明死在哪个包）·
#      npm 两代前缀 · `::error::` · bash e2e 的失败行 · `cargo fmt --check` 的 `Diff in` · Gradle 的 `* What went wrong` 与 `Caused by:`
#      （Gradle 要带 `--stacktrace` 才印 `Caused by:`；只有一句「A failure occurred while executing …」时原因全在它里面）。
#   ② 原文尾部 `GATE_DIAG_TAIL` 行，恒印：模式表天生会漏，这一段保证任何形状都不会印出零个字。
#   ③ 输出不到 `GATE_DIAG_WHOLE` 行 ⇒ 全印。
# 每行加 `  | ` 前缀：被测输出里自己打的 `GATE: OK` / `  ok   ` 混不进本脚本的裁决面。
GATE_DIAG_KEY="${GATE_DIAG_KEY:-40}"
GATE_DIAG_TAIL="${GATE_DIAG_TAIL:-30}"
GATE_DIAG_WHOLE="${GATE_DIAG_WHOLE:-60}"
GATE_DIAG_PAT='^(error|npm error|npm ERR!|thread .+ panicked|failures:|test result: FAILED|::error::|Diff in |\* What went wrong|Caused by: )|^[[:space:]]*(FAIL|BROKEN|Running|×|✗)'

# ①段匹配之前先去色：vitest 在非 TTY 下照样上色，行首是 `ESC[41m`，`^[[:space:]]*FAIL` 匹配不上。
# 只去 CSI（`ESC [ … 字母`），只喂给 grep；②③段仍原样印 `$out`。
gate_decolor() { sed $'s/\033\\[[0-9;:?]*[a-zA-Z]//g'; }

gate_diag() {
  local name="$1"; local out="$2"
  local total key
  # 「输出为空」本身就是一条读数，不许静默 —— **被信号杀掉那一形长这样**。
  if [ -z "$out" ]; then
    printf '  ---- %s 诊断：被测命令 stdout+stderr **一个字都没有**（退出码非零而输出为空——多半是被信号杀掉，如 OOM）\n' "$name"
    return 0
  fi
  total="$(printf '%s\n' "$out" | wc -l)"
  if [ "$total" -le "$GATE_DIAG_WHOLE" ]; then
    printf '  ---- %s 失败原文（全 %s 行）----\n' "$name" "$total"
    printf '%s\n' "$out" | sed 's/^/  | /'
    printf '  ---- %s 诊断完 ----\n' "$name"
    return 0
  fi
  # 去色只加在①这一条管道上；②拿的仍是 `$out` 原样。
  key="$(printf '%s\n' "$out" | gate_decolor | grep -E -A1 "$GATE_DIAG_PAT" | grep -v '^--$' | head -n "$GATE_DIAG_KEY")"
  if [ -n "$key" ]; then
    printf '  ---- %s 关键行（%s 行输出里匹配到的，封顶 %s 行）----\n' "$name" "$total" "$GATE_DIAG_KEY"
    printf '%s\n' "$key" | sed 's/^/  | /'
  else
    printf '  ---- %s 关键行：一条都没匹配上（共 %s 行）—— 模式表漏了这一形，只看下面的尾部\n' "$name" "$total"
  fi
  printf '  ---- %s 原文尾部 %s 行（共 %s 行）----\n' "$name" "$GATE_DIAG_TAIL" "$total"
  printf '%s\n' "$out" | tail -n "$GATE_DIAG_TAIL" | sed 's/^/  | /'
  printf '  ---- %s 诊断完 ----\n' "$name"
}

# 单包的那一格：退出码 0 ＋ 输出里 `N passed` 的最大值 > 0 才绿。
# `$2` 是这个数的分母，跟绿行一起印：几个套件串起来时最大值只是其中一套的数，一行读数要说清它数的是什么。
run_gate() {
  local name="$1"; local denom="$2"; shift 2
  gate_wants "$name" || return 0
  local ex ju
  if gate_yields "$name"; then printf -v ex '%q ' gate_exec_cmd gate_yield "$@"; else printf -v ex '%q ' gate_exec_cmd "$@"; fi
  printf -v ju '%q ' gate_judge_gate "$name" "$denom"
  gate_cell "$name" "$ex" "$ju"
}
gate_judge_gate() {
  local name="$1" denom="$2" out rc
  gate_cell_read "$name" || return 0
  out="$GATE_C_OUT"; rc="$GATE_C_RC"
  # 记在命令执行完之后：`GATE_RAN` 的意思是「真跑过并被判过」，不是「被点到过」。
  gate_ran "$name" "$GATE_C_T0" "$GATE_C_T1"
  # rc=0 不等于绿（`0 passed` 也是 rc=0）：退出码与读数里的数两条都判。
  local n
  n="$(printf '%s' "$out" | grep -oE '([0-9]+) (passed|个测试)' | grep -oE '[0-9]+' | sort -rn | head -1)"
  if [ "$rc" -ne 0 ]; then
    fails+=("$name（退出码 $rc）")
    gate_diag "$name" "$out"
  elif [ -z "$n" ] || [ "$n" -eq 0 ]; then
    fails+=("$name（读数是 ${n:-<找不到>} —— 0 passed 不是绿）")
    gate_diag "$name" "$out"
  else
    # 这一格自己的追加判定（有就调）：`gate_after_<格名> <输出>`，红了往 fails 里加一条，绿行就不印
    local before="${#fails[@]}" sk
    if declare -F "gate_after_$name" >/dev/null; then "gate_after_$name" "$out"; fi
    [ "${#fails[@]}" -eq "$before" ] || return 0
    printf '  ok   %-14s %s passed（%s；分母：%s）\n' "$name" "$n" "$(gate_took "$name")" "$denom"
    # 跑的那半印的 `gate-skipped: <说明>`（一行一条）：跑了却没判到的，记进这一趟的射程
    while IFS= read -r sk; do
      [ -n "$sk" ] && GATE_BLIND_RUN+=("$name|$sk")
    done < <(printf '%s\n' "$out" | sed -n 's/^gate-skipped: //p')
  fi
}

# 多包求和的那一格（`--workspace`）：取最大值只得到最大那个包的数，所以逐行求和；
# 一个成员静默掉出 `--workspace` 时合计只会变小，与「有测试没跑」看不出差别 ⇒ 另判包的集合。
# 跑到的包：每个被测 lib 一行 `Running unittests src/lib.rs (…/<lib 名>-<hash>)`；只认括号里路径的最后一段（文件名），
# 不认上一级目录：cargo 1.100 起测试二进制落在 `debug/build/<包名>/<hash>/out/` 下，之前在 `debug/deps/`（目录用包名、文件名才是 lib 名）。
# 先剥颜色码（CI 上 cargo 带色）。
gate_ran_libs() {
  sed -E $'s/\x1b\\[[0-9;]*m//g' |
    sed -nE 's#^[[:space:]]*Running unittests .*[/\\]([A-Za-z0-9_]+)-[0-9a-f]+(\.exe)?\)[[:space:]]*$#\1#p' | sort -u
}
# 一个 workspace 的成员里**该被 `cargo test --lib` 跑到**的 lib 名（`cargo metadata` 现取，不抄成员数）。
# ⚠ 不看 `[lib] test = false`：有人把一个成员的单测关掉，它就该在这里红，而不是悄悄从「该跑到」里出列。
gate_workspace_libs() {
  ( cd "$1" && cargo metadata --no-deps --offline --format-version 1 ) | python3 -c '
import json, sys
m = json.load(sys.stdin)
ids = set(m["workspace_members"])
LIB = {"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"}
for p in m["packages"]:
    if p["id"] in ids:
        for t in p["targets"]:
            if LIB & set(t["kind"]):
                print(t["name"].replace("-", "_"))
' | sort -u
}
gate_shell_libs() { gate_workspace_libs src/frontend/shell; }

# `$2` 是一个函数名，印出该跑到的 lib 名集合（`cargo metadata` 现取，加 / 删 crate 不用改数）。
# 判：退出码 0 ＋ 该跑到的集合 == 真跑到的集合（两向）＋ 合计 > 0。
run_gate_sum() {
  local name="$1"; local want_fn="$2"; shift 2
  gate_wants "$name" || return 0
  local ex ju
  printf -v ex '%q ' gate_exec_sum "$want_fn" "$@"
  printf -v ju '%q ' gate_judge_sum "$name" "$want_fn"
  gate_cell "$name" "$ex" "$ju"
}
# 跑的那半先列该跑到的成员（`$1` 那个函数），再跑命令。
gate_exec_sum() {
  local want_fn="$1"; shift
  gate_now_ms > "$GATE_K.t0"
  ( "$want_fn" ) > "$GATE_K.want" 2>&1
  printf '%s' "$?" > "$GATE_K.wrc"
  ( "$@" ) > "$GATE_K.out" 2>&1
  printf '%s' "$?" > "$GATE_K.rc"
  gate_now_ms > "$GATE_K.t1"
}
gate_judge_sum() {
  local name="$1" want_fn="$2" out rc want wrc got miss extra lines n pkgs
  gate_cell_read "$name" || return 0
  out="$GATE_C_OUT"; rc="$GATE_C_RC"
  want="$(cat "$GATE_K.want" 2>/dev/null)"; wrc="$(cat "$GATE_K.wrc" 2>/dev/null)"; wrc="${wrc:-1}"
  gate_ran "$name" "$GATE_C_T0" "$GATE_C_T1"
  got="$(printf '%s\n' "$out" | gate_ran_libs)"
  lines="$(printf '%s' "$out" | grep -oE '^test result: ok\. [0-9]+ passed')"
  pkgs="$(printf '%s' "$lines" | grep -c . || true)"
  n="$(printf '%s' "$lines" | grep -oE '[0-9]+' | paste -sd+ - | bc 2>/dev/null || echo 0)"
  miss="$(comm -23 <(printf '%s\n' "$want") <(printf '%s\n' "$got") | grep . | tr '\n' ' ')"
  extra="$(comm -13 <(printf '%s\n' "$want") <(printf '%s\n' "$got") | grep . | tr '\n' ' ')"
  if [ "$rc" -ne 0 ]; then
    fails+=("$name（退出码 $rc）")
    gate_diag "$name" "$out"
  elif [ "$wrc" -ne 0 ] || [ -z "$want" ]; then
    fails+=("$name（列不出该跑到的成员 —— $want_fn 退出码 $wrc：${want:-<空>}）")
  elif [ -n "$miss" ] || [ -n "$extra" ]; then
    fails+=("$name（成员与真跑到的包对不上：该跑没跑 [${miss% }] · 跑了却不是成员 [${extra% }] —— \
合计变小与「有测试没跑」在终端上一模一样，只有这条认得出来）")
    gate_diag "$name" "$out"
  elif [ -z "$n" ] || [ "$n" -eq 0 ]; then
    fails+=("$name（读数是 ${n:-<找不到>} —— 0 passed 不是绿）")
    gate_diag "$name" "$out"
  else
    printf '  ok   %-14s %s passed（%s；%s 个包合计，成员集合 == 跑到的包集合）\n' "$name" "$n" "$(gate_took "$name")" "$pkgs"
  fi
}

# ── 门禁自己的自检：真跑必红的合成命令，断言那一趟真的印出了被测命令的哨兵 ──────
# 只 grep 盘上有没有 `gate_diag` 证明不了它被走到。探针跑在子 shell 里，`fails+=` 落在副本上，只漏出标准输出。
#   ① `run_gate` 的失败支印出输出 · ② `run_gate_sum` 在编译错误那一形（没有 `failures:` 段）上印出输出 ·
#   ③ 一条模式都不匹配、哨兵只在尾部 ⇒ 只能靠「原文尾部恒印」看见 ·
#   ④ 失败行行首带色码、哨兵在尾部之外 ⇒ 只能靠①段去色后匹配（垫的行数按 `GATE_DIAG_TAIL` / `GATE_DIAG_WHOLE` 现算，调大上限也裹不进来）。

# ⑤–⑩ 断「这一条判定还在判」：喂一份只有目标判定拦得住的输入（同一函数里其余判定都已满足），两侧都断 ——
#   绿行前缀 `  ok   ` 不出现（判定被掏空就会落到绿行）· 哨兵在（挡「门整个没跑」的空真）。
# 盖不到的：`generated` 那两条（行内判定，没有喂输入的入口）· `run_e2e` 的「抓不到合计 PASS=」（要真跑一整套 npm 套件）。
# 探针不改工作树、不碰 git 与 `~/.claude`；⑩ 只读 `tests/e2e/assert-pass-floor.sh`，在参数校验那步就退出，
#   靠它把参数原样回显 —— 哪天不回显了，哨兵消失 ⇒ 响的红。
gate_assert_judged() {
  local name="$1" out="$2" sentinel="$3" cut="$4"
  case "$out" in
    *"  ok   "*)
      fails+=("gate $name（**「$cut」这一条判定不再判了** —— 喂一份只有它拦得住的合成输入，\
那一格却印出了绿行 ⇒ 一条判定被掏空、门禁照旧放行，门禁照旧放行）")
      return 0 ;;
  esac
  case "$out" in
    *"$sentinel"*) ;;
    *) fails+=("gate $name（断「$cut」的那条探针**自己空转了** —— 绿行没出现，哨兵 $sentinel \
也不在输出里 ⇒ 合成输入根本没走到该走的失败支，这一格判不了，按红记，不许当成绿）") ;;
  esac
}

gate_probe_libs_a() { echo a; }
gate_probe_libs_ab() { printf 'a\nb\n'; }
gate_selftest() {
  # 探针不受 `GATE_ONLY` 影响：`gate_wants` 第一行读它，动态作用域下调出去的 `run_gate*` 里也看得见。
  local GATE_PROBE=1
  local probe
  probe="$(run_gate 自检① - bash -c 'printf "error: GATE-PROBE-A\n"; exit 3' 2>&1)"
  case "$probe" in
    *GATE-PROBE-A*) ;;
    *) fails+=("gate 自检①（run_gate 的失败支没把被测命令的输出印出来 —— 门禁红了又不说为什么红）") ;;
  esac
  probe="$(run_gate_sum 自检② gate_probe_libs_a bash -c 'printf "error[E0425]: GATE-PROBE-B\n --> src/x.rs:1:1\n"; exit 101' 2>&1)"
  case "$probe" in
    *GATE-PROBE-B*) ;;
    *) fails+=("gate 自检②（run_gate_sum 的失败支在「编译错误」那一形上印不出东西 —— \
那一形没有 failures: 段）") ;;
  esac
  probe="$(run_gate 自检③ - bash -c 'i=1; while [ $i -le 100 ]; do
      if [ $i -ge 97 ]; then printf "尾部第 %s 行 GATE-PROBE-C\n" "$i"; else printf "无关行 %s\n" "$i"; fi
      i=$((i + 1)); done; exit 4' 2>&1)"
  case "$probe" in
    *GATE-PROBE-C*) ;;
    *) fails+=("gate 自检③（模式表一条都没匹配上时，「原文尾部恒印」那半兜底没走到 —— \
fail-closed 的承重墙塌了：从此模式表漏掉的形状会退化成一个字都不印）") ;;
  esac
  # 探针④：失败行**行首带 ANSI 色码**（vitest 那一形），哨兵只在这一行上；
  # 垫的无关行条数现算，保证①之外的两条路（②尾部 / ③全印）**都够不着**它。
  probe="$(run_gate 自检④ - bash -c '
      printf "\033[41m\033[1m FAIL \033[22m\033[49m GATE-PROBE-D 行首带色的失败行\n"
      n=$(( $1 + $2 + 10 )); i=1
      while [ "$i" -le "$n" ]; do printf "无关行 %s\n" "$i"; i=$((i + 1)); done
      exit 5' _ "$GATE_DIAG_TAIL" "$GATE_DIAG_WHOLE" 2>&1)"
  case "$probe" in
    *GATE-PROBE-D*) ;;
    *) fails+=("gate 自检④（失败行行首带 ANSI 色码时，「关键行」那一段匹配不上 —— \
vitest 在非 TTY 下照样上色，ESC 不是 [[:space:]]，\
于是每一趟红都退化成「一条都没匹配上」，看不到失败用例的名字）") ;;
  esac

  # 探针⑤ · `run_gate` 的退出码那条：读数 `7 passed` 已满足「0 passed 不是绿」。
  probe="$(run_gate 自检⑤ - bash -c 'printf "GATE-PROBE-E 7 passed\n"; exit 3' 2>&1)"
  gate_assert_judged 自检⑤ "$probe" GATE-PROBE-E "run_gate 的「退出码非零 ⇒ 红」"
  # 探针⑥ · `run_gate` 的「0 passed 不是绿」：`exit 0` 已满足退出码那条。
  probe="$(run_gate 自检⑥ - bash -c 'printf "GATE-PROBE-F 0 passed\n"; exit 0' 2>&1)"
  gate_assert_judged 自检⑥ "$probe" GATE-PROBE-F "run_gate 的「0 passed 不是绿」"
  # 探针⑦ · `run_gate_sum` 的退出码那条：跑到的 {a} == 该跑的 {a}、合计 7，其余两条都已满足。
  probe="$(run_gate_sum 自检⑦ gate_probe_libs_a bash -c 'printf "  Running unittests src/lib.rs (/x/deps/a-0a1b)\ntest result: ok. 7 passed\nGATE-PROBE-G\n"; exit 3' 2>&1)"
  gate_assert_judged 自检⑦ "$probe" GATE-PROBE-G "run_gate_sum 的「退出码非零 ⇒ 红」"
  # 探针⑧ · `run_gate_sum` 的成员集合那条：`exit 0`、合计 7，只跑到 {a} 而该跑的是 {a, b}。
  probe="$(run_gate_sum 自检⑧ gate_probe_libs_ab bash -c 'printf "  Running unittests src/lib.rs (/x/deps/a-0a1b)\ntest result: ok. 7 passed\nGATE-PROBE-H\n"; exit 0' 2>&1)"
  gate_assert_judged 自检⑧ "$probe" GATE-PROBE-H "run_gate_sum 的「成员集合 == 跑到的包集合」"
  # 探针⑨ · `run_gate_sum` 的「0 passed 不是绿」：`exit 0` ＋ 集合相等，合计恰好是 0。
  probe="$(run_gate_sum 自检⑨ gate_probe_libs_a bash -c 'printf "  Running unittests src/lib.rs (/x/deps/a-0a1b)\ntest result: ok. 0 passed\nGATE-PROBE-I\n"; exit 0' 2>&1)"
  gate_assert_judged 自检⑨ "$probe" GATE-PROBE-I "run_gate_sum 的「0 passed 不是绿」"
  # 探针⑩ · 采集面认得带颜色的 cargo 输出（CI 上就是这一形）。
  [ "$(printf '\033[1m\033[92m     Running\033[0m unittests src/lib.rs (/x/deps/a-0a1b)\n' | gate_ran_libs)" = a ] ||
    fails+=("gate 自检⑩（带颜色的 cargo 输出里认不出跑到的包 ⇒ CI 上 cargo 格必红）")
  # 探针⑩b · cargo 1.100 起的落点：`debug/build/<包名>/<hash>/out/<lib 名>-<hash>`，认的是文件名里的 lib 名、不是目录里的包名。
  [ "$(printf '     Running unittests src/lib.rs (/x/.build/shell/debug/build/monitor/0a1b/out/monitor_lib-0a1b)\n' | gate_ran_libs)" = monitor_lib ] ||
    fails+=("gate 自检⑩b（cargo 1.100 起测试二进制在 build/<包名>/<hash>/out/ 下，认不出 ⇒ cargo · backend 格必红）")
  # 探针⑪ · Gradle 那一形：原因只在 `--stacktrace` 印出的 `Caused by:` 里，前后都是无关行，
  # 垫的条数现算，保证②尾部 / ③全印都够不着它（同探针④）。
  probe="$(run_gate 自检⑪ - bash -c '
      printf "* What went wrong:\nExecution failed for task :app:packageDebug.\n"
      printf "Caused by: java.io.IOException: GATE-PROBE-K\n"
      n=$(( $1 + $2 + 10 )); i=1
      while [ "$i" -le "$n" ]; do printf "无关行 %s\n" "$i"; i=$((i + 1)); done
      exit 1' _ "$GATE_DIAG_TAIL" "$GATE_DIAG_WHOLE" 2>&1)"
  case "$probe" in
    *GATE-PROBE-K*) ;;
    *) fails+=("gate 自检⑪（Gradle 的 \`Caused by:\` 不在「关键行」里 —— 打包那几步红时只剩一句 A failure occurred，看不到原因）") ;;
  esac
}
gate_selftest

# ── `worktree-clean`：前置条件 —— 仓里不许有第二份工作副本 ──
# 排在所有格之前：一族判据的人群是「走文件系统」，仓内多一份副本（并发的 worktree、变异副本）人群就静默膨胀 ——
# 恒等断言红一片和改动无关的，地板断言则一声不吭地过去。本格红时先清副本再重跑。
run_gate worktree-clean '判过的条数（抽样 4 个扩展名 `.sh`/`.mjs`/`.rs`/`.ts`，每个一条恒等断言：`git ls-files` 认的份数 == 走文件系统走出的份数）。⚠ 抽样不是全集：挑的是走文件系统的判据在数的东西。买的是「仓里没有第二份工作副本」，不买「所有判据的人群都对」—— 被 `.gitignore` 掉的源码同样会让走文件系统的判据多看一份，本格按 gitignore 的口径算、看不见它' \
         python3 tests/evidence/worktree-clean.py

# ── 按步骤名照 `ci.yml` 原样跑某几步 —— 只给**留在 Windows job 里**的那几步用（`coverage` · `audit`）。
# 那几步的命令住 `ci.yml` 的 Windows job（门禁跑不了真 Windows，那个 job 保留），本文件不抄第二份。
# ⚠ 只认在仓根跑的步骤：名字与 `run:` 之间出现 `working-directory:` ⇒ 按红记；名字对不上 ⇒ 同样按红记。
gate_ci_step_body() {
  awk -v want="- name: $1" '
    { s = $0; sub(/^[ \t]+/, "", s) }
    st == 0 { if (index(s, want) == 1) st = 1; next }
    st == 1 {
      if (s ~ /^#/) next
      if (s ~ /^working-directory:/) { print "\001WORKDIR"; exit }
      if (s ~ /^run:[ \t]*[|>]-?[ \t]*$/) { match($0, /^ */); key = RLENGTH; st = 2; next }
      if (s ~ /^run:/) { sub(/^run:[ \t]*/, "", s); print s; exit }
      if (s ~ /^- / || s == "") exit
      next
    }
    st == 2 {
      if (s == "") { print ""; next }
      match($0, /^ */)
      if (RLENGTH <= key) exit
      if (ind == 0) ind = RLENGTH
      print substr($0, ind + 1)
    }
  ' .github/workflows/ci.yml
}
gate_ci_steps() {
  local label="$1"; shift
  local name body ran=0 rc
  for name in "$@"; do
    body="$(gate_ci_step_body "$name")"
    case "$body" in
      '')
        printf '%s: ci.yml 里找不到名字以「%s」打头、带 run: 的那一步 —— 判不了，按红记\n' "$label" "$name"
        return 2 ;;
      $'\001WORKDIR'*)
        printf '%s: ci.yml 里「%s」那一步带 working-directory，本函数只在仓根跑 —— 判不了，按红记\n' "$label" "$name"
        return 2 ;;
    esac
    printf '%s: ── 照 ci.yml 跑「%s」\n' "$label" "$name"
    bash -eo pipefail -c "$body" 2>&1
    rc=$?
    if [ "$rc" -ne 0 ]; then
      printf '%s: 「%s」退出码 %s —— CI 上同一步会红\n' "$label" "$name" "$rc"
      return "$rc"
    fi
    ran=$((ran + 1))
  done
  printf '%s: %s passed（ci.yml 里 %s 步原样跑过）\n' "$label" "$ran" "$ran"
}

# ── 「静态」道：只读盘上文本的那几格（外加 `audit` 问一趟 registry）──
gate_lane 静态

# ── `shellcheck`：shell 脚本的 `--severity=error` 那一档 ───────────────────────────────────────
# 人群的唯一住址是下面这一行（CI 调本格）；`shell_lint_registry` 读它判每个 shell 脚本要么在人群里、要么登记豁免。
# 本段不让任何注释行以 `#` ＋ 空格 ＋ 那个工具名开头：那是它的指令语法。
# 反空真：展开出的份数 > 0 且本文件在里面；某组 glob 一个都不匹配由 `shell_lint_registry` 接住。本地与 CI 的二进制版本可能不同。
GATE_SHELLCHECK_GLOBS='tests/e2e/*.sh tests/__fixtures__/*.sh tests/mobile-smoke/*.sh src/shared/bus/scripts/* tests/e2e/fake-claude tests/e2e/weak-net/*.sh tests/e2e/local-backend-container/*.sh tests/evidence/*.sh tests/scripts/*.sh tests/shots/perf/*.sh tests/shots/perf/backend/*.sh tests/benches/transport/*.sh src/mobile/scripts/*.sh src/mobile/gradlew'
gate_shellcheck() {
  local out rc n self=0 f
  command -v shellcheck >/dev/null 2>&1 || {
    printf 'shellcheck: 这台机器上没有 shellcheck —— 判不了，按红记（不许退化成静默跳过）\n'
    return 1
  }
  local -a files=()
  shopt -s nullglob
  # shellcheck disable=SC2206  # 这里要的就是按空白拆开、再按 glob 展开
  files=($GATE_SHELLCHECK_GLOBS)
  shopt -u nullglob
  n=${#files[@]}
  for f in "${files[@]}"; do [ "$f" = tests/scripts/gate.sh ] && self=1; done
  if [ "$n" -eq 0 ] || [ "$self" -ne 1 ]; then
    printf 'shellcheck: 人群展开出 %s 份、本文件%s在里面 —— 展开坏了。「扫了 0 个」与「全都干净」在退出码上一模一样，按红记\n' \
           "$n" "$([ "$self" -eq 1 ] && echo || echo 不)"
    return 1
  fi
  # 一份一个进程、路数照这一趟申请的核数（调度设的 `DEVSCHED_CPUS`，不在调度的作业里照整台核数；串着跑九十来份要二十秒上下）；`-f gcc` 一条一行，并发的输出不会拼进别人的那一段。
  out="$(printf '%s\0' "${files[@]}" | LC_ALL=C.UTF-8 xargs -0 -n 1 -P "${DEVSCHED_CPUS:-$(nproc)}" shellcheck --severity=error -f gcc 2>&1)"
  rc=$?
  printf '%s\n' "$out" | head -80
  if [ "$rc" -ne 0 ]; then
    printf 'shellcheck: 退出码 %s\n' "$rc"
    return "$rc"
  fi
  printf 'shellcheck: %s passed（人群住本文件 GATE_SHELLCHECK_GLOBS 一处）\n' "$n"
}
run_gate shellcheck '不是「几条断言过了」：这个数是人群展开出来的 shell 文件份数（`--severity=error`）。⚠ 只判 error 这一档；`.ps1` 全仓零 lint' \
         gate_shellcheck

# ── `e2e-smoke`：两步只读盘上文本的体检 ─────────────────────────────────────────────────────
# `tests/e2e/*.py` 过 `py_compile` · `src/shared/` 下带 shebang 的文件在 git 里是 100755（`exec-bit-guard.sh`）。
gate_e2e_smoke() {
  python3 -m py_compile tests/e2e/*.py || { printf 'e2e-smoke: tests/e2e/*.py 编不过\n'; return 1; }
  bash tests/e2e/exec-bit-guard.sh || return $?
  printf 'e2e-smoke: 2 passed（py 语法 · 可执行位）\n'
}
run_gate e2e-smoke '步数：`tests/e2e/*.py` 的 `py_compile` · `tests/e2e/exec-bit-guard.sh` 两步，只读盘上文本' \
         gate_e2e_smoke

# ── `release-gate`：发版那条流水线的盘上文本 ──
# 判据本体 `tests/evidence/release-ruler.py`（CI 那一步跑同一份；不依赖 PyYAML，自带 YAML 子集切块器）：
#   `release.yml` 的触发与发布闸 · 产字节那条路（承诺的平台 ↔ 产线 ↔ 登记）· `BUILD_ID` 的抠法实打得到 ·
#   发版产 musl 字节那一步只调 `tests/scripts/re-embed.sh --build-only`。
# 射程与买不到的东西住那份文件头注。它不编字节：re-embed 真跑 `--check`（只读）与 `--build-only`（cargo 是只记账的替身）。
run_gate release-gate '判过的条数（`release.yml` 上逐行印出来的 PASS：触发与发布闸 · 两处发布步骤的正文来源与生成器 · 产字节那条路（承诺的平台 ↔ 产线 ↔ 登记、target triple，两向集合相等；runner 标签逐字）· 每一处抠 `const BUILD_ID`／身份戳界标的住址实打读得到恰好一行 · 发版产 musl 字节那一步只调 `tests/scripts/re-embed.sh --build-only`（真跑一趟、cargo 是替身：只编不铺）· 本机那一份的原生编译与 `--native` 逐字 · 落点 ↔ `.gitignore` 两向 · 真跑 `--check` · Release 资产 ↔ `src/doc/RELEASING.md` §2.2 登记表）。⚠ 不执行 GitHub 的表达式求值器、不跑流水线 ⇒ 「盘上文本满足这几条」不等于「云端那一趟会绿」，更不等于字节在目标机器上跑得起来；往 Release 上写只认 `softprops/action-gh-release` 与 `gh release`/`gh api …/releases` 两种形状；正文写得对不对不判；`--check` 只读，在没铺字节的树上只答得出「没有对不上的字节」' \
         python3 tests/evidence/release-ruler.py

# ── `platform`：承诺的平台 ↔ 门禁真跑的格（判据本体 `tests/evidence/platform-ledger.py`）──
# 各格只说「我编得过」，这一格说「该编的都编了」：少一格、或多一个没登记的 target 都红。只判登记，不编东西。
run_gate platform '判过的条数（判据本体每趟现算并印在它自己那行上：P1 承诺表 ↔ 门禁格两向集合相等 ＋ P2 每格一条逐字锚点 count()==1 ＋ P3 显式拒绝的那格全仓零脚印）。⚠ 反空真锚是 P1 那两向相等。⚠ 它不编任何东西：判的是门禁盖到了哪些平台，不判那些平台上真跑得起来' \
         python3 tests/evidence/platform-ledger.py

# ── `ccbus-twophase`：cc-bus 入口那一侧 —— 每个动词只把一句交给后端 ──
# 收件箱 · 已读位置 · 发信的规矩都住后端（两阶段读的行为由后端单测钉）；判据本体与射程住 `tests/evidence/ccbus-twophase-ruler.py`。
run_gate ccbus-twophase '判过的条数（判据本体每趟现算并印在它自己那几行上：脚本零数据面 · 零锁零规矩（各带正控）· 各动词只问后端它自己那一条（与登记两向相等）· 脚本问的动词 == 后端的 bus-* · recv 是 peek 接 commit · 手册页那几句 —— 共 6）。⚠ **反空真锚不是这个数，是末尾那条「标签集合与登记两向相等」**。⚠ 它不判后端那一侧（Rust 单测与 e2e 的事）' \
         python3 tests/evidence/ccbus-twophase-ruler.py

# ── `fmt`：`src/frontend/shell` workspace 的排版 ──
# 云端 Windows job 的第一步就是 `cargo fmt --check`，它红了后面全 `skipped`；本机先拦住。只判排版，不判代码对。
# `src/backend` 是另一个 workspace，由下面 `fmt-backend` 盖。
run_gate fmt '不是数出来的数：`cargo fmt --all --check` 只有绿/红两态（rc=0 / rc=1），本格的「分母」是 `src/frontend/shell` 那个 workspace 的全部成员；`src/backend` 是另一个 workspace，本行盖不到（那一棵由下面 fmt-backend 那一格盖）' \
         bash -c 'cd src/frontend/shell && cargo fmt --all --check 2>&1 && echo "fmt: 1 passed"'

# ── `fmt-backend`：`src/backend` 那棵树的排版 ──
# 不并进 `src/frontend/shell` 的 workspace：那个 Linux-only 的后端会被拖进 Windows CI 的 `cargo test --all`。
# 刻意不加 `--all`：那棵树的 path 依赖指进 `src/frontend/shell`，加了会把别的树（各有自己那一格）拉进来；
#   逐个点那棵 workspace 的成员：包名单从 `cargo metadata --no-deps` 现取（加 / 拆一个包不用改这里），
#   手机嵌的那一个（`mobcore`）除外。快检（`quick-check.sh`）的 fmt-backend 同一条取法。
run_gate fmt-backend '不是数出来的数：`cargo fmt --check -p …` 只有绿/红两态（rc=0 / rc=1），本格的「分母」是 `src/backend` 那个 workspace 的成员（`cargo metadata --no-deps` 现取，`mobcore` 除外）；`src/frontend/shell` 由上面 fmt 那一格管，本行盖不到（刻意不加 --all，理由见上方注释）' \
         bash -c 'cd src/backend && pkgs=$(cargo metadata --no-deps --offline --format-version 1 | python3 -c "import json, sys; print(\" \".join(\"-p \" + p[\"name\"] for p in json.load(sys.stdin)[\"packages\"] if p[\"name\"] != \"mobcore\"))") && [ -n "$pkgs" ] || { echo "fmt-backend: cargo metadata 一个包都没取到"; exit 1; }; cargo fmt --check $pkgs 2>&1 && echo "fmt-backend: 1 passed"'

# ── `fmt-devsched` · `clippy-devsched`：开发调度那一棵的排版与 lint ──
run_gate fmt-devsched '不是数出来的数：`cargo fmt --all --check` 只有绿/红两态，射程 = `src/devsched` 那个 workspace 的全部成员' \
         bash -c 'cd src/devsched && cargo fmt --all --check 2>&1 && echo "fmt-devsched: 1 passed"'
run_gate clippy-devsched '不是数出来的数：`cargo clippy --workspace --all-targets -- -D warnings` 只有绿/红两态，射程 = `src/devsched` 那个 workspace 的全部 target' \
         bash -c 'cd src/devsched && out=$(cargo clippy --workspace --all-targets --offline -- -D warnings 2>&1); rc=$?; if [ "$rc" -ne 0 ]; then printf "%s\n" "$out"; exit "$rc"; fi; printf "%s\n" "$out" | tail -2; echo "clippy-devsched: 1 passed"'

# ── `audit`：`ci.yml` 的 `frontend` job 里那一步 `npm audit` ──
# ⚠ 要联网：它问的是 npm registry **当下**的漏洞库 —— 断网时退出码非零、本格红（不静默跳过）；
#   同一棵树也可能因为库里新登了一条 high 而隔夜变红，那与 CI 上同一步的行为一致。
run_gate audit '步数：`ci.yml` 的 `npm audit (production deps, high)` 一步原样跑（`--omit=dev --audit-level=high`），只有绿/红两态。⚠ 要联网、判的是 registry 当下的漏洞库；dev 依赖与 high 以下的档本行不看' \
         gate_ci_steps audit "npm audit (production deps, high)"

# ── `dep-advisories`：锁里有修复版的已知漏洞（问 OSV）──
# 判据本体、读哪几份锁、豁免表都住 `tests/scripts/dep-advisories.mjs` 头注；本格读工作树（推候选分支时 `push-candidate.sh` 另照要推的那个提交判一遍）。
# ⚠ 要联网：问 OSV 失败 · 回的不对 ⇒ 它退 2「判不了」，本格照红记，不静默跳过（同 `audit`）。
gate_dep_advisories() {
  local out rc last
  out="$(node tests/scripts/dep-advisories.mjs 2>&1)"; rc=$?
  last="$(printf '%s\n' "$out" | grep . | tail -1)"
  if [ "$rc" -ne 0 ] || [ "$last" != "DEP-ADVISORIES: OK" ]; then
    printf '%s\n' "$out" | tail -40
    printf 'dep-advisories: 退出码 %s，末行「%s」—— 不是 OK 就按红记（判不了也是红）\n' "$rc" "$last"
    [ "$rc" -ne 0 ] && return "$rc"
    return 1
  fi
  printf '%s\n' "$out" | tail -5
  printf 'dep-advisories: 1 passed（锁里没有有修复版而没登豁免的已知漏洞，豁免表里没有死行）\n'
}
run_gate dep-advisories '不是数出来的数：`tests/scripts/dep-advisories.mjs` 只有绿/红两态（末行 `DEP-ADVISORIES: OK` 才绿）。⚠ 要联网、判的是 OSV 当下的公告库；读哪几份锁住它头注的 LOCKS（漏登的锁本行看不见）；无修复版 · 不再维护 · 开发依赖只印不红' \
         gate_dep_advisories

# ── 「壳 Rust」道：`src/frontend/shell` 那一棵（一把 target 锁）──
gate_lane 壳Rust

# 该跑到的包 = `src/frontend/shell` workspace 的成员（`cargo metadata` 现取），与输出里真跑到的两向相等。
run_gate_sum cargo gate_shell_libs gate_cargo_test_nonet src/frontend/shell --workspace --lib

if [ -d src/frontend/shell/embedded-backends ]; then
  printf '  分母 %-14s %s\n' "cargo" "本树铺了 src/frontend/shell/embedded-backends/ ⇒ embedded_backends cfg 会置上，「本地后端真的能起来吗」那一族在跑"
else
  printf '  分母 %-14s %s\n' "cargo" "本树未铺 src/frontend/shell/embedded-backends/ ⇒ embedded_backends cfg 不置 ⇒ 上面那个合计里少了「本地后端真的能起来吗」那一族（4 条，逐个点名见上方注释）"
fi

# ── `creds-harden`：凭据那份共享 crate 开 `harden` 那一档的单测 ─────────────────────────────
# 壳那棵不开 `harden`（monitor 不写那份文件），后端那棵只把共享 crate 当依赖、不跑它的测试 ⇒ 建文件即只给本人那几条只在这一格跑。
run_gate creds-harden '`creds-core` 开 `harden` 那一档的 lib 单测（写那一半只在这一档编进来）' \
         gate_cargo_test_nonet src/frontend/shell -p creds-core --features harden --lib

# ── `devsched`：开发调度那一棵（`src/devsched`，自己一个 workspace）的全部测试 ──
# 调度端 · 编译节点 · 帧 · 排除清单与端到端；测试只在私有临时目录里起节点（假连接 · 直接起节点二进制），ssh localhost 那一档要显式 --ignored 才跑。
# 线程线那几条（见 GATE_BLIND `devsched-thread-line`）跳过：名单不手写，照 `tests/devsched/node/thread_cap*.rs` 里的 `#[test]` 现列
#   （快检的 devsched-line 那一段照同一组文件现列它跑的 `--test`）；一条都列不出 ⇒ 判不了、按红记（不然会悄悄把它们放进本格跟别的测试抢线程）。
GATE_DEVSCHED_LINE_FILES='tests/devsched/node/thread_cap*.rs'
gate_devsched_line_tests() {
  # shellcheck disable=SC2086  # 要的就是按 glob 展开
  awk '/^[[:space:]]*#\[(tokio::)?test\]/{t=1; next} t && /fn [A-Za-z0-9_]+/{match($0, /fn [A-Za-z0-9_]+/); print substr($0, RSTART+3, RLENGTH-3); t=0}' $GATE_DEVSCHED_LINE_FILES 2>/dev/null | sort -u
}
gate_devsched() {
  local skips=() t
  for t in $(gate_devsched_line_tests); do skips+=(--skip "$t"); done
  [ ${#skips[@]} -gt 0 ] || { printf 'devsched: %s 里一条线程线测试都没列出来 —— 跳过名单空了，判不了\n' "$GATE_DEVSCHED_LINE_FILES"; return 1; }
  gate_cargo_test_nonet src/devsched --workspace --offline --no-fail-fast -- "${skips[@]}"
}
run_gate devsched '`src/devsched` 那个 workspace 全部成员的单测与集成测（`cargo test --workspace`）合计，线程上限那几条除外（`tests/devsched/node/thread_cap*.rs` 里的，见 GATE_BLIND `devsched-thread-line`）' \
         gate_devsched

# ── `comm-boundary` · `test-tiers`：两族判据还在不在 ─────────────────────────────────────
# 两族各挂在一个模块上，那一行 `mod` 被摘掉时整族消失，而 `cargo` 那格只会合计小一点。
# 判：判据文件里声明的 `#[test]` 名字集合 == 这一趟 cargo 真跑过的集合（两向，两侧异源）。不判它们判得对。
gate_family() {
  local label="$1" file="$2" pkg="$3" filter="$4" out rc declared ran miss extra
  [ -r "$file" ] || { printf '%s: 判据本体 %s 盘上读不到 —— 住址改了就回来改本格\n' "$label" "$file"; return 1; }
  declared="$(awk '/^[[:space:]]*#\[(tokio::)?test\]/{t=1; next} t && /fn [A-Za-z0-9_]+/{match($0, /fn [A-Za-z0-9_]+/); print substr($0, RSTART+3, RLENGTH-3); t=0}' "$file" | sort -u)"
  out="$(cd src/frontend/shell && cargo test -p "$pkg" --lib "$filter" 2>&1)"; rc=$?
  if [ "$rc" -ne 0 ]; then printf '%s\n' "$out" | tail -40; printf '%s: cargo test 退出码 %s —— 判不了\n' "$label" "$rc"; return "$rc"; fi
  ran="$(printf '%s\n' "$out" | sed -nE "s/^test .*${filter}([A-Za-z0-9_]+) \.\.\. ok\$/\1/p" | sort -u)"
  if [ -z "$declared" ]; then printf '%s: %s 里一条 `#[test]` 都没认出来 —— 读法与源码对不上，判不了\n' "$label" "$file"; return 1; fi
  miss="$(comm -23 <(printf '%s\n' "$declared") <(printf '%s\n' "$ran") | tr '\n' ' ')"
  extra="$(comm -13 <(printf '%s\n' "$declared") <(printf '%s\n' "$ran") | tr '\n' ' ')"
  if [ -n "${miss// /}" ] || [ -n "${extra// /}" ]; then
    printf '%s\n' "$out" | tail -25
    printf '%s: 声明的判据与真跑过的对不上 —— 声明了没跑 [%s] · 跑了却没在 %s 里声明 [%s]\n' "$label" "${miss% }" "$file" "${extra% }"
    return 1
  fi
  printf '%s: %s passed（%s 里声明的 #[test] 名字集合 == cargo 真跑过的集合）\n' "$label" "$(printf '%s\n' "$ran" | grep -c .)" "$file"
}
run_gate comm-boundary '判过的条数 = 通信层那一族这一趟真跑过的条数；声明的名字集合 == 真跑过的集合' \
         gate_family comm-boundary tests/common/guard-core/rules/comm_boundary_registry_tests.rs guard-core rules::comm_boundary_registry::tests::
run_gate test-tiers '判过的条数 = 测试层分级那一族这一趟真跑过的条数；声明的名字集合 == 真跑过的集合' \
         gate_family test-tiers tests/common/guard-core/test_tiers_tests.rs guard-core test_tiers::

# ── `clippy` / `deadcode`（壳那棵）· `clippy-backend` / `deadcode-backend`（后端那棵）：一棵树一趟 clippy，两格读同一份输出 ──
# clippy 那一格：`ci.yml` 里 `rust` job 的 `cargo clippy --workspace --all-targets`（参数住下面 `GATE_CLIPPY_ARGS_<树>`），
#   不带 `-D warnings`（deny 档的 lint 与编译错照样红、警告不红）；输出用 `--message-format=json`，落在这一趟的格目录里
#   （`$GATE_CELL_DIR/clippy-<树>.json`，退出码另存 `.rc`）。红的时候印 error 那几条的原文；绿时只印 cargo 收尾两行（警告片段里的数会被 `run_gate` 当读数）。
# 死代码那一格：`cargo test` 看不见它（test 构建里测试就是调用方）⇒ 读同一棵树那一趟 clippy 的 JSON，`dead_code` 诊断一条都不许有，有就逐条列。
#   不另编一遍：clippy 里本来就跑 rustc 的 `dead_code`。同一条道里 clippy 那一格排在前面；那一格没跑（`GATE_ONLY` 只点了死代码那一格）⇒ 本格自己照同样的参数跑一趟。
#   只在别的平台上才有调用方的项，用 `#[cfg(…)]` 和调用方放在同一个平台上；只有测试读的，删掉或收进 `#[cfg(test)]`。
# 反空真：JSON 里必须有每一个点名包的 lib artifact。射程 = 那一棵 workspace 全部成员的全部 target（生产段 ＋ test 档 ＋ bench · example），
#   比单开 `cargo check` 那一形宽：单开只看主包的 lib ＋ bin 非 test 段，这里 test 档里没人调的函数（测试段的孤儿、掉了 `#[test]` 的判据）也红。
#   ⚠ `--workspace` 下特性按整棵 workspace 合并：只在某个成员单独编时才开的那一支，这里看到的是合并后的那一形。
GATE_CLIPPY_ARGS_shell=(--workspace --all-targets)
GATE_CLIPPY_ARGS_backend=(--workspace --all-targets)
# 跑一趟：`gate_clippy_run <树> <目录>`；输出 · 退出码落 `$GATE_CELL_DIR/clippy-<树>.{json,err,rc}`（`.rc` 最后写：在 ⇒ 那一趟跑完了）
gate_clippy_run() {
  local tree="$1" dir="$2" f="$GATE_CELL_DIR/clippy-$1"
  local -n args="GATE_CLIPPY_ARGS_$tree"
  rm -f "$f.rc"
  ( cd "$dir" && cargo clippy "${args[@]}" --message-format=json ) > "$f.json" 2> "$f.err"
  printf '%s' "$?" > "$f.rc"
}
# 读一趟的 JSON（stdin）：印 error 级的原文（`rendered`），末行「<error 条数> <warning 条数>」
GATE_CLIPPY_ERRS_PY='
import json, sys
e = w = 0
for line in sys.stdin:
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") != "compiler-message":
        continue
    lv = m["message"].get("level")
    if lv == "error":
        e += 1
        sys.stdout.write(m["message"].get("rendered") or m["message"]["message"])
    elif lv == "warning":
        w += 1
print("%d %d" % (e, w))
'
# clippy 那一格：`gate_clippy <格名> <树> <目录>`
gate_clippy() {
  local label="$1" tree="$2" dir="$3" f="$GATE_CELL_DIR/clippy-$2" rc sum
  gate_clippy_run "$tree" "$dir"
  rc="$(cat "$f.rc")"
  if [ "$rc" -ne 0 ]; then
    python3 -c "$GATE_CLIPPY_ERRS_PY" < "$f.json" | head -n -1 | tail -c 8000
    tail -20 "$f.err"
    printf '%s: cargo clippy 退出码 %s\n' "$label" "$rc"
    return "$rc"
  fi
  sum="$(python3 -c "$GATE_CLIPPY_ERRS_PY" < "$f.json" | tail -1)"
  tail -2 "$f.err"
  printf '%s: 1 passed（警告 %s 条，不红）\n' "$label" "${sum#* }"
}
# 死代码那一格：`gate_deadcode <格名> <树> <目录> "<lib artifact 名…>"`：第四个参数是一串 lib 产物名（空格隔开），每一个都要在 JSON 里见到才算数。
gate_deadcode() {
  local label="$1" tree="$2" dir="$3" libs="$4" f="$GATE_CELL_DIR/clippy-$2" rc
  [ -s "$f.rc" ] || gate_clippy_run "$tree" "$dir"
  rc="$(cat "$f.rc")"
  python3 -c '
import json, sys
rc, label, libs = int(sys.argv[1]), sys.argv[2], sys.argv[3].split()
seen, dead, errs = set(), [], []
for line in sys.stdin:
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") == "compiler-artifact" and m.get("target", {}).get("name") in libs:
        seen.add(m["target"]["name"])
    if m.get("reason") != "compiler-message":
        continue
    msg = m["message"]
    if msg.get("level") == "error":
        errs.append(msg.get("rendered") or msg["message"])
    if (msg.get("code") or {}).get("code") == "dead_code":
        sp = [x for x in msg["spans"] if x.get("is_primary")] or msg["spans"] or [{}]
        dead.append("%s:%s  %s" % (sp[0].get("file_name", "?"), sp[0].get("line_start", "?"), msg["message"]))
if rc != 0:
    print("".join(errs)[-4000:])
    print("%s: cargo clippy 退出码 %d —— 判不了" % (label, rc))
    sys.exit(rc)
missing = [l for l in libs if l not in seen]
if missing:
    print("%s: 输出里没有 %s 的 artifact —— 这一趟没走到那个包，「零条死代码」不算数" % (label, " · ".join(missing)))
    sys.exit(1)
if dead:
    for d in sorted(set(dead)):
        print("  dead_code  " + d)
    print("%s: 这一趟 clippy 里有 %d 条死代码（上面逐条）—— 删掉，或用 #[cfg(…)] 收到它真有调用方的那个平台" % (label, len(set(dead))))
    sys.exit(1)
print("%s: 1 passed（%s 这一趟零条 dead_code）" % (label, " · ".join(libs)))
' "$rc" "$label" "$libs" < "$f.json"
}
run_gate clippy '不是数出来的数：`cargo clippy --workspace --all-targets` 只有绿/红两态，分母是 `src/frontend/shell` 那个 workspace 的全部成员与全部 target（含 test 档）。⚠ 与 CI 那一步同一条命令（这里另加 `--message-format=json` 给 deadcode 那一格读）、不加 `-D warnings` ⇒ 警告不红，只有 deny 档的 lint 与编译错红；CI 里 windows-latest 那一步与 rust-linux 那个 job（GATE_ONLY 点了本格）都跑它；本格跑在 Linux 上（Windows 那一维由 `winchk` 盖）' \
         gate_clippy clippy shell src/frontend/shell
run_gate deadcode '不是数出来的数：读 clippy 那一格同一趟的输出（`src/frontend/shell` 整棵 workspace 的全部 target，含 test 档），`dead_code` 诊断零条才绿，有就逐条列出来；`monitor_lib` · `cc_monitor_filewin` 两个 lib 都得在那一趟里' \
         gate_deadcode deadcode shell src/frontend/shell "monitor_lib cc_monitor_filewin"

# ── `appbuild`：`ci.yml` 里 `linux-app-build` job 的 `cargo build` ──
# 真编真链 Linux 上的两个二进制（`cargo` 那格带 `--lib`、clippy 与 deadcode 只 check）。
# 成功时只印输出尾部两行：警告片段会带出源码散文里的数字，而 `run_gate` 取最大的那个数。红的时候整份照印。
run_gate appbuild '不是数出来的数：`cargo build`（dev）只有绿/红两态，射程 = `src/frontend/shell` 根包 `monitor` 的 lib 与主二进制 `cc-monitor` 在 Linux 上真编真链一趟（文件窗口程序住文件窗口包，本格不编它），与 `ci.yml` 的 `linux-app-build` 那一步同一条命令。⚠ 只链不跑；release 档不编；前端产物（`dist/`）由 `npm` 那格里的真 vite 构建与 `tsc` 那格盖' \
         bash -c 'cd src/frontend/shell && out=$(cargo build 2>&1); rc=$?; if [ "$rc" -ne 0 ]; then printf "%s\n" "$out"; exit "$rc"; fi; printf "%s\n" "$out" | tail -2; echo "appbuild: 1 passed"'
# ── `shotsshell`：截图台架的无头壳（例子 `ccm-shots-shell`，只在台架特性下编）编不编得过 ──
# 台架那一处（`tests/shots/real/pool.mjs`）照同一条编、起它；没有一格编它的话，壳里它调的签名一改（如 `call_via` 多一参），
# 要到跑截图台架才发现。只编 dev 档的例子、不进任何发出去的二进制（`shots_feature_guard_tests.rs` S3 · S5 钉着）。
# 与 `cargo` · `appbuild` 同一个 target 目录，增量编一次。
run_gate shotsshell '不是数出来的数：截图台架那个无头壳（例子 `ccm-shots-shell`）在 Linux 上 dev 档真编真链一趟，只有绿/红两态，与台架 `pool.mjs` 同一条编法。⚠ 只编不跑：台架里它跑得对不对由截图台架自己判' \
         bash -c 'cd src/frontend/shell && out=$(cargo build --features shots --example ccm-shots-shell 2>&1); rc=$?; if [ "$rc" -ne 0 ]; then printf "%s\n" "$out"; exit "$rc"; fi; printf "%s\n" "$out" | tail -2; echo "shotsshell: 1 passed"'

# ── `winchk`：Windows 那半编不编得过 ──
# 本机门禁跑在 Linux 上，`#[cfg(windows)]` 的代码根本不参与编译；这里按 `x86_64-pc-windows-gnu` 把它 check 一遍。
# 用 `-gnu` 不用 `-msvc`：几个依赖用 cc-rs 编 C，msvc target 在 Linux 上找不到 `lib.exe`；全仓不按 `target_env` 分支，两者对本仓等价。
# `--all-targets`：生产段 ＋ test 档，与 `winchk-backend` 同一个面。买的是「编得过」：不买「行为对」（要真 Windows）、
#   不买 MSVC 上链接得起来（`check` 不链接）。依赖沙箱装了 mingw-w64 与该 target，没装就红在「找不到 target」。
# `--locked`：本格同时是 `src/frontend/shell/Cargo.toml ↔ Cargo.lock` 的对账落点（`doc_claim_registry` 逐字点名）；`winchk-backend` 不带，那是另一维。
run_gate winchk '不是数出来的数：`cargo check --all-targets --target x86_64-pc-windows-gnu` 只有绿/红两态。射程 = `-p monitor` 与文件窗口包 `-p cc-monitor-filewin` 两个包的生产段 ＋ test 档（与 `winchk-backend` 同一个面）；`src/backend` 与 `creds-core` 的 `--features harden` 本行盖不到' \
         bash -c 'cd src/frontend/shell && cargo check --locked --all-targets -p monitor -p cc-monitor-filewin --target x86_64-pc-windows-gnu 2>&1 && echo "winchk: 1 passed"'

# ── `winlink`：monitor 在 Windows 上链不链得起来，两个前端包的 lib 测试程序带不带进程清单 ──
# `winchk` 只 check 不链接。这里 `-p monitor` 的 `cc-monitor` 与 `-p cc-monitor-filewin` 的 `cc-monitor-filewin`（size2 10-11 起住文件窗口包）在 `x86_64-pc-windows-gnu` 上
#   真走一趟链接器（dev），文件窗口程序那份 exe 的资源表也读一遍（同一把尺子：它本身用 rfd 的通用控件 v6 对话框）。`[lib]` 只产 `rlib`；有人把 `cdylib` 加回来 ⇒ 红在 `export ordinal too large`。
# 再编出两份 lib 测试程序（`-p monitor` 的 `monitor_lib` · `-p cc-monitor-filewin` 的 `cc_monitor_filewin`；`cargo test --lib --no-run`，只编不跑），
#   用 `llvm-readobj --coff-resources` 逐份读资源表：必须有 MANIFEST（资源类型 ID 24），且那份清单里点名 `Microsoft.Windows.Common-Controls`（通用控件 v6）。
#   为什么：两份都按名字引入 comctl32 里只有 v6 才导出的 `TaskDialogIndirect`（monitor 经 Tauri 的对话框，文件窗口经 rfd 的 `common-controls-v6`），
#   系统目录那份 comctl32 是 v5 ⇒ 没清单的那份在 Windows 上第一行代码之前就死（`0xc0000139`）。先死过的是 monitor 的，后来文件窗口的那份照样（真机复现过）。
#   清单只有一份、编法只有一处：`src/common/win-manifest`（两个包的 `build.rs` 都调它）。本机不在 Windows 上跑测试程序，这一类只能从资源表里看出来；
#   起得来之后跑不跑得完由 CI 的 Windows job 真跑（两份测试程序里各有一条读回自己清单的判据）。
# 两份 exe 再读一遍导入表（`tests/scripts/pe-imports.mjs`，与 `release.yml` Windows 那一 job 发版前那一步同一个脚本）：不许导入 C 运行库（`VCRUNTIME*` · `MSVCP*` · `api-ms-win-crt-*`）。
#   `-gnu` 链的是系统自带的 `msvcrt.dll`，本来就不中 —— 这里买的是「那个脚本对真 Rust 产物读得懂、不恒红」；msvc 那一形只有发版那一趟编得出来、在那里判。
# 只链不跑；`-gnu` 不是 `-msvc`；release 档不链；链的是不带本机后端那一形：`native-backend/` 没铺，或铺着本机 linux 那份（清单写着别的 target ⇒ `build.rs` 这一趟当它不在，判据 `native_bytes_staged_for_another_target_are_left_out_not_fatal`）。
# 判资源表的那段 python 读 `llvm-readobj` 的输出（stdin），$1 是给人看的名字；绿时印一行 `清单 ok`，红时说缺什么并退 1。
GATE_PE_MANIFEST_PY='
import re, sys
label, dump = sys.argv[1], sys.stdin.read()
m = re.search(r"^(\s*)Type: [^\n]*\(ID 24\) \[\n(.*?)^\1\]", dump, re.M | re.S)
if not m:
    head = next((l for l in dump.splitlines() if l.startswith("File:")), "（读不到 File: 行）")
    print("%s：资源表里没有 MANIFEST（资源类型 ID 24）—— 测试程序没有进程清单，在 Windows 上会 0xc0000139 起不来。%s" % (label, head))
    sys.exit(1)
raw = bytes.fromhex("".join("".join(re.findall(r"\b[0-9A-F]{2,8}\b", l.split("|")[0].split(":", 1)[1]))
                            for l in m.group(2).splitlines() if re.match(r"\s*[0-9A-F]{4}: ", l)))
if b"Microsoft.Windows.Common-Controls" not in raw:
    print("%s：有 MANIFEST，但清单里没点名 Microsoft.Windows.Common-Controls（%d 字节）—— 通用控件 v6 那一族的按名导出解析不到" % (label, len(raw)))
    sys.exit(1)
print("%s：清单 ok（MANIFEST %d 字节，含 Common-Controls）" % (label, len(raw)))
'
gate_pe_manifest_judge() { python3 -c "$GATE_PE_MANIFEST_PY" "$1"; }
# 要查的 lib 测试程序：「包名 lib 目标名 给人看的名字」，一行一份。
GATE_WINLINK_TEST_BINS='monitor monitor_lib monitor
cc-monitor-filewin cc_monitor_filewin 文件窗口'
gate_winlink() {
  local t=x86_64-pc-windows-gnu js exe pkg lib label bad=0 n=0
  ( cd src/frontend/shell && cargo build --locked -p monitor -p cc-monitor-filewin --bins --target "$t" 2>&1 ) || return $?
  command -v llvm-readobj >/dev/null 2>&1 || { echo "winlink: 这台机器上没有 llvm-readobj（装 llvm）—— 判不了测试程序的清单，按红记"; return 1; }
  n=$((n + 2))
  node tests/scripts/pe-imports.mjs ".build/shell/$t/debug/cc-monitor.exe" ".build/shell/$t/debug/cc-monitor-filewin.exe" || bad=1
  n=$((n + 1))
  llvm-readobj --coff-resources ".build/shell/$t/debug/cc-monitor-filewin.exe" | gate_pe_manifest_judge "文件窗口程序" || bad=1
  while read -r pkg lib label; do
    js="$(cd src/frontend/shell && cargo test --locked -p "$pkg" --lib --no-run --target "$t" --message-format=json 2>/dev/null)" || {
      ( cd src/frontend/shell && cargo test --locked -p "$pkg" --lib --no-run --target "$t" 2>&1 | tail -40 )
      echo "winlink: $label 的 lib 测试程序编不出来（$t）"; return 1; }
    exe="$(printf '%s\n' "$js" | python3 -c '
import json, sys
lib = sys.argv[1]
for l in sys.stdin:
    try: m = json.loads(l)
    except ValueError: continue
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["name"] == lib and m["profile"]["test"]:
        print(m["executable"])' "$lib")"
    [ -n "$exe" ] && [ -f "$exe" ] || { echo "winlink: cargo 的输出里没有 $lib 的测试程序 —— 判不了清单，按红记"; return 1; }
    n=$((n + 1))
    llvm-readobj --coff-resources "$exe" | gate_pe_manifest_judge "$label lib 测试程序" || bad=1
  done <<< "$GATE_WINLINK_TEST_BINS"
  [ "$bad" -eq 0 ] || return 1
  echo "winlink: $n passed"
}
run_gate winlink '不是数出来的数：`cargo build --bins --target x86_64-pc-windows-gnu`（dev）＋ 两份 exe 的导入表 ＋ 文件窗口程序与两份 lib 测试程序的资源表，只有绿/红两态（几份 passed 是查了几份）。射程 = `-p monitor` 的 `cc-monitor` 与 `-p cc-monitor-filewin` 的 `cc-monitor-filewin` **真链接**一趟、两份都不导入 C 运行库、文件窗口程序的资源表里有 MANIFEST ＋ monitor 与文件窗口包两份 lib 测试程序编出来（`--no-run`）、各自资源表里有 MANIFEST（ID 24）且点名 Common-Controls；⚠ 只链不跑（跑不跑得完要真机，CI 的 Windows job 真跑）· `-gnu` 不是 `-msvc` · release 那一档不链' \
         gate_winlink
# 探针⑪ · 清单那条还在判：喂两份合成的 `llvm-readobj` 输出 —— 一份没有 ID 24、一份有 ID 24 却不含 Common-Controls；
#   其余（链接、编出测试程序）对探针不存在，判的就是资源表那一步。
gate_probe_no_manifest() {
  printf 'File: GATE-PROBE-K.exe\nResources [\n  Type: ICON (ID 3) [\n  ]\n]\n' | gate_pe_manifest_judge 探针 && echo "1 passed"
}
gate_probe_manifest_without_cc() {
  printf 'File: x.exe\nResources [\n  Type: MANIFEST (ID 24) [\n          Data (\n            0000: 3C617373 656D626C 793E0A00  |<assembly>..|\n          )\n  ]\n]\n' |
    gate_pe_manifest_judge GATE-PROBE-L && echo "1 passed"
}
gate_selftest_winlink() {
  local GATE_PROBE=1 probe
  probe="$(run_gate 自检⑪ - gate_probe_no_manifest 2>&1)"
  gate_assert_judged 自检⑪ "$probe" GATE-PROBE-K "winlink 的「测试程序没有清单 ⇒ 红」"
  probe="$(run_gate 自检⑫ - gate_probe_manifest_without_cc 2>&1)"
  gate_assert_judged 自检⑫ "$probe" GATE-PROBE-L "winlink 的「清单里没有 Common-Controls ⇒ 红」"
}
gate_selftest_winlink

# ── 真机 e2e：每一套一行 `run_e2e <套件>` ─────────────────────────────────────────
# 判法复用 `tests/e2e/assert-pass-floor.sh`：退出码 0 ＋ 收尾 `合计 PASS=<n> FAIL=0` ＋ `n > 0`；跑在无网沙箱里。
# 每套几条只住套件自己的输出里，这里与 CI 都不钉数。`GATE_ONLY` 里写套件短名（`ccm-cli`），或写 `e2e` 点名全部。
# 裁决行里的规范名带前缀（`ccm tests/e2e/<套件>`）。
run_e2e() {
  local suite="$1"
  gate_wants "$suite" e2e || return 0
  local ex ju
  printf -v ex '%q ' gate_exec_cmd gate_nonet_e2e bash tests/e2e/assert-pass-floor.sh "$suite"
  printf -v ju '%q ' gate_judge_e2e "$suite"
  gate_cell "$suite" "$ex" "$ju"
}
gate_judge_e2e() {
  local suite="$1" out rc n k
  gate_cell_read "ccm tests/e2e/$suite" || return 0
  out="$GATE_C_OUT"; rc="$GATE_C_RC"
  gate_ran "ccm tests/e2e/$suite" "$GATE_C_T0" "$GATE_C_T1"
  n="$(printf '%s' "$out" | grep -oE '合计 PASS=[0-9]+' | grep -oE '[0-9]+' | tail -1)"
  # 套件登记过的跳过：判法脚本末行 `[assert-pass-floor] … SKIP=<k>`（套件没记就没有这一段）
  k="$(printf '%s\n' "$out" | grep -E '^\[assert-pass-floor\] ' | grep -oE 'SKIP=[0-9]+' | grep -oE '[0-9]+' | tail -1)"
  if [ "$rc" -ne 0 ]; then
    fails+=("ccm tests/e2e/$suite（退出码 $rc；PASS=${n:-<抓不到>}。诊断原文见下）")
    gate_diag "tests/e2e/$suite" "$out"
  elif [ -z "$n" ]; then
    fails+=("ccm tests/e2e/$suite（退出码 0 但抓不到「合计 PASS=<n>」—— 门没跑与门跑了结果是空\
在终端上一模一样，判不了，不许当成绿）")
    gate_diag "tests/e2e/$suite" "$out"
  else
    printf '  ok   %-14s %-22s PASS=%s%s（%s）\n' "ccm e2e" "$suite" "$n" "${k:+ SKIP=$k}" "$(gate_took "ccm tests/e2e/$suite")"
    if [ "${k:-0}" -gt 0 ]; then
      GATE_BLIND_RUN+=("e2e $suite|收尾记了 SKIP=$k：套件自己登记过的跳过（原因在套件输出里），不在 PASS=$n 里")
    fi
  fi
}

# 探针⑩：`run_e2e` 的「退出码非零 ⇒ 红」还在判。给判法脚本两个参数 ⇒ 它在参数校验那一步 `exit 2`
#   并把参数原样回显（不跑 npm）；参数里带着 `合计 PASS=7` ⇒ 读数抓得到，掏掉退出码那条就会落到绿行。
gate_selftest_e2e() {
  local GATE_PROBE=1   # 同 `gate_selftest`：探针不受 `GATE_ONLY` 影响
  local probe
  probe="$(run_e2e '自检⑩ 合计 PASS=7 GATE-PROBE-J' 2>&1)"
  gate_assert_judged 自检⑩ "$probe" GATE-PROBE-J "run_e2e 的「退出码非零 ⇒ 红」"
}
gate_selftest_e2e

# e2e 的被测对象是后端二进制 ⇒ 先编出来（`backend` 那格的 `cargo test` 只编 test 版，不产 `debug/cc-monitor-backend`）。
# 编不出来 ⇒ 前置自己按红记、印编译原文，并删掉上一趟留下的那一份（各套随后找不到被测对象，也各自 fail-closed 红）。
gate_e2e_wanted() {
  if [ -z "$GATE_ONLY" ]; then return 0; fi
  local tok
  for tok in $GATE_ONLY; do
    case "$tok" in e2e) return 0 ;; esac
    if grep -qE "^run_e2e $tok\$" "$0"; then return 0; fi
  done
  return 1
}
gate_prep_build() { ( cd src/backend && gate_yield cargo build --bin cc-monitor-backend ); }
gate_exec_prep() {
  gate_now_ms > "$GATE_K.t0"
  # 编完当场留一份给 e2e（`ccm-shim.sh` 照 `CCM_E2E_BACKEND_BIN`）：同一棵 target 里随后 `backend` 那一格的 `cargo test`
  #   会把 `debug/cc-monitor-backend` 换成带测试档特性的那一份。先拷到旁边再改名换上：`env-sandbox` 的内层门禁也走这一步，
  #   外层那几套此刻正跑着这一份 ⇒ 不先删、不就地写（正在跑的进程留着旧的那一份，新起的拿到同源同编法的新一份）。
  # 编、拷、换任一步失败 ⇒ 这时才删掉留着的那一份（上一趟的旧字节不许冒充这一趟），退出码照实记下，判的那半按红记。
  local rc
  { "$@" \
      && mkdir -p "${CCM_E2E_BACKEND_BIN%/*}" \
      && cp -f "${CARGO_TARGET_DIR:-.build/backend}/debug/cc-monitor-backend" "$CCM_E2E_BACKEND_BIN.$$" \
      && mv -f "$CCM_E2E_BACKEND_BIN.$$" "$CCM_E2E_BACKEND_BIN"; } > "$GATE_K.out" 2>&1
  rc=$?
  [ "$rc" -eq 0 ] || rm -f "$CCM_E2E_BACKEND_BIN" "$CCM_E2E_BACKEND_BIN.$$"
  printf '%s' "$rc" > "$GATE_K.rc"
  gate_now_ms > "$GATE_K.t1"
}
gate_judge_prep() {
  gate_cell_read e2e-prep || return 0
  GATE_PREP_MS="$(( GATE_C_T1 - GATE_C_T0 ))"
  if [ "$GATE_C_RC" -eq 0 ]; then
    printf '  ·    %-14s %s\n' "e2e 前置" "build 后端二进制（e2e 那几套与 env-sandbox 的被测对象；$(gate_fmt_ms "$GATE_PREP_MS")）"
    return 0
  fi
  printf '  FAIL %-14s %s\n' "e2e 前置" "build 后端二进制退出码 $GATE_C_RC（e2e 那几套没有被测对象；上一趟留下的那一份已删）"
  fails+=("e2e 前置（cargo build 后端二进制退出码 $GATE_C_RC —— e2e 那几套与 env-sandbox 没有这一趟的被测对象）")
  gate_diag "e2e 前置" "$GATE_C_OUT"
}

# 探针⑬ · e2e 前置编不出来 ⇒ 红，且上一趟留下的那一份不留着冒充：喂一条必败的「编」（印哨兵、退 101），
#   被测对象的路径换成探针自己的、先放一份「旧的」。两侧都断：红了（fails 多了一条）· 旧的那一份没了 · 哨兵在诊断里。
gate_selftest_prep() {
  local GATE_PROBE=1 probe ex
  printf -v ex '%q ' gate_exec_prep bash -c 'echo GATE-PROBE-M; exit 101'
  probe="$(
    CCM_E2E_BACKEND_BIN="$GATE_CELL_DIR/probe-e2e-backend"
    : > "$CCM_E2E_BACKEND_BIN"
    fails=()
    gate_cell 自检⑬ "$ex" gate_judge_prep
    [ -e "$CCM_E2E_BACKEND_BIN" ] && echo "PROBE-STALE-KEPT"
    printf 'PROBE-FAILS=%s\n' "${#fails[@]}"
  2>&1)"
  case "$probe" in
    *PROBE-FAILS=0*) fails+=("gate 自检⑬（e2e 前置编不出来却没按红记 —— e2e 那几套会拿上一趟的旧二进制照跑、照绿）") ;;
  esac
  case "$probe" in
    *PROBE-STALE-KEPT*) fails+=("gate 自检⑬（e2e 前置编不出来时上一趟的被测对象还留着 —— 套件拿旧字节冒充这一趟的）") ;;
  esac
  case "$probe" in
    *GATE-PROBE-M*) ;;
    *) fails+=("gate 自检⑬（e2e 前置编不出来时诊断里没有编译的原文 —— 红了说不出为什么）") ;;
  esac
}
gate_selftest_prep

# ── 「后端 Rust」道：`src/backend` 那一棵（一把 target 锁）；先编 e2e 的被测对象，e2e 那几条道等它 ──
gate_lane 后端Rust

if gate_e2e_wanted; then
  gate_cell e2e-prep "gate_exec_prep gate_prep_build" gate_judge_prep
else
  printf '  ·    %-14s %s\n' "e2e 前置" "跳过（GATE_ONLY 一套 e2e 都没点 ⇒ 不白编那一趟 cargo build）"
fi

# 后端那一棵 workspace（`cc-monitor-backend` ＋ 拨号核心 `ssh-dial`）：缺省成员只有后端 ⇒ 带 `--workspace`，逐行求和、另判包的集合。
# 目标只要库 · bin · bench（bench 冒烟档）：各包的 doctest 全是 0 条，不点名就白跑一趟 doctest（约 7 s）。
gate_backend_libs() { gate_workspace_libs src/backend; }
run_gate_sum backend gate_backend_libs \
         gate_cargo_test_nonet src/backend --workspace --lib --bins --benches
# ── `rotation-500`：轮换一致性的大样本（#22 · #26 · #36 各 500 组；常规那一趟里只跑 20 · 5 · 2 组）──
# 测试档的 Rhai 慢几十倍（100 组二十多分钟）⇒ 用 `perf` 档（发布档的优化、不做 LTO，后端 Cargo.toml 里那一节）单编一趟、只跑这一条。
# gate-affected 里只在改到轮换那几处时点到（map 的 @rotation500），全量里恒跑。
run_gate rotation-500 '判过的条数 = 1（一条测试里 #22 · #26 · #36 各 500 组随机设置 ＋ 事实，逐发判与推演两边比）；perf 档编、无网沙箱里跑' \
         gate_cargo_test_nonet src/backend --profile perf -p backend-accounts --lib -- --ignored --exact rotation::rules::decide::tests::consistency_500_groups
# clippy-backend 排在 deadcode-backend 前面：死代码那一格读它这一趟的输出（见壳那棵的 `clippy` / `deadcode`）。
run_gate clippy-backend '不是数出来的数：`cargo clippy --workspace --all-targets` 只有绿/红两态，射程 = `src/backend` 那一棵 workspace（后端 ＋ 拨号核心）的全部 target，与 `ci.yml` 的 `backend` job 那一步同一条命令（这里另加 `--message-format=json` 给 deadcode-backend 读；不带 `-D warnings` ⇒ 只有 deny 档的 lint 与编译错红）' \
         gate_clippy clippy-backend backend src/backend
run_gate deadcode-backend '不是数出来的数：读 clippy-backend 同一趟的输出（`src/backend` 整棵 workspace 的全部 target，含 test 档），`dead_code` 诊断零条才绿，有就逐条列出来；主包的库面对外只有 `run`（模块全私有），非 test 那一档里 `pub` 项零读者也报' \
         gate_deadcode deadcode-backend backend src/backend cc_monitor_backend

# ── `winchk-backend`：`src/backend` 在 Windows 上编不编得过 ──
# CI 用 `-msvc`、本格用 `-gnu`（沙箱里没有 zig，`ring` 的 build script 缺 `lib.exe`）。这一族错是 `cfg(unix)` 那一维
#   （`std::os::unix` · `libc::utimensat` 之类），与 ABI 无关，两者等价；MSVC ABI 专属的那一类只有 CI 有。
# `--all-targets` 是承重的：这类错会全落在 test 档、生产段照样编得过。不带 `--locked`，与 CI 那一步一致。
# 跑的是 clippy（含 check）：`src/backend/clippy.toml` 里只在 Windows 那一支认得出的那几条（后端不拉窗）只有这一格看得见。
#   不带 `-D warnings`，与 `clippy-backend` 一样只有 deny 档的 lint 与编译错红。
run_gate winchk-backend '不是数出来的数：`cargo clippy --all-targets --target x86_64-pc-windows-gnu` 只有绿/红两态。射程 = `src/backend` 那一棵 workspace（后端 ＋ 拨号核心）的**生产段 ＋ test 档**（云端那 10 个错全在 test 档，所以 `--all-targets` 是承重的），连 `clippy.toml` 里 Windows 那一支才解得出的禁用路径（后端不拉窗）。⚠ 本格用的是 `-gnu`，云端用的是 `-msvc`（沙箱里没有 zig，`ring` 的 build script 缺 `lib.exe`）⇒ **MSVC ABI 专属的那一类本行盖不到**；`src/frontend/shell` 那棵树由上面 winchk 那一格盖' \
         bash -c 'cd src/backend && out=$(cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu 2>&1); rc=$?; if [ "$rc" -ne 0 ]; then printf "%s\n" "$out"; exit "$rc"; fi; printf "%s\n" "$out" | tail -2; echo "winchk-backend: 1 passed"'

# ── `muslbuild`：远端 Linux 那一格 —— 两个 musl target 编得出静态字节 ──
# 与发版那一步同一条配方：都调 `re-embed.sh --build-only`（配方只住那条命令）；编哪几个 target 读它印的那几行。
# 买不到「在真远端上跑得起来」，也不编 test 档（只编 bin）；本机的 zig 未必是 `release.yml` 钉的那一版。
run_gate muslbuild '不是数出来的数：`re-embed.sh --build-only` 编的那几个 musl target 各一份字节，只有绿/红两态。⚠ 买的是「发版那条配方在本机编得出静态字节」，不买「在真远端上跑得起来」、不买 test 档（只编 bin）。每个 target 的字节里要认得出 mimalloc（远端版换过分配器：源码那一半由 `allocator_guard` 判，字节这一半本格判，认法是它自带的报错前缀 `mimalloc: `）。⚠ 用的是本机的 zig（版本印在末行），未必是 `release.yml` 钉的那一版' \
         bash -c 'out=$(bash tests/scripts/re-embed.sh --build-only 2>&1) || { printf "%s\n" "$out" | tail -20; echo "musl: re-embed.sh --build-only 编不过"; exit 1; }; ts=$(printf "%s\n" "$out" | sed -n "s/^==> cargo zigbuild .* --target \(.*\)$/\1/p"); [ -n "$ts" ] || { echo "musl: re-embed.sh --build-only 一个 target 都没编"; exit 1; }; n=0; for t in $ts; do grep -qa "mimalloc: " ".build/backend/$t/release/cc-monitor-backend" || { echo "musl: $t 的字节里认不出 mimalloc（分配器没换上）"; exit 1; }; n=$((n+1)); done; printf "muslbuild: %s passed（re-embed.sh --build-only 编的 %s 个 target，字节里都认得出 mimalloc，zig $(zig version)）\n" "$n" "$n"'

# ── `androidbuild`：拨号核心（`src/comms/ssh-dial`，手机也链）编得过手机那两个 target ──
# android 不算 linux：拨号核心的平台分叉各臂穷举、不写「其余平台」那一臂（`tcp_rtt.rs`）⇒ 漏了 android 那一臂，本格编不过。以后新写的 `not(linux)` 兜底那一形本格认不出。
# 工具链：NDK 版本住 `src/mobile/gradle.properties` 的 `ccm.ndkVersion`（手机构建同一份）；SDK 找法同 `mobile` 那一格（env.sh）。
# API 级别 26 = 手机的 minSdk。`cargo check` 不链接，`ring` 的 build script 仍要 NDK 的 clang 编它那几份 C。
gate_androidbuild() {
  (
    if [ -z "${ANDROID_HOME:-}" ]; then
      # shellcheck disable=SC1091  # 路径在仓里，shellcheck 不跟进
      . src/mobile/scripts/env.sh >/dev/null || { echo "androidbuild: 找不到 Android SDK —— 判不了"; exit 1; }
    fi
    v="$(sed -n 's/^ccm\.ndkVersion=//p' src/mobile/gradle.properties)"
    bin="$ANDROID_HOME/ndk/$v/toolchains/llvm/prebuilt/linux-x86_64/bin"
    [ -n "$v" ] && [ -x "$bin/aarch64-linux-android26-clang" ] || { echo "androidbuild: NDK ${v:-<gradle.properties 里没写>} 不在 $ANDROID_HOME/ndk/ —— 判不了"; exit 1; }
    n=0
    for t in aarch64-linux-android x86_64-linux-android; do
      u="${t//-/_}"
      env "CC_$u=$bin/${t}26-clang" "AR_$u=$bin/llvm-ar" "CARGO_TARGET_${u^^}_LINKER=$bin/${t}26-clang" \
        bash -c 'cd src/backend && cargo check -p ssh-dial -p deploy --target "$1" 2>&1' _ "$t" || { echo "androidbuild: $t 编不过"; exit 1; }
      n=$((n+1))
    done
    echo "androidbuild: $n passed（拨号核心两个 android target 各一趟 cargo check，NDK $v）"
  )
}
run_gate androidbuild '不是数出来的数：拨号核心（`ssh-dial`）对 `aarch64-linux-android` · `x86_64-linux-android` 各一趟 `cargo check`，只有绿/红两态。⚠ 只编不链、不跑；平台分叉各臂穷举，漏了 android 那一臂本格红；新写的 `not(linux)` 兜底那一形认不出；后端整包不编（手机只链拨号核心）' \
         gate_androidbuild

# ── 「前端」道（与下面「覆盖率」道）：读 `src/frontend/ui/generated/` 的那几格，等 `cargo` 与 `backend` 两格写完它 ──
gate_lane 前端 after cargo backend

# ── `generated`：改了 Rust 不跑生成，这里红 ──
# 判据本体 `tests/scripts/generated-drift.sh`（quick-check 末尾也调它）：每个 `generated/` 目录下与 HEAD 不同或还没跟踪的文件。
# 位置是承重的：必须在 `cargo` 与 `backend` 两格都跑完之后（「前端」道 after 它俩）—— 两格的 `cargo test --lib` 里都有 ts-rs 导出测试，跑过它们生成物才按当前 Rust 源重写过；
#   排在前面判的是没重写的树，恒绿；与它们并发则读到截了一半的文件（ts-rs 截断再写）。
# 看不见的：内容对不对（只比 HEAD）。
# 本格不走 `run_gate`，`gate_wants` / `gate_cell` 手接；漏接这一格就不进 `GATE_RAN`，裁决行里少它。
gate_exec_generated() {
  gate_now_ms > "$GATE_K.t0"
  ( gate_yield bash tests/scripts/generated-drift.sh ) > "$GATE_K.out" 2>&1
  printf '%s' "$?" > "$GATE_K.rc"
  gate_now_ms > "$GATE_K.t1"
}
gate_judge_generated() {
  local gen_rc
  gate_cell_read generated || return 0
  gen_rc="$GATE_C_RC"
  gate_ran generated "$GATE_C_T0" "$GATE_C_T1"
  case "$gen_rc" in
    0) printf '  ok   %-14s %s\n' "generated" "与 Rust 源一致（cargo 与 backend 两格跑完之后再判的；$(gate_took generated)）" ;;
    1)
      printf '  FAIL %-14s %s\n' "generated" "生成物与 Rust 源不一致（下面这几份与提交的不同或没跟踪）："
      printf '%s\n' "$GATE_C_OUT"
      fails+=("generated（生成物与 Rust 源不一致 —— 生成物只在合并树里重打：在合并树跑 npm run gen:types（--write 只认 tests/scripts/tree-facts.sh 登的合并分支）再提交；施工分支不提交重打的生成物）")
      ;;
    *)
      # 退出码既不是 0 也不是 1（2：不在 git 仓里）⇒ **判不了**。不许当成绿。
      fails+=("generated（退出码 $gen_rc —— 判不了，不许当成绿：$GATE_C_OUT）")
      ;;
  esac
}
if gate_wants generated; then
  gate_cell generated gate_exec_generated gate_judge_generated
fi

# ── `tsc`：类型检查（`npm run build` 的前一半）──
# `npm` 那格的 tsx 与 vitest 只转译、不做类型检查，纯类型错误在那里一条都不红。`vite build` 与 `cargo tauri build` 本格盖不到。
# 第二条判定：程序面没被掏空 —— 空程序上 tsc 也退 0。`--listFiles` 真读进的仓内 `.ts`/`.tsx`/`.mts` 份数
#   与盘上份数同一趟现打、恒等对账，一个都不写死。
run_gate tsc '不是「几条断言过了」：这个数是这一趟真读进 tsc 程序的仓内 `.ts`/`.tsx`/`.mts` 份数，并与盘上 `src` ＋ `tests` 下现打的份数恒等对账（与 `tsconfig.json` 的 include 同一个面）—— include 被收窄时两边不再相等。⚠ 只判类型（`npm run build` 的前一半）；`vite build` 与 `cargo tauri build` 那两段、以及仓根那几份不在 include 里的 `.ts`（`vite.config.ts` / `vitest.config.ts`），本行一概盖不到' \
         bash -c 'out=$(node_modules/.bin/tsc --noEmit --listFiles 2>&1); rc=$?; \
want=$(find src tests -type f \( -name "*.ts" -o -name "*.tsx" -o -name "*.mts" \) | wc -l | tr -d " "); \
got=$(printf "%s\n" "$out" | grep -v "/node_modules/" | grep -cE "/(src|tests)/.*\.(ts|tsx|mts)$"); \
printf "tsc: 盘上现打 %s 份仓内 .ts，这一趟真读进程序的 %s 份\n" "$want" "$got"; \
printf "%s\n" "$out" | grep -E "error TS" | head -60; \
if [ "$rc" -ne 0 ]; then printf "tsc: 退出码 %s —— 类型没编过。它就是 npm run build 的第一步，红着这棵树发不出产物\n" "$rc"; exit "$rc"; fi; \
if [ "$got" -ne "$want" ]; then printf "tsc: 真读进程序的 %s 份 != 盘上现打的 %s 份 —— tsconfig 的 include 被掏空或收窄了。空程序上 tsc 退出码也是 0，「一个文件都没检」与「全检过了」在退出码上一模一样，所以一律按红记\n" "$got" "$want"; exit 1; fi; \
printf "tsc: %s passed（仓内 %s 份 .ts 全部过 tsc --noEmit；两个数同一趟现打）\n" "$got" "$want"'

# 「判不了就记成跳过」的那几份（量具跑不起来时用例经 `ctx.skip` 收场）：门禁这一侧要它们一条都没跳、且真跑到过 ——
#   不然量具一坏，那几条就成了「跳过」、整格照绿。名单住这里；读的是这一趟 vitest 另写的 JSON 报告（`GATE_NPM_JSON`）。
GATE_NPM_NO_SKIP=(tests/copy/copy-ledgers.vitest.ts)
GATE_NPM_JSON=.build/gate/npm-vitest.json
gate_after_npm() {
  local f="$GATE_NPM_JSON" said
  if [ ! -f "$f" ] || [ "$(stat -c %Y "$f")" -lt "$(( GATE_C_T0 / 1000 ))" ]; then
    fails+=("npm（这一趟 vitest 没写出 $f —— 认不出哪几条记成了跳过，判不了，按红记）")
    return 0
  fi
  if ! said="$(node -e '
const [f, ...must] = process.argv.slice(1);
const r = JSON.parse(require("fs").readFileSync(f, "utf8"));
const bad = [];
for (const rel of must) {
  const hit = r.testResults.filter((t) => t.name.replace(/\\/g, "/").endsWith("/" + rel));
  const all = hit.flatMap((t) => t.assertionResults);
  const ran = all.filter((a) => a.status === "passed").length;
  const not = all.filter((a) => a.status !== "passed" && a.status !== "failed").map((a) => `${a.fullName}（${a.status}）`);
  if (ran === 0) bad.push(`${rel} 一条都没真跑到`);
  for (const x of not) bad.push(`${rel} 里「${x}」没判到`);
}
if (bad.length) { console.log(bad.join("；")); process.exit(1); }
' "$f" "${GATE_NPM_NO_SKIP[@]}" 2>&1)"; then
    fails+=("npm（判不了就记成跳过的那几份这一趟有没判到的 —— ${said:-<node 没说原因>}）")
  fi
  rm -f "$f"
}
run_gate npm '`npm test`（＝ `vitest run`，前端测试只此一套）这一趟真跑过的条数；另判 `GATE_NPM_NO_SKIP` 那几份一条都没记成跳过' \
         gate_vitest_share npm test -- --reporter=default --reporter=json --outputFile.json="$GATE_NPM_JSON"

# ── `coverage`：`ci.yml` 的 `frontend` job 里那两步覆盖率 ─────────────────────
# 覆盖率逐文件地板（`tests/scripts/assert-coverage-floors.mjs`）点名具体文件：文件被删或改名而清单还点着它，本格红。
# 按步骤名从 `ci.yml` 现取原样跑（`audit` 同法，在「静态」道），地板与清单只住它们自己的文件。
# 自己一条道，与 `npm` 那格同时跑：两趟 vitest 都读写 `node_modules/.vite` 下的结果缓存，而 vitest 读它不设防
#   （读到另一趟写了一半的 JSON 当场抛）⇒ 并跑时本格在一层挂载命名空间里换一个自己的 `node_modules/.vite`。
gate_private_vite() {
  local t rc
  if [ "$GATE_PAR" != 1 ]; then "$@"; return; fi
  t="$(mktemp -d "$GATE_CELL_DIR/vite.XXXXXX")" || return 1
  mkdir -p node_modules/.vite || return 1
  export -f gate_ci_steps gate_ci_step_body
  bwrap --dev-bind / / --bind "$t" "$PWD/node_modules/.vite" --die-with-parent -- bash -c '"$@"' _ "$@"
  rc=$?
  rm -rf -- "$t"
  return "$rc"
}
gate_lane 覆盖率 after cargo backend
run_gate coverage '这一趟 vitest（带 v8 覆盖率）真跑过的条数：`ci.yml` 的 `coverage floor (vitest jsdom)`（`npm run coverage`，`vitest.config.ts` 里的全局阈值）＋ `coverage per-file floors + zero-coverage ratchet`（逐文件地板与零覆盖棘轮）两步原样跑。⚠ 与 `npm` 那格是同一批 vitest 文件再跑一遍（带插桩，慢一截）；覆盖率只量 `src/**/*.ts`，Rust 不进分母' \
         gate_vitest_share gate_private_vite gate_ci_steps coverage "coverage floor (vitest jsdom)" "coverage per-file floors + zero-coverage ratchet"

# 20 套摊成几条道（按热缓存时长大致拉平）；各套各在自己的网络命名空间与 `/tmp` 里，互不相见。
# `local-backend` 在壳里跑 `cargo test --lib`，等 `cargo` 那格编完再起，免得两条道抢壳的 target 锁。
gate_lane e2e-1 after e2e-prep
run_e2e backend-tmux-late-server
run_e2e tmux-target
gate_lane e2e-2 after e2e-prep
run_e2e backend-sessions-rewatch
run_e2e backend-cc-bus
run_e2e resume
run_e2e graylight-frames
run_e2e graylight-verdict
run_e2e resume-frames
gate_lane e2e-3 after e2e-prep
# `backend-gate2` · `local-backend` 按环境显式分支：版本门 / 没铺 `embedded-backends/` 的格记 SKIP 并说原因；
#   未登记的 SKIP 由套件自己判红（收尾 `[ "$skip" -eq 0 ] || exit 1`）。
run_e2e backend-gate2
run_e2e ccm-cli
# f40 套件点对地方的那两样（找主窗 · tab 行点击点）：假 xdotool，不起 app、不碰显示器；f40 套件本身要跑着的 dev app，不进门禁。
run_e2e f40-pick
# 答题 hook：沙箱常驻后端 ＋ hook 客户端，喂一份 PermissionRequest、答、撤（不起真 agent）。
run_e2e answer-hook
run_e2e inbound-frames
run_e2e ccm-contract-parity
# `p3t-local-tmux` 跑在 `bash -lic` 里、依赖本机登录 shell：套件自己的 fail-closed 前置罩住（解析到的不是本树那个二进制就 ABORT）。
run_e2e p3t-local-tmux
run_e2e ccm-print-parity
run_e2e backend-fork
# 文件管理面：经帧路径把文件管理那几条写命令各走一遍 ＋ 两个沙箱后端之间一趟传输（本机回环上一台私有 sshd 当远端）。
run_e2e files-manager
gate_lane e2e-4 after e2e-prep cargo
run_e2e local-backend

gate_lane env-sandbox after e2e-prep

# ── `env-sandbox`：在一台假开发机上，带着指向「真目录」「真口」的会话环境起一趟门禁 ─────────────
# 假开发机 = bwrap 撑着的一个新网络命名空间（命令用 nsenter 进去），默认中转口（`relay-route-core` 的 `PORT`）在里面听着；
# 「真目录」是一棵临时假家（日志目录 ＋ 哨兵 stderr.log ＋ 常驻后端的门牌目录），另有现找的三个空闲口。
# 带着指向它们的 `CCM_*` / `CLAUDE_CONFIG_DIR` / `ANTHROPIC_BASE_URL` / `TMUX` 起内层门禁，跑 `backend-tmux-late-server` · `tmux-target` 两套
# （`resume` 不行：它在假开发机上主动建连 49 次，④ 判红）。
# 判：① 内层门禁绿；② 假家前后逐份（路径 · 大小 · mtime）相同；③ 那三个口全程没有监听（`ss` 每 0.1 秒看一次）；
#   ④ 假开发机上 TCP 主动建连计数（`/proc/<pid>/net/snmp` 的 `ActiveOpens`）前后不变、假真口零连接。
# CI 上 e2e 不包 ⇒ 不造假开发机、④ 不判。
gate_env_sandbox() {
  local d p1 p2 p3 before after out rc w lis hold="" real="" rport="" o0="" o1="" hits="" ns=()
  command -v ss >/dev/null 2>&1 || { printf 'env-sandbox: 这台机器上没有 ss —— 看不了监听，判不了\n'; return 1; }
  if [ -n "$GATE_NONET_WHY" ]; then printf 'env-sandbox: 无网沙箱用不了（%s）—— 判不了\n' "$GATE_NONET_WHY"; return 1; fi
  d="$(mktemp -d "${TMPDIR:-/tmp}/gate-env-sandbox.XXXXXX")" || return 1
  mkdir -p "$d/cc/logs/backend" "$d/claude"
  printf 'sentinel\n' > "$d/cc/logs/backend/stderr.log"
  mkdir -p "$d/cc/run"
  if [ "${#GATE_NONET[@]}" -gt 0 ]; then
    rport="$(sed -nE 's/^pub const PORT: u16 = ([0-9]+);$/\1/p' src/common/relay-route-core/src/lib.rs)"
    case "$rport" in ''|*[!0-9]*) printf 'env-sandbox: relay-route-core 里抠不出默认中转口 —— 判不了\n'; rm -rf -- "$d"; return 1 ;; esac
    # 占位进程不接本格的输出管道（否则命令替换等不到 EOF）；bwrap 死了它不跟着死，收尾按它自己的 pid 杀。
    "${GATE_NONET[@]}" sh -c 'echo $$ > "$1"; exec sleep infinity' _ "$d.ns" </dev/null >/dev/null 2>&1 &
    for _ in $(seq 1 50); do [ -s "$d.ns" ] && break; sleep 0.1; done
    hold="$(cat "$d.ns" 2>/dev/null)"
    ns=(nsenter -t "${hold:-0}" -U -n --preserve-credentials)
    "${ns[@]}" python3 -c 'import socket, sys
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[2]))); s.listen(64)
log = open(sys.argv[1], "a", buffering=1); log.write("ready\n")
while True:
    c, peer = s.accept(); log.write("accept %d\n" % peer[1]); c.close()' "$d.real" "$rport" </dev/null >/dev/null 2>&1 &
    real=$!
    for _ in $(seq 1 50); do grep -q ready "$d.real" 2>/dev/null && break; sleep 0.1; done
    o0="$(gate_tcp_opens "$hold")"
  fi
  read -r p1 p2 p3 < <(${ns[@]+"${ns[@]}"} python3 -c 'import socket
s = [socket.socket() for _ in range(3)]
for x in s: x.bind(("127.0.0.1", 0))
print(*[x.getsockname()[1] for x in s])')
  before="$(find "$d" -printf '%P %s %T@\n' | sort)"
  ( while :; do ${ns[@]+"${ns[@]}"} ss -ltnH 2>/dev/null | awk '{print $4}' | grep -E ":($p1|$p2|$p3)\$"; sleep 0.1; done ) > "$d.listen" 2>/dev/null &
  w=$!
  out="$(${ns[@]+"${ns[@]}"} env CCM_RESIDENT=1 CCM_DATA_DIR="$d/cc" CCM_RELAY_PORT="$p2" \
             CCM_BACKEND_STDERR_LOG="$d/cc/logs/backend/stderr.log" CCM_HISTORY_METADATA="$d/cc/history.json" \
             CCM_APIKEY_CREDENTIALS="$d/cc/apikey.json" CLAUDE_CONFIG_DIR="$d/claude" \
             ANTHROPIC_BASE_URL="http://127.0.0.1:$p3" TMUX="$d/tmux.sock,1,0" \
             GATE_ONLY="backend-tmux-late-server tmux-target" \
             bash tests/scripts/gate.sh 2>&1)"; rc=$?
  kill "$w" 2>/dev/null; wait "$w" 2>/dev/null
  if [ -n "$rport" ]; then
    o1="$(gate_tcp_opens "$hold")"
    hits="$(grep -c '^accept' "$d.real")"
    kill "$real" ${hold:+"$hold"} 2>/dev/null; wait "$real" 2>/dev/null
  fi
  after="$(find "$d" -printf '%P %s %T@\n' | sort)"
  lis="$(sort -u "$d.listen" | tr '\n' ' ')"
  rm -rf -- "$d" "$d.listen" "$d.ns" "$d.real"
  if [ "$before" != "$after" ] || [ -n "${lis// /}" ]; then
    diff <(printf '%s\n' "$before") <(printf '%s\n' "$after") | head -20
    printf 'env-sandbox: 会话环境漏进去了 —— 假家有写入（上面的 diff）、或这几个口上出现过监听 [%s]\n' "${lis% }"
    return 1
  fi
  if [ -n "$rport" ] && { [ -z "$o0" ] || [ -z "$o1" ] || [ "$o0" != "$o1" ] || [ "$hits" != 0 ]; }; then
    printf 'env-sandbox: 测试进程连到了假开发机上 —— TCP 主动建连 %s → %s，假真口 %s 收到 %s 个连接（本机的 e2e 没被关进无网沙箱）\n' \
      "${o0:-?}" "${o1:-?}" "$rport" "${hits:-?}"
    return 1
  fi
  if [ "$rc" -ne 0 ] || ! printf '%s\n' "$out" | grep -q '^GATE: PARTIAL'; then
    printf '%s\n' "$out" | tail -30
    printf 'env-sandbox: 内层门禁退出码 %s、没有 PARTIAL 裁决 —— 判不了\n' "$rc"
    return 1
  fi
  if [ -n "$rport" ]; then
    printf 'env-sandbox: 1 passed（假家零写入、三个口零监听、假开发机上零连接（假真口 %s 收到 0 个）；内层门禁绿）\n' "$rport"
  else
    printf 'env-sandbox: 1 passed（假家零写入、三个口零监听；内层门禁绿。CI 上 e2e 不包，零连接不判）\n'
  fi
}
# 一个网络命名空间里内核记下的 TCP 主动建连数（`$1` 是住在那个命名空间里的一个进程）。
gate_tcp_opens() {
  awk '/^Tcp:/ { if (!h) { for (i = 1; i <= NF; i++) if ($i == "ActiveOpens") c = i; h = 1 } else if (c) print $c }' "/proc/$1/net/snmp" 2>/dev/null
}
run_gate env-sandbox '不是数出来的数：在一台假开发机（新网络命名空间）上带着指向假「真目录」「真口」的会话环境起一趟内层门禁（两套起后端 / ccm 的 e2e），零写入 ＋ 零监听 ＋ 零连接才绿' \
         gate_env_sandbox

gate_lane weak-net

# ── `weak-net`：弱网台架（建镜像 · 跑台架）──────────────────────────────────────────────────
# 台架全程在 docker 里自建网络造网况（宿主网卡不动）；要本机有 docker 与 `NET_ADMIN`。镜像已在就跳过建镜像。
# 判法同 `run_e2e`：退出码 0 ＋ `合计 PASS=<n> FAIL=0` ＋ `n > 0`（`tests/e2e/weak-net/assert-floor.sh`），不钉条数。
gate_weaknet() {
  local out rc
  bash tests/e2e/weak-net/build-image.sh || { printf 'weak-net: 建台架镜像失败\n'; return 1; }
  out="$(bash tests/e2e/weak-net/assert-floor.sh 2>&1)"; rc=$?
  printf '%s\n' "$out"
  [ "$rc" -eq 0 ] || return "$rc"
  printf 'weak-net: %s passed（台架跑完、FAIL=0）\n' "$(printf '%s' "$out" | grep -oE '合计 PASS=[0-9]+' | grep -oE '[0-9]+' | tail -1)"
}
run_gate weak-net '台架跑完且 FAIL=0（四维网况 ＋ SSH，改前/改后两个读数）。⚠ 要 docker；只量容器里自建网络上的网况，真远端、真 Windows 一概不在' \
         gate_weaknet

gate_lane 手机端

# ── `mobile`：手机端 app（`src/mobile`，Gradle 多模块）的构建 ＋ JVM 单测 ──────────────────────────────
# 工具链：外面给了 `JAVA_HOME` 与 `ANDROID_HOME` 就用（CI 的 setup-java / setup-android）；没给就 source
#   `src/mobile/scripts/env.sh`（探 `$HOME/android-dev`，Gradle 缓存也隔离在那里），找不到按红记。
# 跑：ktlint · detekt（带类型解析）· Android Lint（`:app:lintDebug`，error 一条就红；warning 不拦）·
#   各模块 JVM 单测（`:core-claude` · `:core-wire` 是纯 JVM 模块，要显式点）·
#   release 构建（R8 不许误删反射 / 原生库要的类；没有签名配置就产未签名的包）· debug 构建（模拟器那一份）。
#   两趟各编手机嵌的 Rust 核心那一个 ABI（release = arm64-v8a · debug = x86_64），打完核包里恰好那一个 ABI（`:app:verify<变体>Abis`）。
#   要 cargo ＋ 两个 android target ＋ NDK（版本住 `src/mobile/gradle.properties` 的 `ccm.ndkVersion`）。
# 判：Gradle 退出码是 0 ＋ 这一趟 test-results 里的条数 > 0（先清掉旧的 test-results；build cache 命中时 Gradle 照样还原它）。
# 不起模拟器：要设备的 androidTest 在下一格 `android-device`（同一条道、排在这一格后面）。
# 不进无网沙箱：Gradle 头一趟要下依赖；单测里只起 `/bin/sh`、全落临时目录，不连任何口、不碰 tmux。
# JUnit 报告（`<testsuite …>` 头，stdin 是整份 XML）的合计：印「<真跑到的> <记成跳过的>」；真跑到的 = tests − skipped（没写 skipped 记 0）。
#   一个 `<testsuite` 都没有 ⇒ 什么都不印（调用方当读不到）。不靠 bc（编译机上未必装）。
gate_junit_sum() {
  grep -oE '<testsuite [^>]*>' | awk '
    { t = 0; s = 0
      if (match($0, / tests="[0-9]+"/)) t = substr($0, RSTART + 8, RLENGTH - 9)
      if (match($0, / skipped="[0-9]+"/)) s = substr($0, RSTART + 10, RLENGTH - 11)
      n += t - s; k += s; c++ }
    END { if (c) print n + 0, k + 0 }'
}
gate_mobile() {
  local out="$PWD/.build/mobile" n k
  (
    cd src/mobile || exit 1
    if [ -z "${JAVA_HOME:-}" ] || [ -z "${ANDROID_HOME:-}" ]; then
      # shellcheck disable=SC1091  # 路径在仓里，shellcheck 不跟进
      . ./scripts/env.sh >/dev/null || { printf 'mobile: 找不到 Android 工具链（JDK ＋ SDK）—— 判不了\n'; exit 1; }
    fi
    rm -rf "$out"/*/test-results
    ./gradlew --no-daemon --console=plain --stacktrace ktlintCheck detektDebug :app:lintDebug testDebugUnitTest \
      :core-claude:test :core-claude:detektMain :core-wire:test :core-wire:detektMain :detekt-rules:test :app:assembleRelease :app:assembleDebug || {
      rc=$?
      # 打包那几步红而只有一句「A failure occurred …」时，盘满是头一个嫌疑：顺手印一行剩多少
      df -h . | tail -1 | sed 's/^/mobile: 盘 /'
      exit "$rc"
    }
  ) || return $?
  read -r n k <<< "$(cat "$out"/*/test-results/*/*.xml 2>/dev/null | gate_junit_sum)"
  printf 'mobile: %s passed（Gradle 各模块 JVM 单测合计、记成跳过的不算，读这一趟的 test-results；ktlint · detekt · Android Lint · release 构建也都绿）\n' "${n:-0}"
  [ "${k:-0}" -eq 0 ] || printf 'gate-skipped: JVM 单测里 %s 条记成跳过（assume · @Ignore），不在上面的条数里\n' "$k"
}
run_gate mobile '这一趟 Gradle test-results 里的单测条数（各模块合计）；同一格还跑 ktlint · detekt · Android Lint · release 构建（R8），那几步只有绿/红。不起模拟器：要设备的 androidTest 在 android-device 那一格' \
         gate_mobile

# ── `android-device`：手机端要设备的 instrumentation 测（androidTest，进全量门禁）──────────────────────────────
# 上一格不起模拟器；要设备的测不在任何一格里，就红了也没人看见。
# 起停：`tests/mobile-smoke/emu.sh up|down` —— 无头 KVM 模拟器，自己一个 `systemd-run --user --scope`（MemoryMax 10G，不设 MemoryHigh），
#   不占 heavy 的槽位；adb 用私有端口（默认 5139 / 模拟器 5592，与冒烟台架的 5137 / 5590 错开），不碰本机正在跑的 adb 与真手机。
#   AVD 默认建在这棵树的 `.build/android-device/avd`，`GATE_ANDROID_AVD_HOME` 可指别处（`gate-affected.sh` 经 `heavy.sh` 只清 `CCM_*` 等会话变量，不清它）。
# 跑：`src/mobile/scripts/android-test.sh`（唯一入口：装 app → `pm clear` 判成没成 → 三个模块的设备测；gradle 带 --no-daemon）。
# 判：退出码 0 ＋ 这一趟 connected 报告里真跑到的条数（tests − skipped）> 0（先清旧报告）。要台架的 `RustTransportTest` 没给台架参数就整份跳过：
#   全仓没有哪一处带参数跑它（手连台架时照它头注另跑）⇒ 跳过的不算进条数、几条印进射程，GATE_BLIND 登 `android-rust-transport`。
# 与 `mobile` 同一条道、排在它后面（两格共用 Gradle 的构建目录）。不进无网沙箱：Gradle 要读依赖缓存、模拟器要 KVM。
# CI 不跑（runner 上没有 KVM 模拟器）；没有 `systemd-run --user` 或 KVM 的机器上起不来 ⇒ 按红记（判不了 ≠ 绿）。
gate_android_device() {
  local out="$PWD/.build/mobile" emu="$PWD/tests/mobile-smoke/emu.sh" n k rc=0
  export CCM_SMOKE_BOX="$PWD/.build/android-device/box" \
    CCM_SMOKE_AVD_HOME="${GATE_ANDROID_AVD_HOME:-$PWD/.build/android-device/avd}" \
    CCM_SMOKE_ADB_PORT="${GATE_ANDROID_ADB_PORT:-5139}" CCM_SMOKE_EMU_PORT="${GATE_ANDROID_EMU_PORT:-5592}"
  (
    cd src/mobile || exit 1
    if [ -z "${JAVA_HOME:-}" ] || [ -z "${ANDROID_HOME:-}" ]; then
      # shellcheck disable=SC1091  # 路径在仓里，shellcheck 不跟进
      . ./scripts/env.sh >/dev/null || { printf 'android-device: 找不到 Android 工具链（JDK ＋ SDK）—— 判不了\n'; exit 1; }
    fi
    rm -rf "$out"/*/outputs/androidTest-results
    bash "$emu" up || { printf 'android-device: 模拟器没起来（看 %s/logs/emulator.log）—— 判不了\n' "$CCM_SMOKE_BOX"; exit 1; }
    eval "$(bash "$emu" env)"
    bash scripts/android-test.sh
  ) || rc=$?
  bash "$emu" down >/dev/null 2>&1 || true
  [ "$rc" -eq 0 ] || return "$rc"
  read -r n k <<< "$(find "$out" -path '*/outputs/androidTest-results/connected/*' -name 'TEST-*.xml' -exec cat {} + 2>/dev/null | gate_junit_sum)"
  printf 'android-device: %s passed（模拟器上的设备测，各模块 connected 报告合计、记成跳过的不算；跑前 pm clear 过 app 的数据）\n' "${n:-0}"
  [ "${k:-0}" -eq 0 ] || printf 'gate-skipped: 设备测里 %s 条记成跳过（RustTransportTest 没给台架参数那一份在内）\n' "$k"
}
run_gate android-device '这一趟模拟器上 connected 报告里的设备测条数（core-data · app · core-ssh 合计；core-ssh 要台架的那份没给参数就跳过、不算进条数，跳过几条印在射程里）。⚠ 要 KVM ＋ systemd --user' \
         gate_android_device

# 各道同时起跑、等齐，再按上面的顺序逐格判。
gate_lanes_run

# ── `tmux-default`：缺省 tmux server 全程没人碰 ─────────────────────────────────────────────
# 文件头那层挂载把 `/tmp/tmux-<uid>` 换成了这一趟的私有目录，里面的 `default` 是起跑前放好的一台假 server
#（会话 `gate-fake` ＋ 段外三格、后端段里一格「死后端」的已知钩子）。各格里该用的都是各自的私有 server，
# 谁裸调 `tmux`（不带 `-L` / `-S`）就连到这台上。判：① 默认位置上的 socket 仍是它（同一个 inode，隔离还在）；
# ② 它的 `-v` 日志里，起跑那两个客户端之外一个新客户端都没有；③ 快照（pid · 全局钩子 · 会话 · 会话选项与钩子）
# 与起跑时逐字相同 —— 后端装钩子、清死槽、给会话打标都会改它。外来连接按「落在哪一格 · 发的什么命令」归并印出来。
# ④ 私有目录里除了 `default` 再没有还活着的 server：各格起的私有 server（e2e 套件经 shim 钉的、命令自己带
# `-L` / `-S` 盖掉钉的名字起的）都该在那一格收尾时关掉；跑到这里还连得上的就是收尾漏关的 —— 逐台印名字与 pid、关掉、判红。
# 只读假的那台与私有目录；用户真那台在挂载外面，本格碰不到也不去读。放在最后一格：前面各格都跑完了再判。
gate_tmux_default() {
  local s n now base t at cwd w g a b nm left
  [ -n "${GATE_TMUX_HOME:-}" ] || { printf 'tmux-default: 没换 tmux 目录（CI 上不换）—— 没有假的缺省 server，判不了\n'; return 1; }
  s="$GATE_TMUX_HOME/default"
  if [ "$(stat -c %d:%i "/tmp/tmux-$(id -u)/default" 2>/dev/null)" != "$(stat -c %d:%i "$s" 2>/dev/null)" ]; then
    printf 'tmux-default: /tmp/tmux-%s/default 已经不是起跑时那台假 server（被删 / 换掉了）\n' "$(id -u)"; return 1
  fi
  base="$(cat "$GATE_TMUX_HOME.log/base")"
  n="$(cat "$GATE_TMUX_HOME.log"/tmux-server-*.log 2>/dev/null | grep -cE '^[0-9.]+ new client ')"
  if [ "$n" != 2 ]; then
    printf 'tmux-default: 缺省 server 上来过 %s 个外来客户端（起跑那 2 个之外）：\n' "$(( n - 2 ))"
    cat "$GATE_TMUX_HOME.log"/tmux-server-*.log |
      awk '$2 == "new" && $3 == "client" { if (++c > 2) tm[$4] = $1 }
           $4 == "IDENTIFY_CLIENTPID" && ($3 in tm) { who["client-" $5] = tm[$3]; delete tm[$3] }
           $2 == "message:" && ($3 in who) { t = who[$3]; $1 = $2 = $3 = $4 = ""; print t, substr($0, 5) }' |
      while read -r t cwd; do
        at="${t%%.*}${t#*.}"; at="$(( ${at:0:13} ))"; w=""
        # 并发跑时一个时刻可能落在几格的起止里：全列。
        for g in "${GATE_WIN[@]}"; do
          read -r a b nm <<<"$g"; if [ "$at" -ge "$a" ] && [ "$at" -le "$b" ]; then w="${w:+$w | }$nm"; fi
        done
        w="${w:-（不在任何一格里）}"
        printf '  · %s · %s\n' "$w" "${cwd:0:48}"
      done | sort | uniq -c | head -80
    return 1
  fi
  now="$(gate_tmux_snap "$s")"
  if [ "$now" != "$base" ]; then
    diff <(printf '%s\n' "$base") <(printf '%s\n' "$now") | head -30
    printf 'tmux-default: 缺省 server 的钩子 / 会话 / 会话选项与起跑时不同（上面的 diff）\n'; return 1
  fi
  left="$(gate_tmux_reap_left "$GATE_TMUX_HOME")"
  if [ -n "$left" ]; then
    printf 'tmux-default: 各格跑完，私有 tmux 目录里还有这几台 server 活着（收尾漏关；已按 socket 关掉）：\n%s\n' "$left"
    return 1
  fi
  printf 'tmux-default: 1 passed（缺省 server 上零外来连接，钩子 %s 格、会话、会话选项与起跑时逐字相同；各格起的私有 server 一台不留）\n' \
    "$(printf '%s\n' "$base" | grep -c '^session-')"
}
run_gate tmux-default '不是数出来的数：整趟门禁跑完，挂载换进来的那台假的缺省 tmux server 零外来连接、钩子与会话原样不动才绿。⚠ 只盖门禁里跑的东西；单跑的 cargo test / e2e 不经门禁就没有这层挂载' \
         gate_tmux_default

# ── 射程：`GATE: OK` 那一行不对什么负责 ──────
# `键|说明`，条数现算。这是一张列不全的黑名单：保证列出来的这几条不会悄悄变成没人守的散文。只在 OK / PARTIAL 两支印。
GATE_BLIND=(
  "windows-runner|Windows runner 上才犯的那一族 —— 本门禁的 npm / tsc / e2e 全跑在 Linux 上，路径分隔符恒是 /，这一形本机在构造上红不了"
  "ci-job-shape|.github/workflows/*.yml 里那些 job 自己的形状 —— 装了哪条工具链、runner 是谁、缓存与 needs 怎么连、每一步的 if 条件。Linux 那几个 job 的命令就是调本脚本（GATE_ONLY），命令只住这里；但 job 的环境（apt 装了什么、runner 是谁）本门禁不判。release-gate 割走了 release.yml 的一部分（触发器、发布闸、产字节那条路、BUILD_ID 的抠法、工具链版本），上传清单与校验和算哪几份也对上了资产登记表；其余每一步（打包 · artifact 传递）仍然没人看；那些切片买的也只是「盘上这份文本满足这几条」"
  "msvc-abi|MSVC ABI 专属的那一类跨平台编译问题 —— 两格 Windows 交叉检查用的都是 -gnu（沙箱里没有 zig，ring 的 build script 缺 lib.exe）。只在 msvc 上才犯的毛病本门禁盖不到"
  "did-ci-actually-run|云端那条流水线到底跑没跑、绿没绿 —— 本门禁一次 gh run view 都不做。GATE: OK 说的是这棵树在本机这几格上的样子，不是它在云端的样子。ci.yml 的触发器只有 push(next，候选分支) 与 pull_request(main)，main 与标签上不起它（release.yml 的 ci-gate 照 head_sha 认 next 那一趟）；「先推候选分支、CI 全绿了才快进 main」那一步在推送时做（push-candidate.sh），不在本门禁里"
  "devsched-thread-line|开发调度线程上限那几条（tests/devsched/node/thread_cap*.rs 里的，名单现列）：门禁跑在用户命名空间里（bwrap），内核按命名空间记账号线程数、跟 /proc 数出来的整台的数不是一回事，判不了 ⇒ devsched 格 --skip 它们；只由快检（命名空间外）判"
  "android-rust-transport|core-ssh 的 RustTransportTest 要连台架，门禁不给台架参数 ⇒ 整份 assume 跳过（全仓没有哪一处带参数跑它，手连台架时照它头注另跑）；android-device 格的条数已减掉跳过的、跳过几条印在射程里"
)
gate_print_blind() {
  printf 'GATE: 射程 —— 上面那行只对它自己那几格负责；下面这 %s 件事**本门禁不看**：\n' "${#GATE_BLIND[@]}"
  local item
  for item in "${GATE_BLIND[@]}"; do
    printf '  不看  %-20s %s\n' "${item%%|*}" "${item#*|}"
  done
  # 这一趟现发现的：跑了却记成跳过的（不在各格绿行的条数里）
  if [ "${#GATE_BLIND_RUN[@]}" -gt 0 ]; then
    printf 'GATE: 这一趟另有 %s 处跑了却没判到（记成跳过，不在绿行的条数里）：\n' "${#GATE_BLIND_RUN[@]}"
    for item in "${GATE_BLIND_RUN[@]}"; do
      printf '  跳过  %-20s %s\n' "${item%%|*}" "${item#*|}"
    done
  fi
}

# 裁决行里的格名用短名（e2e 那批去掉 `ccm tests/e2e/` 前缀）；格数与名单都从 `GATE_RAN` 现算，不抄。
gate_short_names() {
  local n out=""
  for n in ${GATE_RAN[@]+"${GATE_RAN[@]}"}; do out="${out:+$out · }${n#ccm tests/e2e/}"; done
  printf '%s' "$out"
}
# 墙钟：这一趟合计 ＋ 最慢的几格（逐格的数在每一格的绿行上）。
gate_print_timing() {
  local total=$(( $(gate_now_ms) - GATE_T0 )) n ms line=""
  while IFS=$'\t' read -r ms n; do
    line="${line:+$line · }$n $(gate_fmt_ms "$ms")"
  done < <(for n in ${GATE_RAN[@]+"${GATE_RAN[@]}"}; do printf '%s\t%s\n' "${GATE_MS[$n]:-0}" "${n#ccm tests/e2e/}"; done | sort -rn | head -8)
  printf 'GATE: 墙钟 —— 合计 %s（其中 e2e 前置 %s）；最慢的几格：%s\n' "$(gate_fmt_ms "$total")" "$(gate_fmt_ms "$GATE_PREP_MS")" "${line:-（一格都没跑）}"
}

echo
gate_print_timing
# 拼错的 `GATE_ONLY` 是红，不是「少跑一格」。
gate_check_only
# 裁决：`OK` 只在一格没红且一格没跳时给。
if [ "${#fails[@]}" -eq 0 ] && [ "${#GATE_SKIPPED[@]}" -ne 0 ]; then
  # 刻意不印 `GATE: OK`：「跑过的全绿」与「全都跑过」是两句话。
  printf 'GATE: PARTIAL —— 跑过的那 %s 格全绿，但 GATE_ONLY 挡掉了 %s 格：%s\n' \
    "${#GATE_RAN[@]}" "${#GATE_SKIPPED[@]}" "${GATE_SKIPPED[*]}"
  echo "**这不是 GATE: OK，不许拿它出货。** 出货要的是不带 GATE_ONLY 的那一趟。"
  gate_print_blind
  exit 0
fi
if [ "${#fails[@]}" -eq 0 ]; then
  # 格数与点名从这一趟真判过的格现算。
  printf 'GATE: OK —— %s 格全绿（%s），可以出货\n' "${#GATE_RAN[@]}" "$(gate_short_names)"
  gate_print_blind
  exit 0
fi
# 分隔符不走 `IFS='；'`：IFS 按字节认，`；` 是 3 个字节，两格以上同红时会拼出坏字节。
joined=""
for f in "${fails[@]}"; do joined="${joined:+$joined；}$f"; done
printf 'GATE: FAIL —— %s\n' "$joined"
echo "**别提交**。先修，再重跑本脚本。"
exit 1
