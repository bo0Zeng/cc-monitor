#!/usr/bin/env bash
# auto-e2e F-E2(命令级整合):resume idle 就地复用（#75/#76）——真源命令构造 + 真 tmux + fake-claude,
# 断言 argv.log(CLAUDE_CONFIG_DIR + resume 命令) 与 `tmux ls` 孤儿数。**GUI 触发在门禁里不走**:
# 点 resume 要真开一个终端窗口(`platform/terminal.rs::open_local`),无头门禁不开窗,
# 故 argv 断言的诚实天花板 = 命令级(直接驱真源 builder)。见 tests/e2e/README。
#
# 每条边界:①用 `open-line-emit.sh` 取 app **真正会跑**的那一行(`session-open` 本体交出去的那一行,不重写);
# ②断言命令形状(复用 cc-<sid8> 名/无 new-session/无 -N/账号旗标);③真把该串跑到真 tmux(空 tmux 那一形照那台后端的做法键进 idle pane 的 sh);④断言 argv.log(sid 命中行的 CLAUDE_CONFIG_DIR + `--resume`)
# 与 `tmux list-sessions` 孤儿计数。红线:backend 零改(不跑它) / 隔离 CLAUDE_CONFIG_DIR 绝不碰真 ~/.claude。
. "$(cd "$(dirname "$0")" && pwd)/sandbox-env.sh"  # 无条件清掉继承来的 CCM_* / CLAUDE* / ANTHROPIC_* / TMUX* / CC_BUS_*
set -euo pipefail

# ── G-C（解 BACKLOG E41）：把整套件钉在**自己的 tmux server** 上 ──────────────────
# 此前这套件裸调 tmux ⇒ 在开发者机器上会**直接操作默认 socket 上的真实会话**，
# 所以它既进不了 CI 也不敢在有活会话的机器上跑（E41）。
#
# **两件事都必须做，缺一就不隔离**（2026-07-30 本机实测）：
#   ① `unset TMUX` —— 从 tmux 会话里跑这套件时，`$TMUX` 会让客户端连**外层那台 server**
#      并**完全忽略 `TMUX_TMPDIR`**（实测：设了 TMUX_TMPDIR 仍在默认 socket 上建出了会话）。
#      **这才是 E41 的实质**：不只是「缺 `-L`」，是「继承了 `$TMUX`」。
#   ② `TMUX_TMPDIR` 必须是**短路径** —— unix socket 路径上限 108 字节，指向长目录时
#      tmux 报 `File name too long`（实测在 scratchpad 那种长路径上必踩）。
#
# 这样做的好处是**零调用点改动**：套件里 84 处裸 `tmux` 一个都不用改，
# 也自动覆盖它 shell out 出去的东西（`ccm` 内部也是裸调 tmux）。
# `C7i` 隔离：走**共享原语**（`P0e` 08-12 抽出来的，原本这段在各套件里各抄一份）。
# 它把 `$BIN/tmux` shim 放进 PATH 最前、强插 `-L <本趟私有名>` —— 漏什么环境变量都打不偏。
# ⚠ 本套件此前靠 `TMUX_TMPDIR` 隔离，那是 `C7i` 逐字禁止的形态
#   （08-11 一条同形态的探针把用户 **9 个真实会话**打没了）。
# shellcheck source=tests/e2e/tmux-shim.sh
. "$(cd "$(dirname "$0")" && pwd)/tmux-shim.sh" e2eResume
# resume 交给终端的是一行 `ccm …` ⇒ 后端二进制以 `ccm` 之名上 PATH（要先 build：.build/backend/debug/cc-monitor-backend），沙箱无条件给。
# shellcheck source=tests/e2e/ccm-shim.sh
. "$(cd "$(dirname "$0")" && pwd)/ccm-shim.sh"
_gc_sock_cleanup() { tmux_shim_cleanup; ccm_shim_cleanup; }
# ─────────────────────────────────────────────────────────────────────────────

