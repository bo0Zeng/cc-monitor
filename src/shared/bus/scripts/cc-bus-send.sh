#!/usr/bin/env bash
# cc-bus send <to-sid> --act <code> --title <one line> [--machine <name>] [--tier 1|2] [--re <msg-id>] [--ref <ref>]... [--id <letter-id>] [--] [body...]
#   组请求 → 交后端 `bus-send`(信封 · 范围 · 去重 · 限流都在那一处判,判完它收进收件人的收件箱、该敲就敲)。
#   act：ask · answer · request · inform · handback · correct（answer / handback / correct 必带 --re）。
#   tier：1 ⇒ 后端敲门（投进对方会话的输入队，对方闲着才送）；2（缺省）⇒ 只进收件箱、轮末由 Stop 钩子喂回。
#   正文：其余参数用空格连起来；写 `-` ⇒ 从 stdin 读。正文不超过 1200 字节，长的写成文件、用 --ref 给路径。
#   machine：收件会话在别台 ⇒ 机器表里那台的名字（后端交给那台收）；缺省 ⇒ 本机。
#   id：信件编号（m ＋ 16 位十六进制），缺省现铸一个；退 1 而说「unsure」时信可能已到，照原编号 --id 再发，那台收过就回重放、不投两封。
#   退出码：0 已投递（重放也是 0）· 2 信封被拒 / 参数用错 · 3 被范围（组）· 重复 · 限流拦下 · 1 其余：后端不在 · 那台离线 ⇒ 说没发出（not sent）；
#     别的（链路中途断 · 那台没回话 · 投递出错）⇒ 说不知道（unsure）。
set -uo pipefail
SELFDIR=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
# shellcheck source=cc-bus-lib.sh
. "$SELFDIR/cc-bus-lib.sh"

usage() { sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }

to="${1:-}"; [ -n "$to" ] || usage; shift
act=""; title=""; machine=""; tier=""; re=""; id=""; refs=(); body=()
while [ $# -gt 0 ]; do
  case "$1" in
    --machine) [ $# -ge 2 ] || usage; machine="$2"; shift 2 ;;
    --act)   [ $# -ge 2 ] || usage; act="$2"; shift 2 ;;
    --title) [ $# -ge 2 ] || usage; title="$2"; shift 2 ;;
    --tier)  [ $# -ge 2 ] || usage; tier="$2"; shift 2 ;;
    --re)    [ $# -ge 2 ] || usage; re="$2"; shift 2 ;;
    --ref)   [ $# -ge 2 ] || usage; refs+=("$2"); shift 2 ;;
    --id)    [ $# -ge 2 ] || usage; id="$2"; shift 2 ;;
    --)      shift; body+=("$@"); break ;;
    *)       body+=("$1"); shift ;;
  esac
done
if [ "${#body[@]}" -eq 1 ] && [ "${body[0]}" = "-" ]; then text=$(cat); else text="${body[*]-}"; fi
from=$("$SELFDIR/cc-bus-whoami.sh" 2>/dev/null || true)   # 会话 id；认不出就交空串，后端拒成 bad_from
# 信件编号：发信端铸，只用随机数、不用这台的钟；形状由后端判。
[ -n "$id" ] || id="m$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"

# 请求原样交给后端：每一格都不在这里判（tier 不是数字就原样当串交，后端按入参形状拒）。
req=$(jq -cn --arg id "$id" --arg from "$from" --arg to "$to" --arg act "$act" --arg title "$title" \
  --arg machine "$machine" --arg tier "$tier" --arg re "$re" --arg text "$text" --args \
  '{id:$id, from:$from, to:$to, act:$act, title:$title, text:$text, refs:$ARGS.positional}
   + (if $machine == "" then {} else {machine:$machine} end)
   + (if $tier == "" then {} else {tier: ($tier | tonumber? // $tier)} end)
   + (if $re == "" then {} else {re:$re} end)' "${refs[@]+"${refs[@]}"}")

if ! ccbus_ask bus-send "$req"; then
  case "$CCBUS_CODE" in
    bad_*|need_re|too_long) echo "cc-bus send: not sent (${CCBUS_CODE}) $id -> $to" >&2; exit 2 ;;
    not_same_group|no_roster|duplicate|throttled) echo "cc-bus send: not sent (${CCBUS_CODE}) $id -> $to" >&2; exit 3 ;;
    # 找不到后端 · 那台离线（能证明那一问没到那台）：一个字节没发出去，照实说没发。
    no_backend|offline) echo "cc-bus send: not sent (${CCBUS_CODE}) $id -> $to" >&2; exit 1 ;;
    *)
      # 没回话 · 断了：信可能已经到了。照原编号再发不会投两封。
      echo "cc-bus send: unsure (${CCBUS_CODE:-failed}) -> $to; the letter may have arrived. To resend without a second copy: cc-bus send $to ... --id $id" >&2
      exit 1 ;;
  esac
fi
replay=$(printf '%s' "$CCBUS_OUT" | jq -r 'if .replay then " (replay)" else "" end')
printf 'sent %s -> %s%s\n' "$(printf '%s' "$CCBUS_OUT" | jq -r '.id')" "$to" "$replay"
