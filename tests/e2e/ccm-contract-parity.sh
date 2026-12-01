#!/bin/bash
# U9a「保住清单差分对拍」：把里那七条散文式的「U9 之后必须保住」，
# 变成会红的判据。跑的是**真 `ccm`**（= 后端二进制本体），不是 shim、不是手搓字符串。
#
# ★★ 被测对象是**后端二进制**：后端只有一个，没有单独的 bash 版 ccm。
#   `CCM` 指向 `cc-monitor-backend`（`argv[0]` basename 为 `ccm` 即进一次性模式）。
#   「去问另一个进程」那一族（账号目录从哪来 · 后端在不在位 · 后端坏了怎么兜 · 查找次序）
#   在同一个进程之下没有对象，不在这里测；「后端回的命令串不许被 shell 改写」是后端侧 Rust 判据
#   `control::sessions::launch::ccm::plan::tests::a_command_from_the_backend_is_never_rewritten_by_the_shell`。
#
# ## 为什么单独一套，而不是塞进既有五套
#
# 既有五套各有各的题目：`ccm-cli` 验 CLI 语法契约（全走 `--print`、全 `env -u TMUX`）、
# `ccm-print-parity` 验「渲染器的意图能被 ccm 接住」、`ccm-acceptance` 验真 tmux 行为、
# `ccm-pretrust` 验信任写入（当年还有一套验派生脚本那条路，随派生删了）。
# **没有一套比对「`--print` 说的」与「真跑做的」**——而那正是 U9b 搬决策时最容易漏的地方：
# `--print` 那段与真 exec 那段（那份已删的 bash `ccm` 里 `do_print` 分支 vs 其后的「非容器路径」段）
# 是两份手写副本，搬一份漏一份，今天不会红。**行号刻意不写** —— 它们改的时候就漂了三次。
#
# ## 三组
#
# - **A 组 print↔exec 环境差分**：同一组 flag，`--print` 那条串跑出来的环境，
#   必须与真跑出来的环境在「ccm 受控的那几个键」上逐字相等。
# - **B 组 `CCM_ENV`**：S10 七项里**唯一全仓零覆盖**的一项（摸底 `grep -rn CCM_ENV`
#   只命中 ccm 自己与计划文档）。它是「真正非 shell 不可」的那一条，U9b 之后也必须还在。
# - **C 组 `--ccm-probe` 契约**：首行**字面** `name=ccm`（认得出这是 ccm 的名片），`src/backend/control/sessions/launch/launch_render/ccm_invocation.rs::CLI_REQUIRED_CAPS` 靠 `capabilities=` 决定
#   渲不渲得出那一行 `ccm …`（渲不出来就拒，没有第二条路）。两处都只对**手写 fixture** 测过。
#   ⚠ 精确说法（审计订正）：当年派生脚本那套 e2e 间接盖住过 `detach`/`tmux-size` 两项（那套后来删了）。
#   **零覆盖的是**：首行 `name=ccm` · `version=` ·
#   `agents=` · 渲染器那 4 项无条件要的 `CLI_REQUIRED_CAPS`。少一项能力 ⇒ 那一行渲不出来、起会话被拒。
#
# ## 差分不能单独用（血泪 10 的形状）
#
# 「print == exec」两边一起坏掉时是绿的。所以每一条保住项**同时**有一条**绝对断言**
# （「它必须在」），差分只负责「两份副本不许分家」。
#
# 跑法：bash tests/e2e/ccm-contract-parity.sh   （npm run test:ccm-contract-parity）
. "$(cd "$(dirname "$0")" && pwd)/sandbox-env.sh"  # 无条件清掉继承来的 CCM_* / CLAUDE* / ANTHROPIC_* / TMUX* / CC_BUS_*
set -o pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
# ★★ 被测对象 = 后端二进制，**名字必须是 `ccm`**（`intercept` 认的是
#   `argv[0]` 的 basename）⇒ 在一次性目录里做一条叫 `ccm` 的软链指过去。
# 🔴 **fail-closed**：没 build 就响亮退出，不许静默回落到 PATH 上碰巧有的那一份。
CCM_NATIVE="${CCM_E2E_BACKEND_BIN:-${CARGO_TARGET_DIR:-$REPO/.build/backend}/debug/cc-monitor-backend}"
[ -x "$CCM_NATIVE" ] || {
  echo "::error::找不到原生入口 $CCM_NATIVE —— 先 \`cd src/backend && cargo build --bin cc-monitor-backend\`" >&2
  exit 2; }
