#!/bin/sh
# 假的 `claude -p …` 问一句：只给 `protocol_doc_guard` 对旗标用（它从这里读认的旗标），不执行；ccm 真起 claude 时另插的 `--session-id` 与中转那几样不在这里。
# 只认适配层 `agents/claudecode/usage.rs::ONCE` 那几个旗标，各带不带值照真 claude；认不得的 · 带位置参数的照实退出（那一句只从 stdin 进）。说完回一段 `--output-format json` 那一形。
while true; do
  case "${1:-}" in
    -p) shift;;
    --model) shift 2;;
    --tools) shift 2;;
    --no-session-persistence) shift;;
    --setting-sources) shift 2;;
    --strict-mcp-config) shift;;
    --output-format) shift 2;;
    --system-prompt) shift 2;;
    --*) echo "unexpected flag: $1" >&2; exit 2;;
    *) break;;
  esac
done
[ $# -eq 0 ] || { echo "unexpected args: $*" >&2; exit 2; }
cat > /dev/null
printf '{"type":"result","is_error":false,"result":"a","usage":{"input_tokens":870,"output_tokens":4}}\n'
