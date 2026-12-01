#!/usr/bin/env bash
# 答题 hook 端到端（真后端二进制、沙箱家目录与私有套接字，不起任何真 agent）：
#   常驻不在 ⇒ hook 客户端空手退；常驻在 ⇒ 喂一份 PermissionRequest（照 10-10 真机录下的那一份脱敏）⇒ 这条会话的 needs 出 ask ⇒
#   needs-answer 答 ⇒ hook 客户端 stdout 打出那一家要的决定、退出 0；再答一次 ⇒ 回包 result gone（别处已答）；hook 那一头被杀 ⇒ 撤掉、再答同样回 gone；
#   终端那边先答了（状态文件离开「在等」）⇒ hook 撤掉、空手退 0，再答回 gone。经 ccm --launcher 起一份假的自定义启动器 ⇒ 它底下的 hook 照常挂上、答了打出决定。
# 跑法：bash tests/e2e/answer-hook.sh   （npm run test:answer-hook）
. "$(cd "$(dirname "$0")" && pwd)/sandbox-env.sh"  # 无条件清掉继承来的 CCM_* / CLAUDE* / ANTHROPIC_* / TMUX* / CC_BUS_*
set -uo pipefail

E2E_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$E2E_DIR/../.." && pwd)"
BACKEND="${CCM_E2E_BACKEND:-${CCM_E2E_BACKEND_BIN:-$REPO/.build/backend/debug/cc-monitor-backend}}"
[ -x "$BACKEND" ] || { echo "backend 二进制不存在/不可执行：$BACKEND（先 cd src/backend && cargo build）"; exit 1; }
WORK="$(mktemp -d /tmp/e2e-ah.XXXXXX)"
export HOME="$WORK/home"
export CLAUDE_CONFIG_DIR="$WORK/claude"
mkdir -p "$HOME" "$CLAUDE_CONFIG_DIR/sessions"
SOCK="$HOME/.cc-monitor/run/backend.sock"
SID="0000a5c0-0000-4000-8000-0000000000a1"
. "$E2E_DIR/assert.sh"
SLEEPER=""; HOOKPID=""
cleanup() {
  set +e
  [ -n "$HOOKPID" ] && kill "$HOOKPID" 2>/dev/null
  [ -n "$SLEEPER" ] && kill "$SLEEPER" 2>/dev/null
  # 宽限不写：`--grace` 须大于后端退出排空上限（30 秒），写小了整条被拒成 bad_args、常驻一个都没停（10-11 留下三个就是这么来的）。
  "$BACKEND" -- --resident-stop >/dev/null 2>&1
  rm -rf -- "$WORK"
  tmux_shim_cleanup
}
trap cleanup EXIT