CCMDIR="$(mktemp -d)"
ln -s "$CCM_NATIVE" "$CCMDIR/ccm"
CCM="$CCMDIR/ccm"

# ⚠ **原来这里有一道 `jq` 的 fail-closed 硬依赖闸，已删。**
#   它守的是 `_acct_prefix`（把夹具 manifest 翻成 `--list-accounts` 帧形状喂给假后端）——
#   而那个函数与它服务的那几组断言也一起删了（同一个进程之下没有「帧」这回事）。
#   留着它就是一句假话：本文件今天**一处都不用 `jq`**（现打 `grep -c jq` 自己看）。

. "$HERE/assert.sh"

W="$(mktemp -d)"; trap 'rm -rf "$W" "$CCMDIR"; tmux_shim_cleanup' EXIT
mkdir -p "$W/bin" "$W/proj" "$W/acct-z" "$W/acct-b" "$W/acct-x" "$W/home"
printf '{"fake":"z"}' > "$W/acct-z/.credentials.json"; printf '{"fake":"b"}' > "$W/acct-b/.credentials.json"  # 选号照界面那一条判（要登录）⇒ 造的凭据，只 stat 在不在
printf '{"fake":"x"}' > "$W/acct-x/auth.json"  # 另一家（codex）的号：凭据照那一家声明的文件名
CWD="$W/proj"

# ===== tmux shim：**绝不碰用户真 tmux server** =====
# 只需要一件事：一律吞掉回 0（起会话不该问它会话名；问了就回一个假名字，下面的绝对断言会看见）。PATH 前置 ⇒ ccm 与它起的 poller 都只看得到这份。
cat > "$W/bin/tmux" <<'SHIM'
#!/bin/sh
[ "$1" = "-u" ] && shift   # 〔§49〕配方里那一发带 `-u`（UTF-8 客户端）
if [ "$1" = "display-message" ]; then printf 'faux-sess\n'; fi
exit 0
SHIM
chmod +x "$W/bin/tmux"

# ⚠ **这里不搭假后端**：敲的那个命令**就是**后端 ——「查得到后端」不是一个问题，
#   账号表由它自己在家目录下读（`<家>/.cc-monitor/accounts/accounts.json` 是唯一事实源，不再经一次 argv 往返）。
#   现打验过：`TMUX` 有值 · agent=claude · `HOME` 是空沙箱 —— 一个后端都没有，照样 rc=0。

mkdir -p "$W/home/.cc-monitor/accounts"
cat > "$W/home/.cc-monitor/accounts/accounts.json" <<JSON
{ "version": 1, "accounts": [
  { "name": "z", "configDir": "$W/acct-z", "isDefault": true },
  { "name": "b", "configDir": "$W/acct-b", "isDefault": false },
  { "name": "x", "configDir": "$W/acct-x", "isDefault": false, "agent": "codex" } ] }
JSON

# ===== 受控环境 =====
# `TMUX` **要设**（这是与既有五套的关键差别：它们全 `env -u TMUX`；在 tmux 里起会话也不许替谁注入身份）。`CLAUDECODE`/`CLAUDE_CODE_ENTRYPOINT` 预置成有值，
# 这样「嵌套 env 要被 unset」才有可观测的差别（否则两边都是「本来就没有」）。
BASE_EXTRA=()
base_env() {
  # 四个嵌套标记**全部显式置值**：不这么做的话，跑在 Claude Code 里时其中两个是从
  # 开发者环境漏进来的真值、跑在 CI 上时压根不存在 ⇒ 「claude 清得干净」这条断言的
  # 宽度会随环境变（本机 4 个、CI 1 个），是典型的环境依赖型假绿。
  # `HOME` 也换掉：`--base` 那格会 unset `CLAUDE_CONFIG_DIR`，ccm 的身份回填 poller
  # 于是回落到 `$HOME/.claude/sessions/<pid>.json`。今天只是一次只读 `openat`（ENOENT），
  # 但「测试进程摸到用户真实数据目录」这件事本身不该靠「它恰好只读」来保证。
  # `ANTHROPIC_BASE_URL` 也摘掉：在经中转起的会话里跑时它是开发者环境漏进来的真值，「不设中转地址」那一格会被它顶掉。
  env -u CLAUDE_CONFIG_DIR -u CODEX_HOME -u ANTHROPIC_MODEL -u ANTHROPIC_BASE_URL -u CC_BUS_ID -u CCM_ENV -u CCM_ENV_PROBE \
      CLAUDECODE=1 CLAUDE_CODE_ENTRYPOINT=cli \
      CLAUDE_CODE_SESSION_ID=fake-sid CLAUDE_CODE_CHILD_SESSION=1 \
      TMUX=/faux/socket,1,0 PATH="$W/bin:$PATH" HOME="$W/home" \
      SHELL="$W/login-shell" CCM_E2E_SESSION_PATH="$W/bin:$PATH" \
      "${BASE_EXTRA[@]}" "$@"
}

