#!/usr/bin/env bash
# shellcheck disable=SC2016  # 单引号里的 $ 是给虚拟机上 PowerShell 的
# 在 Win11 虚拟机上跑一棵树的前端 vitest（与 CI 前端那一格同一条 `vitest run`），末行 `WIN-VITEST: 绿 / 红`。
#   用法：WIN11_SSH='<连虚拟机的 ssh 命令>' win-vitest.sh <树>
# 带过去的是那棵树 HEAD 的整棵 tree（打成一个 pack，没提交的改动不带），虚拟机上由 git 自己检出：
# 行尾照 .gitattributes 与 CI 的检出一致，读 `git ls-files` 的判据看到同一群文件。
# 树况（`.ccm-tree/`，读文件清单 · 改到的路径的判据照它判）在本机由 tree-facts.sh 算好、随源码带过去，跟送编译机同一个办法：
# 虚拟机上那一份只有 pack 来的 tree、没有提交 · 分支 · main，在那里跑 tree-facts.sh 算不出 head · fork · branch。
# 本机这一份照工作树算 ⇒ 工作树有没提交的改动时，树况与带过去的 HEAD 对不上（下面会说一句）。node 跟 CI 的 `node-version: '22'` 走（每趟取 22 的最新一版），
# 缺 node / git（PortableGit，供 git · bash · sh）/ python3（判据里有几条起 python 量具，runner 上有）就装进虚拟机的工作目录；lock 与 node 版本都没变就复用上次的 node_modules。
# 日志与 vitest 的 json 报告落在 <树>/.build/win-vitest/。
set -uo pipefail

die() { echo "win-vitest: $*" >&2; echo "WIN-VITEST: 红 （没跑成：$*）"; exit 2; }