# 10-10 真机那一份 PermissionRequest 的形（键原样；路径 · 会话 id · 命令换成编的）。
hook_input() {
  local sid="${1:-$SID}"
  cat <<JSON
{"session_id":"$sid","transcript_path":"$CLAUDE_CONFIG_DIR/projects/-w/$sid.jsonl","cwd":"/w","scratchpad_dir":"/tmp/x/scratchpad","prompt_id":"00000000-0000-4000-8000-0000000000b2","permission_mode":"default","effort":{"level":"medium"},"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"touch probe1.txt","description":"Create probe1.txt"},"permission_suggestions":[{"type":"addDirectories","directories":["/w"],"destination":"session"},{"type":"setMode","mode":"acceptEdits","destination":"session"}]}
JSON
}

# 经常驻套接字问一句（hello → attach → 一条命令 → 等它的应答）：打印应答那一行。
ask() {
  python3 -I - "$SOCK" "$1" "$2" <<'PY'
import json, socket, sys
sock, cmd, args = sys.argv[1], sys.argv[2], json.loads(sys.argv[3])
s = socket.socket(socket.AF_UNIX); s.connect(sock); f = s.makefile("rwb")
assert json.loads(f.readline())["kind"] == "hello"
f.write(b'{"attach":true}\n'); f.flush()
assert json.loads(f.readline()).get("attach") == "ok"
f.write((json.dumps({"id": "q", "cmd": cmd, "args": args}) + "\n").encode()); f.flush()
for line in f:
    v = json.loads(line)
    if v.get("kind") == "reply" and v.get("id") == "q":
        print(json.dumps(v)); break
PY
}

# 这条会话（缺省 $SID）此刻挂着的 ask id（没有 ⇒ 空）。
ask_id() {
  ask sessions-needs '{}' | python3 -I -c '
import json, sys
v = json.load(sys.stdin)
for it in v.get("data", {}).get("items", []):
    r = it.get("session") or {}
    a = (r.get("needs") or {}).get("ask")
    if r.get("sid") == sys.argv[1] and a: print(a["id"]); break' "${1:-$SID}"
}


echo "== 常驻不在 ⇒ hook 客户端空手退"
out="$(hook_input | "$BACKEND" -- --answer-hook claude)"; rc=$?
[ "$rc" -eq 0 ] && [ -z "$out" ] && ok "退出 0、stdout 一个字节都没有" || bad "rc=$rc out=$out"

echo "== 起沙箱常驻后端"
RPID="$(CCM_SANDBOX=1 "$BACKEND" -- --resident-ensure 2>/dev/null | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("pid") or "")' 2>/dev/null)"
wall_until '[ -S "$SOCK" ]' && ok "套接字在" || { bad "常驻没起来"; finish; }
# 常驻后端裸调 `tmux`（会话快照 · 终端那几处）⇒ 它 PATH 上第一个 tmux 必须是这一趟的 shim（钉着本趟私有名），不然连到的是缺省 server。
rtmux="$(PATH="$(grep -z '^PATH=' "/proc/$RPID/environ" 2>/dev/null | tr -d '\0' | sed 's/^PATH=//')" command -v tmux)"
[ -n "${TMUX_SHIM_SOCK:-}" ] && grep -qF -- "-L $TMUX_SHIM_SOCK " "$rtmux" 2>/dev/null \
  && ok "常驻后端找到的 tmux 是本趟私有的那一台（-L $TMUX_SHIM_SOCK）" || bad "常驻后端（pid ${RPID:-?}）找到的 tmux 是 ${rtmux:-<没有>}，不是本趟私有的"

# 一条活会话：一个睡着的进程 ＋ 它的 pidfile 说在等批准（sessions-needs 只列活着的会话）。
sleep 60 & SLEEPER=$!
ticks="$(proc_start "$SLEEPER")"
printf '{"pid":%s,"sessionId":"%s","kind":"interactive","procStart":"%s","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":%s000}\n' \
  "$SLEEPER" "$SID" "$ticks" "$(date +%s)" > "$CLAUDE_CONFIG_DIR/sessions/$SLEEPER.json"

echo "== 经环境来的 hook（换了启动器那一支，子进程也继承得到）：发问的是会话里 Bash 起的子 claude ⇒ 空手退、不挂"
# 发问的进程 ＝ hook 的父进程：一个起来时环境里带着嵌套标记的 sh（`; :` 让它 fork 出 hook、自己留着当父进程）。
PLUG="$HOME/.cc-monitor/answer-plugin"
out="$(hook_input | env CLAUDE_CODE_PLUGIN_DIRS="/u/mine:$PLUG" CLAUDECODE=1 timeout "$WALL_CEILING_S" sh -c '"$0" -- --answer-hook claude; :' "$BACKEND")"; rc=$?
[ "$rc" -eq 0 ] && [ -z "$out" ] && ok "子进程那一发：退出 0、stdout 一个字节都没有、没挂着等" || bad "rc=$rc out=$out"
[ -z "$(ask_id)" ] && ok "needs 里没有它" || bad "子进程那一发挂进了 needs"
# 对照：发问的进程起来时没有嵌套标记（ccm 起会话前清掉了它）⇒ 认是 ccm 起的那一个，照常挂上。
#   sh 把 hook 放后台（stdin 先存到 3 号：后台命令的 stdin 会被换成 /dev/null）、记下它的 pid、等它（hook 的父进程仍是这个 sh）；收的时候按那个 pid 停。
hook_input | env CLAUDE_CODE_PLUGIN_DIRS="$PLUG" sh -c 'exec 3<&0; "$0" -- --answer-hook claude <&3 & echo $! > "$1"; wait' "$BACKEND" "$WORK/hook.pid" > /dev/null 2>&1 & SHPID=$!
wall_until '[ -n "$(ask_id)" ]' && ok "对照：没有嵌套标记的那一发照常挂上" || bad "对照：没挂上"
kill -TERM "$(cat "$WORK/hook.pid")" 2>/dev/null; wait "$SHPID" 2>/dev/null
wall_until '[ -z "$(ask_id)" ]' || bad "对照那一发没撤"

echo "== 经环境来的 hook、包一层：便条在那一跳上，发问的是它的直接子进程（带着嵌套标记）⇒ 常驻照那一跳的便条认得是 ccm 起的、照常挂上"
# 那一跳 ＝ 外层 sh：先写好托管事实（住这个托管终端的那一跳是它，包不包一层照 $2）与它自己的起会话便条，再起里层 sh 当会话进程
#   （住在那个托管终端里 ＋ 带嵌套标记）；里层 sh 把 hook 放后台、记下 pid、等它（hook 的父进程 ＝ 会话进程）；外层末尾的 `:` 让它留着当里层的父进程。
HOP_SH='
d="$HOME/.cc-monitor/hosts/e2e-hop"; n="$HOME/.cc-monitor/launch-pending"
mkdir -p "$d" "$n"; chmod 700 "$HOME/.cc-monitor/hosts" "$d"
printf "{\"version\":1,\"id\":\"e2e-hop\",\"name\":\"e2e-hop\",\"host_pid\":%s,\"started_ms\":0,\"hop_pid\":%s,\"hop_wrapped\":%s,\"cwd\":\"/w\"}\n" $$ $$ "$2" > "$d/facts.json"
printf "{\"version\":1,\"account\":\"\",\"at\":%s,\"plugin\":true}\n" $(( $(date +%s) + 1 )) > "$n/$$.json"
CCM_HOST=e2e-hop CLAUDECODE=1 sh -c "exec 3<&0; \"\$0\" -- --answer-hook claude <&3 & echo \$! > \"\$1\"; wait" "$0" "$1"
:'
# 对照：那一跳没记「包一层」⇒ 它的子进程不认它的便条，带着嵌套标记 ⇒ 不挂、空手退。
out="$(hook_input | env CLAUDE_CODE_PLUGIN_DIRS="$PLUG" timeout "$WALL_CEILING_S" sh -c "$HOP_SH" "$BACKEND" "$WORK/hook.pid" false)"; rc=$?
[ "$rc" -eq 0 ] && [ -z "$out" ] && ok "对照：没记包一层的那一跳，子进程那一发空手退" || bad "rc=$rc out=$out"
[ -z "$(ask_id)" ] && ok "对照：needs 里没有它" || bad "对照：没记包一层的那一跳，子进程那一发挂进了 needs"
hook_input | env CLAUDE_CODE_PLUGIN_DIRS="$PLUG" sh -c "$HOP_SH" "$BACKEND" "$WORK/hook.pid" true > /dev/null 2>&1 & SHPID=$!
wall_until '[ -n "$(ask_id)" ] || ! kill -0 "$SHPID" 2>/dev/null'
[ -n "$(ask_id)" ] && ok "包一层：认那一跳的便条、照常挂上" || bad "包一层：常驻没认出那一跳的便条，没挂上"
kill -TERM "$(cat "$WORK/hook.pid")" 2>/dev/null; wait "$SHPID" 2>/dev/null
wall_until '[ -z "$(ask_id)" ]' || bad "包一层那一发没撤"
rm -rf -- "$HOME/.cc-monitor/hosts/e2e-hop"

echo "== 自定义启动器：ccm --launcher 起一份假启动器，它的 hook 喂 PermissionRequest ⇒ 照常挂上、答了打出决定"
# 整条链经真后端那一发起会话：ccm 铺答题插件、经环境交下去、给最后那一跳留便条、清嵌套标记，再 exec 启动器。
#   PATH 上放一份装成原生形、够新的假 claude（ccm 照它认版本，够新才经环境交插件）；起会话那个 shell 的 PATH 由假登录 shell 交。
#   假启动器 mycc ＝ 会话进程：写自己的状态文件（在等），把 hook 当直接子进程起（`; echo` 让 sh 不 exec 掉自己），等它退了再走。
SID2="0000a5c0-0000-4000-8000-0000000000a2"
FAKECC="$WORK/fakecc"; mkdir -p "$FAKECC/versions" "$FAKECC/bin"
printf '#!/bin/sh\n' > "$FAKECC/versions/2.1.300"; chmod +x "$FAKECC/versions/2.1.300"
ln -s "$FAKECC/versions/2.1.300" "$FAKECC/bin/claude"
hook_input "$SID2" > "$WORK/in-launcher.json"
cat > "$FAKECC/bin/mycc" <<SH
#!/bin/sh
printf '{"pid":%s,"sessionId":"$SID2","kind":"interactive","procStart":"%s","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":%s000}\n' \
  \$\$ "\$(sed 's/.*) //' /proc/\$\$/stat | awk '{print \$20}')" "\$(date +%s)" > "$CLAUDE_CONFIG_DIR/sessions/\$\$.json"
tr '\0' '\n' < /proc/\$\$/environ > "$WORK/env-launcher"; cp "$HOME/.cc-monitor/launch-pending/\$\$.json" "$WORK/note-launcher" 2>/dev/null
"$BACKEND" -- --answer-hook claude < "$WORK/in-launcher.json" > "$WORK/out-launcher"; echo \$? > "$WORK/rc-launcher"
SH
chmod +x "$FAKECC/bin/mycc"
printf '#!/bin/sh\nprintf "@@ccm-session-path@@%%s@@ccm-session-path@@" "$CCM_E2E_SESSION_PATH"\n' > "$WORK/login-shell"; chmod +x "$WORK/login-shell"
env -u CLAUDE_CODE_PLUGIN_DIRS CLAUDECODE=1 PATH="$FAKECC/bin:$PATH" SHELL="$WORK/login-shell" CCM_E2E_SESSION_PATH="$FAKECC/bin:$PATH" \
  "$BACKEND" -- --cwd "$WORK" --launcher mycc > "$WORK/ccm-launcher.log" 2>&1 & LPID=$!
wall_until '[ -n "$(ask_id "$SID2")" ] || ! kill -0 "$LPID" 2>/dev/null'
id="$(ask_id "$SID2")"
if [ -n "$id" ]; then
  ok "经 ccm --launcher 起的会话：hook 照常挂上、needs 里出了 ask"
  r="$(ask needs-answer "{\"sid\":\"$SID2\",\"ask\":\"$id\",\"choice\":\"allow\"}")"
  case "$r" in *'"ok": true'*'"answered"'*) ok "答了 ⇒ answered" ;; *) bad "needs-answer：$r" ;; esac