# 起会话那个 shell 的 PATH（ccm 照它在计划里把启动器换成找到的那个文件）也钉住：假登录 shell 打出 `CCM_E2E_SESSION_PATH`，
#   不起开发机上真的登录 shell（不跑真 rc）；那一份上放一个假的 claude（不给 `--launcher` 的那一条照它说）。
printf '#!/bin/sh\nprintf "@@ccm-session-path@@%%s@@ccm-session-path@@" "$CCM_E2E_SESSION_PATH"\n' > "$W/login-shell"
chmod +x "$W/login-shell"
printf '#!/bin/sh\n' > "$W/bin/claude"; chmod +x "$W/bin/claude"

# ccm 受控的键（其余如 PATH/HOME 是宿主噪声，比了只会假红）。
CCM_KEYS='^(CLAUDE_CONFIG_DIR|CODEX_HOME|ANTHROPIC_MODEL|CC_BUS_ID|CLAUDECODE|CLAUDE_CODE_ENTRYPOINT|CLAUDE_CODE_SESSION_ID|CLAUDE_CODE_CHILD_SESSION|CCM_ENV_PROBE)='
ccm_keys() { grep -E "$CCM_KEYS" | LC_ALL=C sort | tr '\n' '|'; }

# 真跑：`--launcher envdump`（`exec env`、不看参数）⇒ stdout 就是**真实**环境。
# 不直接用 `env`：codex 那一趟 ccm 会在启动器后面垫 `--no-daemon`，`env` 会把它当成自己的选项拒掉。
cat > "$W/bin/envdump" <<'STUB'
#!/bin/sh
exec env
STUB
chmod +x "$W/bin/envdump"
# 用文件重定向而非 `$(...)`：claude 那条路会留一个身份回填 poller 在后台，
# 命令替换会等它关掉 stdout（多等 1 秒/次）。
actual_env() {
  # 调用方交来的是 `[交给 agent 的…] -- [ccm 的…]`（恒带 `--`），本条往 ccm 那一半末尾补自己的选项。
  base_env "$CCM" "$@" --cwd "$CWD" --launcher "$W/bin/envdump" > "$W/a.out" 2>&1
  ccm_keys < "$W/a.out"
}

# 预言：同一组 flag 的 `--print` 串，在**同一个基础环境**里跑一遍。
predicted_env() {
  base_env "$CCM" "$@" --cwd "$CWD" --launcher "$W/bin/envdump" --ccm-print > "$W/p.line" 2>&1
  base_env bash -c "$(cat "$W/p.line")" > "$W/p.out" 2>&1
  ccm_keys < "$W/p.out"
}

pair() { # pair <标签> <flags…>
  local label="$1" a; shift
  a="$(actual_env "$@")"
  # **差分自检**：两边都空的时候差分是绿的（ccm 在这条 flag 组合上整体 die 就是这个形状）。
  # 与 C 组的「抽取器自检」同形 —— 先证明「有东西可比」，再比。
  ck "A · 真跑确实产出了环境（差分自检）：$label" "yes" "$([ -n "$a" ] && echo yes || echo no)"
  ck "A · print↔exec 环境一致：$label" "$a" "$(predicted_env "$@")"
}