REPO="$(cd "$(dirname "$0")/../.." && pwd)"
# 这一趟写的东西都在这一个私有目录里（假 claude 只认 /tmp 底下作落点）：两趟同时跑，各收各的 pidfile、各删各的目录。
BOX="$(mktemp -d /tmp/e2e-resume.XXXXXX)" || { echo "ABORT: 建不出私有临时目录"; exit 2; }
trap 'rm -rf "$BOX"; _gc_sock_cleanup' EXIT   # 下面挂上 cleanup 之前就 ABORT 的那几处也删掉它
# 基座(不带 pin / unset CLAUDE_CONFIG_DIR)resume 时 fake-claude 落回它的缺省目录(模拟真 claude 落 ~/.claude)：
#   缺省目录由下面那层包装指进私有目录。
BASE_DEFAULT="$BOX/base-claude"
# 启动器路径要过 §47 的字符闸（只许 ASCII 那一族）；仓可能住在非 ASCII 的目录里⇒ 拷进 ASCII 的私有目录，外面套一层包装当启动器。
FAKE_DIR="$BOX/fake"
mkdir -p "$FAKE_DIR" && cp "$REPO/tests/e2e/fake-claude" "$FAKE_DIR/fake-claude.real" && chmod +x "$FAKE_DIR/fake-claude.real" \
  || { echo "ABORT: 假 claude 放不进私有目录"; exit 2; }
printf '#!/bin/sh\n: "${CLAUDE_CONFIG_DIR:=%s}"\nexport CLAUDE_CONFIG_DIR\nexec "%s" "$@"\n' "$BASE_DEFAULT" "$FAKE_DIR/fake-claude.real" > "$FAKE_DIR/fake-claude" \
  && chmod +x "$FAKE_DIR/fake-claude" || { echo "ABORT: 假 claude 的包装写不出"; exit 2; }
FAKE="$FAKE_DIR/fake-claude"
GEN="$REPO/tests/e2e/gen-idle-tmux.sh"

# 三个隔离 CLAUDE_CONFIG_DIR:remote/base(初始 live+idle 落这)、账号 A、账号 B(模拟两账号,#75/pin)。
REMOTE_DIR="$BOX/remote"
ACCT_A="$BOX/acctA"
ACCT_B="$BOX/acctB"
# 会话的工作目录：末段 `e2e-remote` 是后端铸名的来处（B6b 照它期望 `e2e-remote-cc`）。
CWD_DIR="$BOX/e2e-remote"

. "$REPO/tests/e2e/assert.sh"
SESSIONS=()  # 建过的 tmux 会话名,cleanup 兜底