else
  bad "经 ccm --launcher 起的会话没挂上（ccm 输出：$(tr '\n' ' ' < "$WORK/ccm-launcher.log" | cut -c1-400)）"
fi
wall_until '! kill -0 "$LPID" 2>/dev/null' || { bad "假启动器没退"; kill -TERM "$LPID" 2>/dev/null; }
wait "$LPID" 2>/dev/null
[ "$(cat "$WORK/rc-launcher" 2>/dev/null)" = 0 ] && grep -Eq '"behavior": ?"allow"' "$WORK/out-launcher" 2>/dev/null \
  && ok "启动器底下那个 hook 退 0、打出允许" || bad "启动器底下那个 hook：rc=$(cat "$WORK/rc-launcher" 2>/dev/null) out=$(cat "$WORK/out-launcher" 2>/dev/null)"
# 上面那一发是 ccm 做成的，不是测试垫的：启动器身上的环境 · 铺好的插件 · 留给它的便条逐样核（起 ccm 时故意带着嵌套标记）。
grep -qx "CLAUDE_CODE_PLUGIN_DIRS=$HOME/.cc-monitor/answer-plugin" "$WORK/env-launcher" 2>/dev/null \
  && ok "答题插件经环境交到启动器身上" || bad "启动器身上没有那个插件目录：$(grep PLUGIN_DIRS "$WORK/env-launcher" 2>/dev/null)"