echo "===== A 组：--ccm-print 说的 == 真跑做的 ====="
pair "codex（不清 claude 的嵌套标记）"     -- --ccm-agent codex
pair "claude（嵌套 env 清理）"             -- --ccm-agent claude
pair "claude + --account b"               -- --ccm-agent claude --account b
# Codex 有自己的号（载体 `CODEX_HOME`）：`--account` 点它自家的号 ⇒ 真跑与 print 都注入那个号目录。
pair "codex + --account x（自家的号）"     -- --ccm-agent codex --account x
# 点 Claude 的号 ⇒ 选号只认起的那一家（`launch_account::pick`），真跑与 print 同样拒，说出那是哪一家的号。
# 拒的那一句照文案表取（`bePlan.resolveAccount.otherAgent`），两家的叫法照各家注册表那一行的 `display_name`，都不手抄；
# 打头的 `ccm: ` 是 ccm 报错的前缀（`control/sessions/launch/ccm/mod.rs` 的 `eprintln!("ccm: …")`），不在表里。
said_of_family() { sed -n 's/^[[:space:]]*display_name: Some("\([^"]*\)"),$/\1/p' "$REPO/src/backend/agents/$1/mod.rs"; }
OWNER_SAID="$(said_of_family claudecode)"; AGENT_SAID="$(said_of_family codex)"
OTHERACCT="$(python3 -I -c '
import json, pathlib, sys
entries = {}
for part in sorted(pathlib.Path(sys.argv[1]).glob("*.json")):
    entries.update(json.loads(part.read_text(encoding="utf-8"))["entries"])
zh = entries["bePlan.resolveAccount.otherAgent"]["zh"]
print("ccm: " + zh.replace("{account}", "b").replace("{owner}", sys.argv[2]).replace("{agent}", sys.argv[3]))
' "$REPO/src/shared/copy/table" "$OWNER_SAID" "$AGENT_SAID" 2>/dev/null)"
ck "抽取器自检：两家的叫法与表里那一句都取得到（空 ⇒ 下面两格比的是一句残句）" "yes" \
   "$([ -n "$OWNER_SAID" ] && [ -n "$AGENT_SAID" ] && [ -n "$OTHERACCT" ] && case "$OTHERACCT" in *'{'*) echo no ;; *) echo yes ;; esac)"
ck "codex + --account b（Claude 的号）：真跑拒" "$OTHERACCT" \
   "$(base_env "$CCM" -- --ccm-agent codex --account b --cwd "$CWD" --launcher "$W/bin/envdump" 2>&1)"
ck "codex + --account b（Claude 的号）：--ccm-print 同样拒" "$OTHERACCT" \
   "$(base_env "$CCM" -- --ccm-agent codex --account b --cwd "$CWD" --launcher "$W/bin/envdump" --ccm-print 2>&1)"
pair "claude + --account b + 透传（交给 agent 的词不改环境）" AL3_PASSTHRU=1 -- --ccm-agent claude --account b

# `--base` 要有意义，基础环境里必须**先有**一个 CLAUDE_CONFIG_DIR 让它去 unset。
# 这里用 codex（它留着嵌套标记）撑住受控键集合：`claude + --base` 单独跑的话，受控键集合会被清成**空集**
# （config_dir 被 unset、四个嵌套标记被 unset）⇒
# 差分退化成 `"" == ""`。上面那条自检就是逮到这个的（第一次跑当场红）。
BASE_EXTRA=(CLAUDE_CONFIG_DIR="$W/acct-z")
pair "codex + --base（只摘 codex 自己的号目录变量 CODEX_HOME，Claude 那一格不动）" -- --ccm-agent codex --base
BASE_EXTRA=()

# ⚠ **`A″` 组 7 条整组删了**（判词 `N`）。它问的是「`--account b` 拿到的 `configDir` **来自哪一条路**」，
#   而它的夹具要害逐字是「**backend 与 manifest 必须答不同的目录**」——
#   同一个进程之下两者**是同一件事**，这个夹具造不出来了。
#   ⚠ 「值真的跟着账号表走」这一半**没丢**：backend 侧 `control::sessions::launch::ccm` 的
#   `plan_tests.rs::the_account_is_judged_from_the_listing_product` 钉着「账号那一格只有一处判」。