[ $# -eq 1 ] || die "用法：win-vitest.sh <树>"
[ -n "${WIN11_SSH:-}" ] || die "没给 WIN11_SSH（连虚拟机的 ssh 命令）"
tree=$(cd "$1" 2>/dev/null && git rev-parse --show-toplevel 2>/dev/null) || die "$1 不是 git 工作树"
read -r -a SSH <<<"$WIN11_SSH"
SSH+=(-o BatchMode=yes -o ServerAliveInterval=30 -o LogLevel=ERROR)

rev=$(git -C "$tree" rev-parse --short HEAD)
src_tree=$(git -C "$tree" rev-parse 'HEAD^{tree}')
lock_blob=$(git -C "$tree" rev-parse HEAD:package-lock.json) || die "HEAD 里没有 package-lock.json"
[ -z "$(git -C "$tree" status --porcelain --untracked-files=no)" ] || echo "win-vitest: 工作树有没提交的改动，只带 HEAD（$rev）"

out="$tree/.build/win-vitest"
mkdir -p "$out" && rm -f "$out/report.json" "$out/vitest.log"

# 虚拟机上只有一个工作目录 ⇒ 同一时刻只跑一趟。
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/win-vitest.lock"
flock -n 9 || { echo "win-vitest: 另一趟在跑，排队"; flock 9; }

node_ver=$(curl -fsS https://nodejs.org/dist/index.json |
  python3 -c 'import json,sys; print(next(x["version"] for x in json.load(sys.stdin) if x["version"].startswith("v22.")))') ||
  die "取不到 node 22 的最新版本号"
git_url=$(curl -fsS https://api.github.com/repos/git-for-windows/git/releases/latest |
  python3 -c 'import json,sys; print(next(a["browser_download_url"] for a in json.load(sys.stdin)["assets"] if a["name"].startswith("PortableGit-") and a["name"].endswith("-64-bit.7z.exe")))') ||
  git_url=""  # 只有虚拟机上还没装 git 时才用到
nm_key="$lock_blob $node_ver"
py_ver=3.13.16

# 远端脚本以 -EncodedCommand 送进 PowerShell 5.1（UTF-16LE base64），不经命令行转义。
remote_ps() {
  local enc
  enc=$(printf '%s' "$1" | iconv -f UTF-8 -t UTF-16LE | base64 -w0)
  "${SSH[@]}" "powershell -NoProfile -NonInteractive -EncodedCommand $enc"
}

PS_HEAD='
$ProgressPreference = "SilentlyContinue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$base = Join-Path $env:USERPROFILE "ccm-win-vitest"
$work = Join-Path $base "work"
'

t0=$(date +%s)
remote_ps "$PS_HEAD"'
$nodeVer = "'"$node_ver"'"
$node = Join-Path $base "node-$nodeVer"
New-Item -ItemType Directory -Force $base, $work | Out-Null
if (-not (Test-Path "$node\node.exe")) {
  "win-vitest: 装 node $nodeVer"
  $zip = Join-Path $base "node.zip"
  curl.exe -fsSL -o $zip "https://nodejs.org/dist/$nodeVer/node-$nodeVer-win-x64.zip"
  if ($LASTEXITCODE) { "node 下载失败"; exit 1 }
  tar.exe -xf $zip -C $base
  if ($LASTEXITCODE) { "node 解包失败"; exit 1 }
  Rename-Item (Join-Path $base "node-$nodeVer-win-x64") $node
  Remove-Item $zip
  Get-ChildItem $base -Directory -Filter "node-v*" | Where-Object FullName -ne $node | Remove-Item -Recurse -Force
}
if (-not (Test-Path "$base\git\bin\git.exe")) {
  "win-vitest: 装 PortableGit"
  if (-not "'"$git_url"'") { "取不到 PortableGit 的下载地址"; exit 1 }
  $exe = Join-Path $base "portablegit.7z.exe"
  curl.exe -fsSL -o $exe "'"$git_url"'"
  if ($LASTEXITCODE) { "PortableGit 下载失败"; exit 1 }
  Start-Process -Wait -FilePath $exe -ArgumentList "-y", "-o$base\git"
  Remove-Item $exe
  if (-not (Test-Path "$base\git\bin\git.exe")) { "PortableGit 解包失败"; exit 1 }
}
if (-not (Test-Path "$base\python\python3.exe")) {
  "win-vitest: 装 python '"$py_ver"'"
  $zip = Join-Path $base "python.zip"
  curl.exe -fsSL -o $zip "https://www.python.org/ftp/python/'"$py_ver/python-$py_ver"'-embed-amd64.zip"
  if ($LASTEXITCODE) { "python 下载失败"; exit 1 }
  New-Item -ItemType Directory -Force "$base\python" | Out-Null
  tar.exe -xf $zip -C "$base\python"
  if ($LASTEXITCODE) { "python 解包失败"; exit 1 }
  Remove-Item $zip
  Copy-Item "$base\python\python.exe" "$base\python\python3.exe"
}
Get-ChildItem $work -Force | Where-Object Name -ne "node_modules" | Remove-Item -Recurse -Force
' || die "虚拟机上备工具 / 清工作目录失败"

git -C "$tree" rev-list --objects "$src_tree" | git -C "$tree" pack-objects -q --window=0 --stdout |
  "${SSH[@]}" '$env:Path = "$env:USERPROFILE\ccm-win-vitest\git\bin;" + $env:Path; cd "$env:USERPROFILE\ccm-win-vitest\work"; git init -q; git index-pack --stdin | Out-Null; git read-tree '"$src_tree"'; git checkout-index -a -f; exit $LASTEXITCODE' ||
  die "源码没传过去"
(cd "$tree" && bash tests/scripts/tree-facts.sh >/dev/null) || die "本机算不成树况（tree-facts.sh）"
tar -C "$tree" -cf - .ccm-tree |
  "${SSH[@]}" 'tar.exe -xf - -C "$env:USERPROFILE\ccm-win-vitest\work"; exit $LASTEXITCODE' ||
  die "树况没传过去"
t1=$(date +%s)

remote_ps "$PS_HEAD"'
$env:Path = (Join-Path $base "node-'"$node_ver"'") + ";" + (Join-Path $base "git\bin") + ";" + (Join-Path $base "python") + ";" + $env:Path
Set-Location $work
$key = "'"$nm_key"'"
$keyFile = Join-Path $base "node_modules.key"
$old = if (Test-Path $keyFile) { (Get-Content $keyFile -Raw).Trim() } else { "" }
if ($old -ne $key -or -not (Test-Path "node_modules")) {
  "win-vitest: npm ci"
  if (Test-Path $keyFile) { Remove-Item $keyFile }
  npm.cmd ci --no-audit --no-fund
  if ($LASTEXITCODE) { "npm ci 失败"; exit 3 }
  Set-Content -Path $keyFile -Value $key -Encoding Ascii
} else { "win-vitest: lock 没变，复用 node_modules" }
"win-vitest: node " + (node --version) + "  vitest run"
$outDir = Join-Path $base "out"
if (Test-Path $outDir) { Remove-Item $outDir -Recurse -Force }
New-Item -ItemType Directory $outDir | Out-Null
node node_modules\vitest\vitest.mjs run --reporter=default --reporter=json "--outputFile.json=$outDir\report.json"
exit $LASTEXITCODE
' 2>&1 | tee "$out/vitest.log"
rc=${PIPESTATUS[0]}
t2=$(date +%s)

"${SSH[@]}" 'tar.exe -cf - -C "$env:USERPROFILE\ccm-win-vitest\out" .' 2>/dev/null | tar -xf - -C "$out" 2>/dev/null

echo "win-vitest: $rev · 备工具与传源码 $((t1 - t0))s · 装依赖与跑 vitest $((t2 - t1))s · 日志 $out/vitest.log"
[ "$rc" -ne 3 ] || { echo "WIN-VITEST: 红 （没跑到 vitest，看日志）"; exit 1; }
red=""
if [ -s "$out/report.json" ]; then
  red=$(python3 - "$out/report.json" <<'PY'
import json, re, sys
r = json.load(open(sys.argv[1], encoding="utf-8"))
for t in r.get("testResults", []):
    if t.get("status") == "failed":
        print(re.split(r"[\\/]work[\\/]", t["name"], maxsplit=1)[-1].replace("\\", "/"))
PY
)
fi
if [ "$rc" -eq 0 ] && [ -s "$out/report.json" ] && [ -z "$red" ]; then
  echo "WIN-VITEST: 绿"
elif [ -n "$red" ]; then
  echo "WIN-VITEST: 红 $(echo "$red" | sort -u | tr '\n' ' ')"
  exit 1
else
  echo "WIN-VITEST: 红 （vitest 退出码 $rc、没有红的文件，看日志）"
  exit 1
fi
