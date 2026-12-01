#!/usr/bin/env bash
# shellcheck disable=SC2016  # 单引号里的 $ 是给虚拟机上 PowerShell 的
# 真壳里界面交原样字节到壳的判据（手跑台，同 win-vitest.sh：要 Win11 虚拟机的交互会话，门禁与 CI 里不跑；发版前 Win11 验收那一轮跑）：在 Win11 虚拟机的真 WebView2 里起 monitor，照界面那一处调 `attach_stage`，末行 `WIN-SHELL-IPC: 绿 / 红`。
#   用法：WIN11_SSH='<连虚拟机的 ssh 命令>' win-shell-ipc.sh <树>
# 为什么要真壳：Tauri 的 IPC 先走它自带的协议（Windows 上 `http://ipc.localhost`），被 CSP 拦下就悄悄退到 postMessage，
#   那条路把 `Uint8Array` 写成 JSON 数组 ⇒ 要原样字节的命令收不到 `InvokeBody::Raw`。截图台跑在 Chromium 里、dev 实例走 devUrl 不套 CSP，都看不到这一层。
# 怎么跑：
#   1. 本机照发版那一形编 monitor：前端先 `npm run build`（`.build/dist`），再 `--features tauri/custom-protocol`（前端内嵌、CSP 生效）
#      交叉编 `x86_64-pc-windows-gnu`（同门禁 winlink 那一格的 target）；不内嵌本机后端（这一条只走壳自己的命令）。
#   2. exe 与旁边的 WebView2Loader.dll 送进虚拟机的工作目录；建一个 `/it` 计划任务让它落进已登录的交互会话（session 0 起不来 WebView2），
#      起时带 WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS 开远程调试口、CCM_DATA_DIR 指工作目录里的数据目录。
#   3. 同一个虚拟机上跑探针 `win-shell-ipc.mjs`（node），过后按记下的 pid 收掉 monitor 与它的本机后端，删计划任务。
# 日志落在 <树>/.build/win-shell-ipc/。
set -uo pipefail

die() { echo "win-shell-ipc: $*" >&2; echo "WIN-SHELL-IPC: 红 （没跑成：$*）"; exit 2; }

[ $# -eq 1 ] || die "用法：win-shell-ipc.sh <树>"
[ -n "${WIN11_SSH:-}" ] || die "没给 WIN11_SSH（连虚拟机的 ssh 命令）"
tree=$(cd "$1" 2>/dev/null && git rev-parse --show-toplevel 2>/dev/null) || die "$1 不是 git 工作树"
read -r -a SSH <<<"$WIN11_SSH"
SSH+=(-o BatchMode=yes -o ServerAliveInterval=30 -o LogLevel=ERROR)
here=$(cd "$(dirname "$0")" && pwd)
target=x86_64-pc-windows-gnu
port=9333
out="$tree/.build/win-shell-ipc"
mkdir -p "$out"

# 虚拟机上只有一个工作目录、一个调试口 ⇒ 同一时刻只跑一趟。
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/win-shell-ipc.lock"
flock -n 9 || { echo "win-shell-ipc: 另一趟在跑，排队"; flock 9; }

echo "win-shell-ipc: 编前端（.build/dist）"
(cd "$tree" && npm run build) >"$out/build.log" 2>&1 || die "前端没编出来（$out/build.log）"
echo "win-shell-ipc: 交叉编 monitor（$target · 前端内嵌）"
(cd "$tree/src/frontend/shell" && cargo build --locked -p monitor --bin cc-monitor --features tauri/custom-protocol --target "$target") \
  >>"$out/build.log" 2>&1 || die "monitor 没编出来（$out/build.log）"
bin="$tree/.build/shell/$target/debug"
[ -f "$bin/cc-monitor.exe" ] && [ -f "$bin/WebView2Loader.dll" ] || die "$bin 里缺 cc-monitor.exe 或 WebView2Loader.dll"

remote_ps() {
  local enc
  enc=$(printf '%s' "$1" | iconv -f UTF-8 -t UTF-16LE | base64 -w0)
  "${SSH[@]}" "powershell -NoProfile -NonInteractive -EncodedCommand $enc"
}
PS_HEAD='
$ProgressPreference = "SilentlyContinue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$base = Join-Path $env:USERPROFILE "ccm-win-shell-ipc"
$app = Join-Path $base "app"
$data = Join-Path $base "data\.cc-monitor"
function Stop-Ours {
  Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and ($_.ExecutablePath.StartsWith($app) -or $_.ExecutablePath.StartsWith($data)) } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}
'

remote_ps "$PS_HEAD"'
Stop-Ours
schtasks /delete /tn ccm-win-shell-ipc /f 2>$null | Out-Null
Remove-Item -Recurse -Force $app, (Join-Path $base "data") -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $app, $data | Out-Null
' || die "虚拟机上的工作目录建不起来"

# 送文件走 scp：选项与主机取自 WIN11_SSH（去掉打头的 ssh 与末尾的主机，中间那几样 scp 也认）；落点相对虚拟机上那个用户的家。
# 不经 ssh 的标准输入灌给 PowerShell：上百 MB 的 exe 在那条路上停在十几万字节不动。
read -r -a WORDS <<<"$WIN11_SSH"
host=${WORDS[${#WORDS[@]}-1]}
push() {
  scp -q -o BatchMode=yes -o LogLevel=ERROR "${WORDS[@]:1:${#WORDS[@]}-2}" "$1" "$host:ccm-win-shell-ipc/$2" || die "送不进虚拟机：$1"
}
push "$bin/cc-monitor.exe" app/cc-monitor.exe
push "$bin/WebView2Loader.dll" app/WebView2Loader.dll
push "$here/win-shell-ipc.mjs" win-shell-ipc.mjs

remote_ps "$PS_HEAD"'
$cmd = Join-Path $base "start.cmd"
"@echo off`r`nset WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port='"$port"'`r`nset CCM_DATA_DIR=$data`r`nstart `"`" `"$app\cc-monitor.exe`"`r`n" |
  Set-Content -Encoding ascii $cmd
schtasks /create /tn ccm-win-shell-ipc /tr "cmd.exe /c $cmd" /sc ONCE /st 23:59 /it /f | Out-Null
schtasks /run /tn ccm-win-shell-ipc | Out-Null
$node = (Get-Command node -ErrorAction SilentlyContinue).Source
if (-not $node) { $node = Get-ChildItem (Join-Path $env:USERPROFILE "ccm-win-vitest") -Directory -Filter "node-v*" | Select-Object -First 1 | ForEach-Object { Join-Path $_.FullName "node.exe" } }
if (-not $node) { "probe: 红 · 虚拟机上没有 node（先跑一趟 win-vitest.sh 装上）"; $code = 1 }
else {
  & $node (Join-Path $base "win-shell-ipc.mjs") '"$port"' 60
  $code = $LASTEXITCODE
}
Stop-Ours
schtasks /delete /tn ccm-win-shell-ipc /f | Out-Null
Get-ChildItem (Join-Path $data "logs\monitor") -File -ErrorAction SilentlyContinue | ForEach-Object { "--- monitor 日志里 attach_stage 那几行（$($_.Name)）"; Select-String -Path $_.FullName -Pattern "attach_stage" -Encoding UTF8 | ForEach-Object { $_.Line } }
exit $code
' 2>&1 | tee "$out/run.log"
code=${PIPESTATUS[0]}
if [ "$code" -eq 0 ]; then echo "WIN-SHELL-IPC: 绿"; else echo "WIN-SHELL-IPC: 红"; exit 1; fi