echo
echo "===== A′ 组：print↔exec 的 **argv** 一致（A 组只比 env，且六格全是 new）====="
# ★ 这一组防的是一个**存活的反例**：
# 往 `--print` 的非容器出口里塞一句「现在就去问后端要 command」，打印串从
# `exec claude --resume abc-123` 变成 `exec claude --resume STUB-FROM-BACKEND`
# —— 而 `ccm-print-parity`(12) 与本套件(31) **两套全绿**。
#
# 两个洞，都真：
#   ① `ccm-print-parity` 的 resume 场景全是 `--tmux` 的，`--print` 只展示**外层 tmux
#      编排命令**，在容器出口就 exit 了 ⇒ **非容器 resume 的打印路一条判据都没走到过**。
#   ② A 组比的是 `ccm_keys`（**环境键**），argv 分家它看不见；六个 pair 又全是默认动作
#      `new`，**resume 那条路本身没有任何 print↔exec 差分**。
#
# ⇒ 于是「把 `--resolve`（已撤）接进 resume」这件事当时**没有任何安全网**：print 与 exec 各接
# 一半、或只接一边，两套 e2e 都会安静地绿。本组就是接线之前先立的那张网。
# ⚠ 同 A 组：差分不能单独用（两边一起坏掉时是绿的）⇒ 每格都配一条**绝对断言**。
cat > "$W/bin/argvstub" <<'STUB'
#!/usr/bin/env bash
printf 'ARGV|%s\n' "$*"
STUB
chmod +x "$W/bin/argvstub"

# 真跑：`--launcher argvstub` ⇒ 最终 `exec argvstub …` ⇒ stdout 就是**真实** argv。
actual_argv() {
  # 位置动作取消，`--resume` 在哪个位置都原样交给 agent；`"$@"` 仍排在前面（原顺序即交出去的顺序）。
  base_env "$CCM" "$@" --cwd "$CWD" --launcher "$W/bin/argvstub" > "$W/aa.out" 2>&1
  grep '^ARGV|' "$W/aa.out" | head -1
}
# 预言：同一组 flag 的 `--print` 串，在同一个基础环境里跑一遍。
predicted_argv() {
  base_env "$CCM" "$@" --cwd "$CWD" --launcher "$W/bin/argvstub" --ccm-print > "$W/pa.line" 2>&1
  base_env bash -c "$(cat "$W/pa.line")" > "$W/pa.out" 2>&1
  grep '^ARGV|' "$W/pa.out" | head -1
}
pair_argv() { # pair_argv <标签> <flags…>
  local label="$1" a; shift
  a="$(actual_argv "$@")"
  # 差分自检：两边都空时差分是绿的（ccm 整体 die 就是这个形状）。先证明「有东西可比」。
  ck "A′ · 真跑确实产出了 argv（差分自检）：$label" "yes" "$([ -n "$a" ] && echo yes || echo no)"
  ck "A′ · print↔exec argv 一致：$label" "$a" "$(predicted_argv "$@")"
}
pair_argv "resume（--resume 原样交给 agent）" --resume abc-123 -- --ccm-agent claude
pair_argv "resume + --model（交给 agent 的词不许只落一边）" --resume abc-123 --model opus -- --ccm-agent claude
pair_argv "new（对照组：证明差分不是只对 resume 有效）"            -- --ccm-agent claude
# ⚠ **`A′d` / `A′e` 共 13 条整组删了**（判词 `N`，verdicts 第 310–322 行）。
#   它们量的是「backend 在位/不在位时 argv 从哪来」「不给 `CCM_BACKEND_BIN` 也找得到部署落点」
#   「后端答不出 `--resolve`（已撤）时落回本地那条」—— **全是「ccm 去问另一个进程」这件事的形状**。
#   一个后端之后没有谁要去找谁：`resume` 那一问在进程内直接答。
#   ⚠ **如实边界**：这 13 条里「`--print` 是纯的（一个请求都不发、stderr 空）」那一格，
#   与它同义的仍在 —— 上面 `A′` 三对 `pair_argv` 与下面两条绝对断言就是。

# 绝对断言：差分两边一起坏掉时的最后一道。
ck "A′ · resume 真跑的 argv 必须逐字带 --resume <sid>" "ARGV|--resume abc-123" \
   "$(actual_argv --resume abc-123 -- --ccm-agent claude)"
ck "A′ · resume 的 --ccm-print 串也必须说出同一句" "ARGV|--resume abc-123" \
   "$(predicted_argv --resume abc-123 -- --ccm-agent claude)"

echo
echo "===== A 组绝对断言（差分两边一起坏掉时它们才是最后一道）====="
# 起会话不替 cc-bus 交身份（cc-bus 问 cc-monitor 的 session-self）：哪一家、真跑与 print 都不注入。
for _ag in codex claude; do
  ck "$_ag 在 tmux 内：真跑不注入 CC_BUS_ID" "" \
     "$(actual_env -- --ccm-agent "$_ag" | tr '|' '\n' | grep '^CC_BUS_ID=')"
  ck "$_ag 在 tmux 内：--ccm-print 也不说这一句" "" \
     "$(predicted_env -- --ccm-agent "$_ag" | tr '|' '\n' | grep '^CC_BUS_ID=')"