! grep -q '^CLAUDECODE=' "$WORK/env-launcher" 2>/dev/null && [ -s "$WORK/env-launcher" ] \
  && ok "嵌套标记清掉了" || bad "启动器身上还带着嵌套标记（或环境没存下）"
! grep -q '^CCM_ANSWER_HOOK_OFF=' "$WORK/env-launcher" 2>/dev/null && ok "没标答题口挂不上" || bad "启动器身上标着答题口挂不上：$(grep CCM_ANSWER_HOOK_OFF "$WORK/env-launcher")"
[ -n "$(ls -A "$HOME/.cc-monitor/answer-plugin" 2>/dev/null)" ] && ok "答题插件铺好了" || bad "答题插件目录是空的"
grep -Eq '"plugin": ?true' "$WORK/note-launcher" 2>/dev/null && ok "启动器那个进程有起会话便条、记着插件经环境交" || bad "启动器那个进程的便条：$(cat "$WORK/note-launcher" 2>/dev/null)"

echo "== 挂上 ⇒ needs 出 ask ⇒ 答 ⇒ hook 打出决定"
hook_input | "$BACKEND" -- --answer-hook claude > "$WORK/out1" & HOOKPID=$!
wall_until '[ -n "$(ask_id)" ]' && ok "needs 里出了 ask" || bad "needs 里没有 ask"
id="$(ask_id)"
r="$(ask needs-answer "{\"sid\":\"$SID\",\"ask\":\"$id\",\"choice\":\"always-0\"}")"
case "$r" in *'"ok": true'*'"answered"'*) ok "needs-answer 回 answered" ;; *) bad "needs-answer：$r" ;; esac
wait "$HOOKPID"; rc=$?; HOOKPID=""
[ "$rc" -eq 0 ] && ok "hook 客户端退出 0" || bad "hook 客户端退出 $rc"
want='{"hookSpecificOutput":{"decision":{"behavior":"allow","updatedPermissions":[{"destination":"session","directories":["/w"],"type":"addDirectories"}]},"hookEventName":"PermissionRequest"}}'
got="$(python3 -I -c 'import json,sys; print(json.dumps(json.load(open(sys.argv[1])), sort_keys=True, separators=(",", ":")))' "$WORK/out1" 2>/dev/null)"
[ "$got" = "$want" ] && ok "stdout 是那一家要的决定（带上那条以后不再问）" || bad "stdout：$(cat "$WORK/out1")"
r="$(ask needs-answer "{\"sid\":\"$SID\",\"ask\":\"$id\",\"choice\":\"deny\"}")"
case "$r" in *'"ok": true'*'"gone"'*) ok "再答一次 ⇒ gone（别处已答）" ;; *) bad "再答：$r" ;; esac