cleanup() {
  set +e
  for s in "${SESSIONS[@]:-}"; do [ -n "$s" ] && tmux kill-session -t "=$s:" 2>/dev/null; done
  # 兜底:kill 掉可能残留的 fake-claude(隔离目录里的 pidfile)
  for d in "$REMOTE_DIR" "$ACCT_A" "$ACCT_B" "$BASE_DEFAULT"; do
    for pf in "$d"/sessions/*.json; do
      [ -f "$pf" ] || continue
      p="$(awk -F'[:,]' '{for(i=1;i<=NF;i++) if($i ~ /"pid"/){print $(i+1); exit}}' "$pf" 2>/dev/null)"
      [ -n "$p" ] && kill "$p" 2>/dev/null
    done
  done
  rm -rf "$BOX"
}
trap 'cleanup; _gc_sock_cleanup' EXIT

# drv <形> …:session-open 本体交出去的那一行(参数照旧:into-existing <sid> <名> <启动器> [号] · tmux-new <sid> <目录> <启动器> <名> [号] · direct <sid> <目录> <启动器> [号])。
emit() { bash "$REPO/tests/e2e/open-line-emit.sh" "$@"; }
drv() {
  local m="$1"; shift
  case "$m" in
    into-existing) emit shape=into-existing sid="$1" name="$2" launcher="$3" account="${4:--}" ;;
    tmux-new) emit shape=resume-tmux sid="$1" cwd="$2" launcher="$3" name="$4" account="${5:--}" ;;
    direct) emit shape=direct sid="$1" cwd="$2" launcher="$3" account="${4:--}" ;;
  esac
}

# fire_resume <cmd>:真把 app 会跑的那一行执行(建 tmux 的那几形 ccm 建完不接进去)。timeout 兜底。
fire_resume() { timeout "$WALL_CEILING_S" bash -c "$1" >/dev/null 2>&1 || true; }
# fire_into <会话名> <那一行>:空 tmux 那一形 —— 那台后端把这一行键进那个会话的窗格(`launch send-into`),这里照做。
fire_into() { tmux -u send-keys -t "=$1:" "$2" Enter >/dev/null 2>&1 || true; }

# 造一个 idle-tmux(灰):跑 fake-claude→拿 pid→kill→pane 落回 sh(会话+@ccm_sid 仍在)。回显 session 名。
make_idle() {  # <sid> <claude_dir>
  local sid="$1" dir="$2" sess="cc-${1:0:8}" pf p
  rm -rf "$dir"; mkdir -p "$dir/sessions" "$dir/projects"
  CLAUDE_CONFIG_DIR="$dir" CCM_E2E_FAKE_CLAUDE="$FAKE" bash "$GEN" "$sid" >/dev/null
  SESSIONS+=("$sess")
  _mi_dir="$dir"
  wall_until 'compgen -G "$_mi_dir/sessions/*.json" >/dev/null' || true
  pf="$(ls "$dir"/sessions/*.json 2>/dev/null | head -1 || true)"
  [ -n "$pf" ] && p="$(awk -F'[:,]' '{for(i=1;i<=NF;i++) if($i ~ /"pid"/){print $(i+1); exit}}' "$pf")"
  [ -n "${p:-}" ] || { echo "make_idle: fake-claude 未落 pidfile($dir)"; return 1; }
  kill "$p" 2>/dev/null || true       # claude 退 → idle(灰)
  _mi_p="$p"   # 等它真的退了（进程表里没有，或只剩待收的僵尸）
  wall_until '[ ! -d "/proc/$_mi_p" ] || grep -q ") Z " "/proc/$_mi_p/stat" 2>/dev/null' || true
  echo "$sess"
}

# 等 argv.log 里出现「sid 命中且含 --resume」的行,回显之(取最后一条)。超时非零。
wait_argv_resume() {  # <claude_dir> <sid>（上限是兜底的那一个数）
  local dir="$1" sid="$2" i hit
  for ((i=0; i<WALL_CEILING_S*2; i++)); do
    hit="$(grep -E "sid=$sid .*argv=--resume $sid" "$dir/argv.log" 2>/dev/null | tail -1 || true)"
    [ -n "$hit" ] && { echo "$hit"; return 0; }
    sleep 0.5
  done
  return 1
}

# tmux 里以 <base> 为前缀的 `-N` 孤儿计数(cc-<sid8>-2/-3…);base 自身不算孤儿。
# pipefail 安全:grep 无命中(=0 孤儿,正是好结果)会 exit 1 → `|| true` 吞掉,否则 set -e 误杀脚本。
orphan_count() {  # <base>
  local n
  n="$(tmux list-sessions -F '#{session_name}' 2>/dev/null | { grep -cE "^$1-[0-9]+$" || true; })"
  echo "${n:-0}"
}
session_exists() { tmux has-session -t "=$1:" 2>/dev/null && echo 1 || echo 0; }

# pin 账号落 export 指定目录；基座落 BASE_DEFAULT（上面那层包装）。cwd 目录须真实存在(tmux -c / cd &&)。

echo "== F-E2 resume 命令级整合套件（真源 builder + 真 tmux + fake-claude）=="
echo "repo=$REPO  remote=$REMOTE_DIR  acctA=$ACCT_A  acctB=$ACCT_B  base=$BASE_DEFAULT"
rm -rf "$ACCT_A" "$ACCT_B" "$BASE_DEFAULT"
mkdir -p "$ACCT_A/sessions" "$ACCT_A/projects" "$ACCT_B/sessions" "$ACCT_B/projects" "$BASE_DEFAULT/sessions" "$CWD_DIR"
# 点号起会话只经 `launch_account::pick`：号要选得了（`auth_ready`）⇒ 各放一份占位凭据（同 resume-backend-frames）。
printf '{}\n' >"$ACCT_A/.credentials.json"; printf '{}\n' >"$ACCT_B/.credentials.json"
# 账号 A / B 登记进沙箱家目录的账号清单（起会话按名字点号，ccm 照清单落那个目录）。
cat > "$CCM_SHIM_ACCOUNTS/accounts.json" <<JSON
{ "version": 1, "accounts": [
  { "name": "a", "configDir": "$ACCT_A", "isDefault": false },
  { "name": "b", "configDir": "$ACCT_B", "isDefault": false } ] }
JSON

# ── B1:远端 archived + idle-tmux(灰) → Resume(tmux) 就地复用 cc-<sid8>,无 -N 孤儿 ──────────
echo "-- B1 idle 就地复用(治 #76:复用名不产孤儿)--"
SID1="$(cat /proc/sys/kernel/random/uuid)"; S1="cc-${SID1:0:8}"
make_idle "$SID1" "$REMOTE_DIR" >/dev/null
CMD1="$(drv into-existing "$SID1" "$S1" "$FAKE" -)"
echo "   cmd: $CMD1"
if echo "$CMD1" | grep -qF "$CCM_ENTRY --resume $SID1 " && ! echo "$CMD1" | grep -q "new-session\|--ccm-tmux"; then
  ok "B1 键进 $S1 的是直路那一行、不建新会话(就地 resume,治 #76 根因)"
else bad "B1 命令未就地复用(含 new-session 或名不符)"; fi
BEFORE1="$(session_exists "$S1")"
fire_into "$S1" "$CMD1"
# 基座 resume(unset CLAUDE_CONFIG_DIR)→ fake-claude 落回自身默认目录(模拟真 claude 落 ~/.claude)。
if AL="$(wait_argv_resume "$BASE_DEFAULT" "$SID1")"; then ok "B1 argv.log 见 resume: $AL"; else bad "B1 上限内 argv.log 无 resume 行"; fi
ORPH1="$(orphan_count "$S1")"; AFTER1="$(session_exists "$S1")"
echo "   before=$BEFORE1 after=$AFTER1 orphan($S1-N)=$ORPH1 | ls: $(tmux list-sessions -F '#{session_name}' 2>/dev/null | grep "^${S1}" | paste -sd, -)"
if [ "$AFTER1" = 1 ] && [ "$ORPH1" = 0 ]; then ok "B1 复用后 $S1 仍在且孤儿数=0(无 cc-<sid8>-N,#76 治愈)"; else bad "B1 孤儿数=$ORPH1(#76 回归)或会话丢失"; fi

# ── B2:远端 archived(无 tmux) → Resume 新建 session,argv CLAUDE_CONFIG_DIR = 目标账号 A ──────
echo "-- B2 无 tmux → 新建 resume,注入账号 A 目录(直连 + tmux-new 两形态)--"
SID2="$(cat /proc/sys/kernel/random/uuid)"; S2="cc-${SID2:0:8}"
# 直连形态(resumeTab 路径):断言命令构造含账号 A 前缀(直连在前台跑 fake-claude 会阻塞,
# 执行验证交给下面非阻塞的 tmux-new 形态,两者共用同一个 Rust 载荷渲染,注入语义一致)。
CMD2D="$(drv direct "$SID2" "$CWD_DIR" "$FAKE" a)"
echo "   direct: $CMD2D"
echo "$CMD2D" | grep -q "^$CCM_ENTRY --resume $SID2 -- --ccm-agent claude --account a " && ok "B2 直连命令是一行 ccm、点名账号 A（--account a）" || bad "B2 直连命令缺账号 A"
# tmux-new 形态(resumeTabTmux 归档分支):新建 cc-<sid8> 会话,真执行 → argv 落 A。
CMD2T="$(drv tmux-new "$SID2" "$CWD_DIR" "$FAKE" "$S2" a)"
echo "   tmux-new: $CMD2T"
SESSIONS+=("$S2")
echo "$CMD2T" | grep -q "^$CCM_ENTRY --resume $SID2 -- --ccm-tmux=$S2 --detach --ccm-agent " && ok "B2 tmux-new 是一行 ccm：建 $S2、不带身份标" || bad "B2 tmux-new 命令形状不符"
fire_resume "$CMD2T"
if AL="$(wait_argv_resume "$ACCT_A" "$SID2")"; then
  echo "   argv(A): $AL"
  echo "$AL" | grep -q "CLAUDE_CONFIG_DIR=$ACCT_A " && ok "B2 新建 resume argv 落账号 A 目录($ACCT_A)" || bad "B2 argv CLAUDE_CONFIG_DIR≠A"
else bad "B2 上限内 A 目录 argv.log 无 resume(tmux-new)"; fi
[ "$(session_exists "$S2")" = 1 ] && [ "$(orphan_count "$S2")" = 0 ] && ok "B2 tmux-new 建出 $S2、无孤儿" || bad "B2 tmux-new 未建会话或有孤儿"

# ── B3:带账号 pin「用账号 B resume」→ argv CLAUDE_CONFIG_DIR = B(非 remote/base,非 A)──────────
echo "-- B3 pin 账号 B:idle 复用 + 注入 B 目录(两隔离账号验证)--"
SID3="$(cat /proc/sys/kernel/random/uuid)"; S3="cc-${SID3:0:8}"
make_idle "$SID3" "$REMOTE_DIR" >/dev/null
CMD3="$(drv into-existing "$SID3" "$S3" "$FAKE" b)"
echo "   cmd: $CMD3"
# 真正的路由证据是下面 argv 落 B 目录。
if echo "$CMD3" | grep -qF -- "--account b"; then
  ok "B3 pin 命令点名账号 B（--account b）"
else bad "B3 pin 命令缺 B 前缀"; fi
fire_into "$S3" "$CMD3"
if AL="$(wait_argv_resume "$ACCT_B" "$SID3")"; then
  echo "   argv(B): $AL"
  # 关键:argv 落 B 目录,且 remote/base 目录里**不该**有本 sid 的 resume(证明 pin 路由到 B 不是 base)
  echo "$AL" | grep -q "CLAUDE_CONFIG_DIR=$ACCT_B " && ok "B3 argv 落账号 B 目录($ACCT_B)" || bad "B3 argv CLAUDE_CONFIG_DIR≠B"
  if grep -qE "sid=$SID3 .*argv=--resume" "$REMOTE_DIR/argv.log" 2>/dev/null; then bad "B3 pin 泄漏:remote/base 目录也记到该 resume"; else ok "B3 pin 隔离:remote/base 目录无该 sid resume(不串号)"; fi
else bad "B3 上限内 B 目录 argv.log 无 resume"; fi

# ── B4:不带 pin → 基座（跟随判号在那台后端）──────────────────────────────
echo "-- B4 不带 pin:命令走基座(unset CLAUDE_CONFIG_DIR) --"
SID4="$(cat /proc/sys/kernel/random/uuid)"; S4="cc-${SID4:0:8}"
make_idle "$SID4" "$REMOTE_DIR" >/dev/null
CMD4="$(drv into-existing "$SID4" "$S4" "$FAKE" -)"
echo "   cmd: $CMD4"
echo "$CMD4" | grep -qF -- " -- --ccm-agent claude --base " && ok "B4 基座命令带 --base（ccm 清掉 shell 残留旧号,#75 复用变体逃生口）" || bad "B4 基座命令缺 --base"
# 不带 pin 时跟随落哪个号由那台后端判（`launch_account.rs::pick`，Rust 判据 ＋ ccm 端到端那一条钉着）。
fire_into "$S4" "$CMD4"
if AL="$(wait_argv_resume "$BASE_DEFAULT" "$SID4")"; then ok "B4 基座 resume 执行(argv 落默认隔离目录): $AL"; else bad "B4 上限内基座 argv 无 resume"; fi

# ── B6a:重复 resume 幂等(tmux-new create-gate:第二次 new-session 失败短路,不双 resume)──────
echo "-- B6a 重复 resume 幂等(create-gate 短路)--"
SID6="$(cat /proc/sys/kernel/random/uuid)"; S6="cc-${SID6:0:8}"
rm -f "$ACCT_A/argv.log"
CMD6="$(drv tmux-new "$SID6" "$CWD_DIR" "$FAKE" "$S6" a)"
SESSIONS+=("$S6")
fire_resume "$CMD6"; wait_argv_resume "$ACCT_A" "$SID6" >/dev/null || true
# 第二次:会话已存在 → new-session 2>/dev/null 失败 → && 短路跳过 send-keys。tmux 那几步是同步的 ⇒
#   它回来时建没建 `-N` 孤儿已经定了（不睡一会儿再看）。
fire_resume "$CMD6"
N6="$(grep -cE "sid=$SID6 .*argv=--resume" "$ACCT_A/argv.log" 2>/dev/null || true)"
echo "   argv resume 行数=$N6  orphan($S6-N)=$(orphan_count "$S6")  session=$(session_exists "$S6")"
[ "$N6" = 1 ] && [ "$(orphan_count "$S6")" = 0 ] && ok "B6a 幂等:仅 1 次 resume(第二次被 create-gate 短路)、0 孤儿" || bad "B6a 非幂等(resume 行数=$N6 或有孤儿)"

# ── B6b:tmux 已消失 → 回退新建(铸名口 base 空 → 复用 base 名新建)────────────────
#
# **这里是全套件唯一断言「生产侧 tmux 命名形状」的地方**：命名形状一改，这条期望值得同一处改，
# 否则断言恒假，连带下一条（拿老名字去 `session_exists`）也必然失败。
#
# 注意上面 B1..B6a 用的 `cc-<sid8>` **不是漏改**：那些名字是套件自己造的既存会话
# （`gen-idle-tmux.sh` 也造 `cc-<sid8>`），代表老前缀的会话 ——
# `tmux::is_ccm_tmux_name` 新旧两种前缀都认正是为了它们，所以那份夹具是**有效覆盖**，别顺手改掉。
echo "-- B6b tmux 已消失 → 回退新建 --"
SID7="$(cat /proc/sys/kernel/random/uuid)"
# 🔴 名字要可读、不带 id：从 **cwd** 派生的 `<项目名>-cc`。
# 名字由后端铸（`session-open-dir` 与 `ccm` 同一个 `plan::mint_tmux_name`：`<私有目录>/e2e-remote` ⇒ `e2e-remote-cc`，派生与避让的逐格归
#    `tests/backend/control/sessions/launch/ccm/plan_tests.rs`）；本套件不碰后端 ⇒ 这里用后端会铸的那个名字，改钉「它在建之前确实没被占」——
#    否则下面测到的是 create-gate 短路、不是回退新建。
EXPECT7="e2e-remote-cc"   # basename("$CWD_DIR") + `-cc`；撞名时才追加 `-2/-3`
FRESH="$EXPECT7"
[ "$(session_exists "$FRESH")" = 0 ] && ok "B6b 新名 $FRESH 建之前没被占（走的是回退新建，不是 create-gate 短路）" || bad "B6b $FRESH 建之前已存在"
CMD7="$(drv tmux-new "$SID7" "$CWD_DIR" "$FAKE" "$FRESH" -)"
# 后面两条查的是**真被建出来的那个**（`$FRESH`），不是我们期望的那个 —— 否则命名断言
# 一旦失败，这里会跟着报一条误导性的「没建会话」，把一个错误放大成两个。
SESSIONS+=("$FRESH")
fire_resume "$CMD7"   # new-session 是同步的：回来时会话建没建已经定了
[ "$(session_exists "$FRESH")" = 1 ] && [ "$(orphan_count "$FRESH")" = 0 ] && ok "B6b 回退新建出 $FRESH、无孤儿" || bad "B6b 回退未建会话或有孤儿"

# ── B6c:会话仍 live → 守卫不误动(create-gate 短路,不双 resume/不产孤儿)──────────────────────
echo "-- B6c 会话仍 live → create-gate 守卫不误动 --"
SID8="$(cat /proc/sys/kernel/random/uuid)"; S8="cc-${SID8:0:8}"
rm -f "$ACCT_A/argv.log"
# 先真起一个 live(fake-claude 常驻,不 kill)——模拟目标会话仍活
CMD8A="$(drv tmux-new "$SID8" "$CWD_DIR" "$FAKE" "$S8" a)"
SESSIONS+=("$S8")
fire_resume "$CMD8A"; wait_argv_resume "$ACCT_A" "$SID8" >/dev/null || true
N8_1="$(grep -cE "sid=$SID8 .*argv=--resume" "$ACCT_A/argv.log" 2>/dev/null || true)"
# 会话 live 时再发一次 tmux-new resume:new-session 失败短路 → 不再 resume(守卫)
fire_resume "$CMD8A"   # 同 B6a 第二次：tmux 那几步同步，回来时短路没短路已经定了
N8_2="$(grep -cE "sid=$SID8 .*argv=--resume" "$ACCT_A/argv.log" 2>/dev/null || true)"
echo "   resume 行数 起始=$N8_1 再触发后=$N8_2  orphan=$(orphan_count "$S8")"
[ "$N8_1" = 1 ] && [ "$N8_2" = 1 ] && [ "$(orphan_count "$S8")" = 0 ] && ok "B6c live 时再 resume 被守卫短路(行数仍=1)、0 孤儿" || bad "B6c 守卫误动(行数 $N8_1→$N8_2 或有孤儿)"

finish