done
ck "--account b 真跑注入其 configDir" "CLAUDE_CONFIG_DIR=$W/acct-b" \
   "$(actual_env -- --ccm-agent claude --account b | tr '|' '\n' | grep '^CLAUDE_CONFIG_DIR=')"
ck "codex + --account x 真跑注入其号目录（CODEX_HOME）" "CODEX_HOME=$W/acct-x" \
   "$(actual_env -- --ccm-agent codex --account x | tr '|' '\n' | grep '^CODEX_HOME=')"
# `--model` 与 `--base` 原先**只有差分**，两边一起坏掉时全绿（审计变异 M6/M7 实证）。
# §33a 铁律 3 要求每条保住项都配一条绝对断言 —— 这两条就是补上的那两条。
# `--model` 不再 export `ANTHROPIC_MODEL`，原样交给 agent。
ck "--model opus 真跑原样交给 agent" "ARGV|--model opus" \
   "$(actual_argv --model opus -- --ccm-agent claude)"
# 继承值刻意用 **b**（≠ manifest 的默认号 z）：这样下面「不带 --base 时它还在」
# 同时证明了「继承优先于默认号」，而不是与「默认号被注入」不可区分。
BASE_EXTRA=(CLAUDE_CONFIG_DIR="$W/acct-b")
ck "--base 真跑把继承来的 CLAUDE_CONFIG_DIR 清干净（#75 逃生口）" "" \
   "$(actual_env -- --ccm-agent claude --base | tr '|' '\n' | grep '^CLAUDE_CONFIG_DIR=')"
# 反面：同一继承环境下**不带** --base 时该值必须还在 —— 否则上一条会被「ccm 在这条路上
# 整体没跑起来」这种劣化冒充成功（期望空串型断言的固有弱点）。
ck "同一继承环境下不带 --base 时它必须还在（上一条的反面 + 继承优先）" "CLAUDE_CONFIG_DIR=$W/acct-b" \
   "$(actual_env -- --ccm-agent claude | tr '|' '\n' | grep '^CLAUDE_CONFIG_DIR=')"
BASE_EXTRA=()
ck "claude 的四个嵌套标记真跑后一个不剩" "" \
   "$(actual_env -- --ccm-agent claude | tr '|' '\n' | grep -E '^(CLAUDECODE|CLAUDE_CODE_ENTRYPOINT|CLAUDE_CODE_SESSION_ID|CLAUDE_CODE_CHILD_SESSION)=')"
ck "codex **不清** claude 的嵌套标记（agent_nested_env 逐 agent 不同）" "CLAUDECODE=1" \
   "$(actual_env -- --ccm-agent codex | tr '|' '\n' | grep '^CLAUDECODE=')"

echo
echo "===== B 组：eval \"\$CCM_ENV\"（S10 七项里唯一零覆盖的一条）====="
BASE_EXTRA=(CCM_ENV="export CCM_ENV_PROBE=from-ccm-env")
ck "真跑：CCM_ENV 被 eval 掉（不是原样透传、不是丢弃）" "CCM_ENV_PROBE=from-ccm-env" \
   "$(actual_env -- --ccm-agent claude | tr '|' '\n' | grep '^CCM_ENV_PROBE=')"
ck "--ccm-print：CCM_ENV 也在预言里" "CCM_ENV_PROBE=from-ccm-env" \
   "$(predicted_env -- --ccm-agent claude | tr '|' '\n' | grep '^CCM_ENV_PROBE=')"
ck "B · print↔exec 环境一致（带 CCM_ENV）" "$(actual_env -- --ccm-agent claude)" "$(predicted_env -- --ccm-agent claude)"
# 顺序：CCM_ENV 是**机器级**（代理等），必须先于会话级 env ——
# 反过来的话用户在 CCM_ENV 里设的 CLAUDE_CONFIG_DIR 会盖掉 --account 选的号。
BASE_EXTRA=(CCM_ENV="export CLAUDE_CONFIG_DIR=$W/acct-z")
ck "CCM_ENV 早于会话级 env：真跑时 --account 仍然赢" "CLAUDE_CONFIG_DIR=$W/acct-b" \
   "$(actual_env -- --ccm-agent claude --account b | tr '|' '\n' | grep '^CLAUDE_CONFIG_DIR=')"