echo "== hook 那一头走了 ⇒ 撤掉"
hook_input | "$BACKEND" -- --answer-hook claude > "$WORK/out2" & HOOKPID=$!
wall_until '[ -n "$(ask_id)" ]' || bad "第二条没挂上"
id="$(ask_id)"
kill -TERM "$HOOKPID"; wait "$HOOKPID" 2>/dev/null; HOOKPID=""
wall_until '[ -z "$(ask_id)" ]' && ok "连接断了 ⇒ needs 里那条 ask 撤了" || bad "没撤"
r="$(ask needs-answer "{\"sid\":\"$SID\",\"ask\":\"$id\",\"choice\":\"allow\"}")"
case "$r" in *'"ok": true'*'"gone"'*) ok "再答 ⇒ gone（别处已答）" ;; *) bad "撤了之后再答：$r" ;; esac
[ ! -s "$WORK/out2" ] && ok "被杀的那个 hook 什么都没打" || bad "被杀的 hook 打了：$(cat "$WORK/out2")"

echo "== 终端那边先答了 ⇒ hook 撤掉、空手退"
# 终端里答掉 ＝ 那条会话的状态文件从「在等」换成别的态、更新时刻晚于挂上那一刻（hook 盯的就是它）。
hook_input | "$BACKEND" -- --answer-hook claude > "$WORK/out3" & HOOKPID=$!
wall_until '[ -n "$(ask_id)" ]' || bad "第三条没挂上"
id="$(ask_id)"
printf '{"pid":%s,"sessionId":"%s","kind":"interactive","procStart":"%s","status":"busy","statusUpdatedAt":%s}\n' \
  "$SLEEPER" "$SID" "$ticks" "$(( $(date +%s%3N) + 1000 ))" > "$CLAUDE_CONFIG_DIR/sessions/$SLEEPER.json"
wall_until '! kill -0 "$HOOKPID" 2>/dev/null' || { bad "终端里答了，hook 还挂着"; kill -TERM "$HOOKPID" 2>/dev/null; }
wait "$HOOKPID"; rc=$?; HOOKPID=""
[ "$rc" -eq 0 ] && [ ! -s "$WORK/out3" ] && ok "hook 退出 0、stdout 一个字节都没有（那一家照终端里的答）" || bad "rc=$rc out=$(cat "$WORK/out3")"
wall_until '[ -z "$(ask_id)" ]' && ok "needs 里那条 ask 撤了" || bad "终端里答了，needs 里还挂着"
r="$(ask needs-answer "{\"sid\":\"$SID\",\"ask\":\"$id\",\"choice\":\"allow\"}")"
case "$r" in *'"ok": true'*'"gone"'*) ok "终端里答过之后再答 ⇒ gone（别处已答）" ;; *) bad "终端里答过之后再答：$r" ;; esac

echo "== 收尾 ⇒ 常驻停了、这一趟起的进程一个不剩"
kill "$SLEEPER" 2>/dev/null; wait "$SLEEPER" 2>/dev/null; SLEEPER=""
r="$("$BACKEND" -- --resident-stop 2>&1)"
case "$r" in *'"stopped":"graceful"'*|*'"stopped":"killed"'*) ok "resident-stop 停下了常驻（$r）" ;; *) bad "resident-stop：$r" ;; esac
left="$(e2e_leftovers "$HOME")"
[ -z "$left" ] && ok "家目录是 $HOME 的进程一个不剩" || bad "这一趟留下的进程：$left"

finish