# ★ **孪生条不能少**：`ccm_keys()` 做了 sort ⇒ 差分对**顺序**结构性失明。
# 只钉 exec 侧的话，把 `--print` 里的 `$CCM_ENV` 挪到会话级 env 之后 —— 预言机会输出
# 一条**落错账号**的命令串，而 21 条断言全绿（审计变异 M13 实证）。
ck "CCM_ENV 早于会话级 env：--ccm-print 侧同样（差分对顺序失明，必须单钉）" "CLAUDE_CONFIG_DIR=$W/acct-b" \
   "$(predicted_env -- --ccm-agent claude --account b | tr '|' '\n' | grep '^CLAUDE_CONFIG_DIR=')"
BASE_EXTRA=()

echo
echo "===== C 组：--ccm-probe 是跨语言契约，两个消费方都只测过 fixture ====="
PROBE="$("$CCM" -- --ccm-probe 2>&1)"
ck "首行逐字 name=ccm（名片的认法）" "name=ccm" "$(printf '%s\n' "$PROBE" | head -1)"
ck "有 version= 行" "1" "$(printf '%s\n' "$PROBE" | grep -c '^version=')"
CAPS="$(printf '%s\n' "$PROBE" | sed -n 's/^capabilities=//p' | tr ',' '\n')"
# 渲染器要求的能力从**源码里抽**，不手抄——手抄一份等于又造一个双写点。
# 源从 TS `src/launch-render-cli.ts`（已删）换成生产那一份 Rust
# `ccm_invocation.rs`：从 `pub const CLI_REQUIRED_CAPS` 那一行抽到 `];`，收引号串 ——
# 不认行形（`rustfmt` 折不折行都抽得到；整行一行写完的那一形也认 —— `sed` 的范围不在起始行上找终点，
# 一行写完时会一直抽到下一个 `];`，所以用 awk 在起始行上也看终点）。
REQ_CAPS="$(awk '/^pub(\(crate\))? const CLI_REQUIRED_CAPS: /{on=1} on{print} on&&/\];/{exit}' "$REPO/src/backend/control/sessions/launch/launch_render/ccm_invocation.rs" \
           | grep -o '"[^"]*"' | tr -d '"')"
REQ_N="$(printf '%s\n' "$REQ_CAPS" | grep -c .)"
# ★ 抽取器自检：抽空了的话下面那条"逐个都在"会**零命中零失败**地变绿。
# 由「≥5」改成**相等**：Rust 那份清单增删一项 ⇒ 这里红，回来改数（强制触碰）；
# 抽法坏了（抽成 0 或把别的引号串也收进来）同样红。
ck "抽取器自检：CLI_REQUIRED_CAPS 抽到恰好 4 项（实得 $REQ_N）" "4" "$REQ_N"
MISSING=""
for c in $REQ_CAPS; do
  printf '%s\n' "$CAPS" | grep -qx "$c" || MISSING="$MISSING $c"
done
# **覆盖（⊇）不是相等**：ccm 多声明能力是允许的（今天就多 6 项），少声明才是病。
# 谁要是把这条收紧成相等，每加一个 flag 都会红 —— 那不是本条要防的东西。
ck "capabilities= 覆盖渲染器全部 CLI_REQUIRED_CAPS（⊇，不是 ==）" "" "$MISSING"
ck "agents= 行列出 claude 与 codex" "1" \
   "$(printf '%s\n' "$PROBE" | grep -c '^agents=claude,codex$')"

# ── 🔴 **问一份真的二进制「你是哪一次构建」** ────────────────
#
# 这三格是唯一**真跑一份编出来的二进制**的判据（上面 Rust 侧那几条跑的是测试壳）。
# 只读它**旁边**那个 `.build_id` 文本文件不算数：那是 `release.yml` 从源码常量抠出来写的标签，
# 三个载体的标签恒等 ⇒ 一格证据都不提供。
#
# ⚠ **左值取自源码那一处唯一住址，不手抄** —— 手抄一个 `p2f-…` 进来，
#   下次 bump 时这一格会以「假红」的形式提醒错人（而且它测的会变成「我抄对了没有」）。
# 🔴 住址是后端纯工具那一层的 `common/id.rs`（in-process 那条路没有 `main.rs`），认的是 `pub const` 那一行。
#    ⚠ 住址或写法一变，抠出来就是空串，下面那条抽取器自检当场红，不让后两格零命中地绿。
SRC_BUILD_ID="$(sed -n 's/^pub const BUILD_ID: &str = "\([^"]*\)";$/\1/p' \
                 "$REPO/src/backend/common/id.rs")"
ck "抽取器自检：从后端源码抠得到 BUILD_ID（空 ⇒ 下面两格会零命中地绿）" "yes" \
   "$([ -n "$SRC_BUILD_ID" ] && echo yes || echo no)"
ck "build= 行报的就是这一份二进制自己的 BUILD_ID（不看它旁边任何文件）" "$SRC_BUILD_ID" \
   "$(printf '%s\n' "$PROBE" | sed -n 's/^build=//p')"
# ⚠ **它与 `version=` 是两个问题**：后者是 CLI 的契约版本（`5`），答不出「你是哪一份」。
#   这一格钉住两者**不是同一个值**，免得哪天有人把 `build=` 接到 `CCM_VERSION` 上去。
ck "build= 与 version= 不是同一个值（前者答『你是谁』，后者答『你认得哪些参数』）" "no" \
   "$([ "$(printf '%s\n' "$PROBE" | sed -n 's/^build=//p')" = \
       "$(printf '%s\n' "$PROBE" | sed -n 's/^version=//p')" ] && echo yes || echo no)"

# ── **申报与兑现要一起量** ──────────────────────────────────
# monitor 侧 `history.rs::RELAY_KEEPS_THE_OLD_PATH` 的退役条件点名的就是这个 token。
# 要防的形状是「能力在、声明不在」：容器路真的转发 `ANTHROPIC_BASE_URL`，
# 而 `capabilities=` 里一个 token 都没声明它 ⇒ 那条降级理由挡的是我们自己做到的事。
# ⇒ 这里**两半一起钉**：说了（① ），而且真做了（② ），外加一条反空真（③ ）。
ck "capabilities= 声明 base-url-across-tmux（monitor 侧退役条件点名的那个 token）" "1" \
   "$(printf '%s\n' "$CAPS" | grep -cx 'base-url-across-tmux')"
RELAY_PRINT="$(base_env ANTHROPIC_BASE_URL=https://relay.example/v1 \
                 "$CCM" -- --ccm-print --ccm-tmux=r61-caps --cwd "$CWD" 2>&1)"
# ⚠ 只 grep `export ANTHROPIC_BASE_URL=` 这个头：值那一半在载荷里是**被 quote 过的**
#   （`send-keys` 那一层把内层单引号转义成 `'\''`），照原样 grep 整条值必然零命中 —— 那会是假红。
#   「值真的带对了」那一格由后端侧那条 Rust 判据逐字钉（它量的是 quote 之前那一串）。
ck "兑现：--ccm-tmux 的载荷内侧真带 export ANTHROPIC_BASE_URL=（否则上面那个 token 是假申报）" "1" \
   "$(printf '%s\n' "$RELAY_PRINT" | grep -c 'export ANTHROPIC_BASE_URL=')"
NORELAY_PRINT="$(base_env "$CCM" -- --ccm-print --ccm-tmux=r61-caps --cwd "$CWD" 2>&1)"
ck "反空真：不设中转地址时那一串里没有 ANTHROPIC_BASE_URL" "0" \
   "$(printf '%s\n' "$NORELAY_PRINT" | grep -c 'ANTHROPIC_BASE_URL')"

echo
echo "===== 启动器：--ccm-print 就是真跑那一行（找到的那个文件）====="
ck "不给 --launcher：照起会话那个 shell 的 PATH 换成那个文件" "1" \
   "$(base_env "$CCM" -- --ccm-agent claude --cwd "$CWD" --ccm-print 2>/dev/null | grep -c "&& exec $W/bin/claude ")"
ck "那一份 PATH 上没有 ⇒ 在计划里就拒（不吐一行起不来的命令）" "2" \
   "$(base_env env CCM_E2E_SESSION_PATH=/nonexistent "$CCM" -- --ccm-agent claude --cwd "$CWD" --ccm-print >/dev/null 2>&1; echo $?)"

echo
finish
