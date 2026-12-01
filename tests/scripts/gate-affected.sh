#!/usr/bin/env bash
# 跑门禁的唯一入口。默认按改动挑格：`git diff --name-only <基>...HEAD` 改到的路径 → 受影响的格（映射表 tests/scripts/gate-affected/map，
#   理由逐行写在表里）＋ 恒跑的便宜格，用 gate.sh 的 GATE_ONLY 跑，再跑私人扫描。表不认识的路径 ⇒ 整趟退回全量（同 --full）。
# 用法：在干净的树里 `bash tests/scripts/gate-affected.sh [--base <ref>] [--trust-ci | --full] [--dry-run]`
#   --base <ref>  跟谁比（取 merge-base，只算这棵树自己的改动）；不给 ⇒ base.sh 那一个：分支上游，没设就 origin/main
#   --trust-ci    合并工作树推候选分支 next 之前用（push-candidate.sh 推 next、等 CI 全绿才快进 main）：CI 会跑的格这一趟不跑，只跑
#                 恒跑的便宜格 ＋ 被改到的、本机才有的格（muslbuild 等）＋ @keep-local 那几格 ＋ 被改到被测对象的 e2e 套件（逐套现算）
#   --full        全量（打发版标签前那一趟）：不挑格，gate.sh 每一格跑一遍；末行 `AFFECTED: OK` 即 `GATE: OK`，才打标签
#   --patch       补丁版（package.json 的版本末位 > 0）打标签前那一趟：基 ＝ 父提交往前最近的 v* 标签（prev_tag）。从它往前逐个标签看记录：
#                 记着 patch ⇒ 数一个、接着往前；记着 full ⇒ 底找到了；两样都没有 ⇒ 链断了，拒（退 2，用 --full）。
#                 末位是 0（次版本及以上）、或底之后已连着 PATCH_RUN_MAX 个补丁版 ⇒ 自己升成 --full；表不认识的路径同样整趟全量。
#                 绿了记 `patch` 与 `patch-cells <基的标签> <格…>`；升成全量的记 `full`。打标签那一步认 full 或 patch
#   --dry-run     只印计划，不跑
#   --recorded <rev>  不跑门禁，只印这个提交上记过的本机门禁记录（一行一种：full · patch · trust-ci · affected · none）
#   --recorded <rev> --check-push  这份记录够不够推（push-candidate.sh 只看它的退码）：有 trust-ci · affected · patch · full 之一；
#                 有 patch、没有 full 时 patch-cells 的标签要等于 <rev> 的 prev_tag。够 ⇒ 退 0、印 Win11 那一行；不够 ⇒ 退 1、说为什么
# 本机门禁记录：末行 `AFFECTED: OK` 时，在这一趟判的提交（HEAD，树是干净的）上记一条 git notes（引用 refs/notes/ccm-gate）：
#   `<种> AFFECTED: OK` · 补丁档另记 `patch-cells <基的标签> <格…>` · `win11 要 <路径>` / `win11 不要`（Win11 真机手测要不要，plan.py 判）。
#   记录只经本脚本读写；notes 是仓内引用，几棵工作树共用、不推远端；push-candidate.sh 推之前核它，打发版标签前核 full 或 patch。
# 规矩：工作树必须干净；经 heavy.sh 跑（它摘掉会话继承来的变量，表在 session-vars，并把整趟放进自己的 systemd scope、封顶内存）；
#   排门禁锁；拿到锁后负载高就串跑，判定在 gate.sh 的 `gate_serial_by_load`（交给 heavy.sh 的命令里不能有 `$`：systemd 先把它展开成空串）。
# 门禁锁 · 槽位在 GATE_STATE_DIR（默认 ${XDG_RUNTIME_DIR:-/tmp}/cc-monitor-gate，几棵树共用一把锁）。
# 私人扫描：私人词表与扫描脚本都不进仓，只认 PATH 上的 private-scan.sh；找不到 ⇒ 开跑前就停（没判的不许说绿）。
# 挑格跑的裁决是 PARTIAL（不许拿它出货）；全量的才可能是 GATE: OK。
# 计划另存 .build/gate-affected-plan.txt。末行：`AFFECTED: OK …` / `AFFECTED: 红 …`。
set -uo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
GATE_NOTES=refs/notes/ccm-gate
# 一个提交上记的整份本机门禁记录（没有 ⇒ 空）。
record_of() { git notes --ref="$GATE_NOTES" show "$1^{commit}" 2>/dev/null; }
# 记录里绿过的种类，一行一种。
kinds_of() { record_of "$1" | sed -n 's/^\([a-z-]*\) AFFECTED: OK$/\1/p'; }
# 一个提交往前最近的 v* 标签（从父提交起找，不认它自己身上的）：补丁档的基、推送核 patch-cells 都用它。
prev_tag() { git describe --tags --abbrev=0 --match 'v[0-9]*' "$1^" 2>/dev/null; }
if [ "${1:-}" = --recorded ]; then
  rev=$(git rev-parse --verify --quiet "${2:?--recorded 要一个提交}^{commit}") || { echo "gate-affected: 没有提交 $2" >&2; exit 2; }
  [ "${3:-}" = --check-push ] || { kinds_of "$rev"; exit 0; }
  kinds=$(kinds_of "$rev")
  grep -qxE 'trust-ci|affected|patch|full' <<< "$kinds" \
    || { echo "${rev:0:9} 上没有本机门禁绿过的记录 —— 先在发版树里跑 bash tests/scripts/gate-affected.sh --patch（或 --full · --trust-ci）"; exit 1; }
  if grep -qx patch <<< "$kinds" && ! grep -qx full <<< "$kinds"; then
    want=$(prev_tag "$rev") || { echo "${rev:0:9} 记着补丁档，可它往前找不到 v* 标签"; exit 1; }
    got=$(record_of "$rev" | sed -n 's/^patch-cells \([^ ]*\).*/\1/p' | tail -1)
    [ -n "$got" ] || { echo "${rev:0:9} 的补丁档记录里没有跑过哪几格（patch-cells）—— 重跑 --patch"; exit 1; }
    [ "$got" = "$want" ] \
      || { echo "${rev:0:9} 的补丁档记录基是 $got，可它往前最近的标签是 $want —— 重跑 --patch"; exit 1; }
  fi
  record_of "$rev" | sed -n 's/^win11 \(.*\)$/Win11 真机手测：\1/p'
  exit 0
fi
state=${GATE_STATE_DIR:-${XDG_RUNTIME_DIR:-/tmp}/cc-monitor-gate}
base_ref=; trust=; dry=; full=; patch=
PATCH_RUN_MAX=5
while [ $# -gt 0 ]; do
  case "$1" in
    --base) base_ref=${2:?--base 要一个 ref}; shift 2 ;;
    --trust-ci) trust=--trust-ci; shift ;;
    --full) full=1; shift ;;
    --patch) patch=1; shift ;;
    --dry-run) dry=1; shift ;;
    -h|--help) sed -n '2,23p' "$0"; exit 0 ;;
    *) echo "gate-affected: 不认识的参数 $1" >&2; exit 2 ;;
  esac
done
[ -n "$full" ] && [ -n "$trust" ] && { echo "gate-affected: --full 与 --trust-ci 只能二选一" >&2; exit 2; }
[ -n "$patch" ] && { [ -n "$full$trust$base_ref" ] && { echo "gate-affected: --patch 不跟 --full · --trust-ci · --base 一起用" >&2; exit 2; }; }
[ -n "$dry" ] || scan=$(command -v private-scan.sh) \
  || { echo "gate-affected: PATH 上没有 private-scan.sh —— 私人扫描判不了，门禁不能说绿；扫描脚本放上 PATH 再来"; exit 2; }
root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2

if [ -n "$(git status --porcelain --untracked-files=normal)" ]; then
  echo "gate-affected: 工作树不干净 —— 门禁判的是盘上这棵树，挑格按的是提交过的改动；先提交（或 stash）再跑"
  git status --short | head -10; exit 2
fi
head_sha=$(git rev-parse HEAD) || exit 2
# 树况（tree-facts.sh）：交给调度之前在本机写好，派到编译机的格（那里没有 .git）只读它；plan.py 的文件清单也读它
bash "$HERE/tree-facts.sh" >/dev/null || exit 2
if [ -n "$patch" ]; then
  ver=$(sed -n 's/^  "version": *"\([^"]*\)".*/\1/p' package.json | head -1)
  if [ -z "$ver" ] || [ "${ver##*.}" = 0 ]; then
    echo "gate-affected: --patch：版本 ${ver:-（package.json 里读不到）} 末位不是补丁号 ⇒ 次版本及以上整趟全量"; full=1; patch=
  else
    prev=$(prev_tag HEAD) || { echo "gate-affected: --patch 找不到上一个 v* 标签 —— 用 --full"; exit 2; }
    # 从上一个标签往前找底：记着 patch 的数一个，记着 full 的就是底，两样都没有 ⇒ 链断了
    run=0; t=$prev
    while :; do
      k=$(kinds_of "$t")
      if grep -qx full <<< "$k"; then break
      elif grep -qx patch <<< "$k"; then run=$((run + 1))
      else echo "gate-affected: --patch：$t 的提交上没有 full 也没有 patch 记录，补丁档没有底 —— 用 --full"; exit 2; fi
      t=$(prev_tag "$t") || { echo "gate-affected: --patch：往前找不到记着 full 的标签，补丁档没有底 —— 用 --full"; exit 2; }
    done
    if [ "$run" -ge "$PATCH_RUN_MAX" ]; then
      echo "gate-affected: --patch：上一次全量（$t）之后已连着 $run 个补丁版（到 $PATCH_RUN_MAX 就全量一回）⇒ 整趟全量"; full=1; patch=
    else
      base_ref=$prev
    fi
  fi
fi
mkdir -p .build "$state"
plan_file=.build/gate-affected-plan.txt
if [ -n "$full" ]; then
  { echo "gate-affected 计划 —— HEAD $(git log --oneline -1 | cut -c1-70)"
    echo "  --full：不挑格，gate.sh 每一格跑一遍"
    echo "PLAN-MODE: full"
    echo "PLAN-WIN11: 要 （全量）"; } > "$plan_file"
  cat "$plan_file"
else
  if [ -n "$base_ref" ]; then
    base=$(git merge-base HEAD "$base_ref") || { echo "gate-affected: 找不到 $base_ref 与 HEAD 的 merge-base"; exit 2; }
  else
    line=$(bash "$HERE/base.sh") || { echo "gate-affected: 找不到起点（没有上游 · origin/main · main）—— 用 --base 指一个，或 --full"; exit 2; }
    base=${line%% *}; base_ref=${line#* }
  fi
  { echo "gate-affected 计划 —— HEAD $(git log --oneline -1 | cut -c1-70)"
    echo "  基：$base_ref @ $(git log --oneline -1 "$base" | cut -c1-60)（$(git rev-list --count "$base..HEAD") 个提交）${trust:+ · --trust-ci}"
    git -c core.quotepath=false diff --name-status -M "$base...HEAD" | python3 "$HERE/gate-affected/plan.py" . --base "$base" $trust
  } > "$plan_file"; prc=$?
  cat "$plan_file"
  [ $prc -eq 0 ] || { echo "AFFECTED: 红 —— 挑格那一步停了（映射表与 gate.sh 对不上，见上）"; exit 2; }
fi
mode=$(sed -n 's/^PLAN-MODE: //p' "$plan_file"); cells=$(sed -n 's/^PLAN-CELLS: //p' "$plan_file")
win11=$(sed -n 's/^PLAN-WIN11: //p' "$plan_file")
[ -n "$dry" ] && exit 0

# 每路 cargo 并行数：几十棵树同时编时，一路多给 job 只是多占内存、抢别人的时间片。
jobs=$(bash "$HERE/cargo-jobs.sh")
fails=()

echo; echo "── 门禁（$( [ "$mode" = full ] && echo 全量 || echo "GATE_ONLY $(echo $cells | wc -w) 格")）"
if [ "$mode" = full ]; then only_env=()
else only_env=(GATE_ONLY="$cells"); fi
# 门禁锁在本机拿、不写进交出去的命令；`-o`：锁的描述符不进门禁 —— 门禁格起的长命进程（模拟器 · adb 一类）
#   不带着它，不然它活多久后来的门禁就排多久（11-15 那趟起的模拟器与 adb 攥着锁，11-17 两趟全量白等两小时余）。
lock=(flock -o "$state/gate.lock")
if command -v devsched >/dev/null 2>&1; then
  # 交开发调度分段派：清单是 gate.sh --segs 印的（编译机上跑得了的那一段 · 那几格只本机的那一段，名单只住 gate.sh），
  #   不再把整条门禁交出去（编译机上没有 Windows · musl · 安卓目标与模拟器，整条派出去那几格必红）。
  #   在调度的一趟作业里（被套进了 `devsched -- …`）也照样交：调度当场退 2、说直接敲、别套。
  segs="$state/gate-segs.$$"
  env "${only_env[@]}" bash tests/scripts/gate.sh --segs > "$segs" || fails+=("门禁（印不出分段清单）")
  [ -s "$segs" ] && { env CARGO_BUILD_JOBS="$jobs" GATE_STATE_DIR="$state" \
    "${lock[@]}" bash "$HERE/session-scrub.sh" devsched --segs "$segs" || fails+=("门禁"); }
  rm -f -- "$segs"
else
  # 没有开发调度（CI 一类）：门禁放进自己的 systemd scope（heavy.sh），内存吃紧时只杀这一份（10-10 14:53）。
  env CARGO_BUILD_JOBS="$jobs" "${only_env[@]}" GATE_STATE_DIR="$state" HEAVY_MEM_HIGH=18G HEAVY_MEM_MAX=22G \
    "${lock[@]}" bash "$HERE/heavy.sh" bash tests/scripts/gate.sh || fails+=("门禁")
fi

echo; echo "── 私人扫描"
bash "$scan" . || fails+=("私人扫描")

echo
if [ ${#fails[@]} -eq 0 ]; then
  # 本机门禁记录：判的是 HEAD 那个提交（开跑前树是干净的；跑完再核一次，半路有人改了树就不记）。
  kind=$mode; [ "$mode" != full ] && [ -n "$trust" ] && kind="trust-ci"
  [ "$mode" != full ] && [ -n "$patch" ] && kind="patch"
  rec="$kind AFFECTED: OK"
  [ "$kind" = patch ] && rec+=$'\n'"patch-cells $base_ref $cells"
  rec+=$'\n'"win11 ${win11:-要 （计划没说）}"
  if [ "$(git rev-parse HEAD)" = "$head_sha" ] && [ -z "$(git status --porcelain --untracked-files=normal)" ] \
     && git notes --ref="$GATE_NOTES" append -m "$rec" "$head_sha" 2>/dev/null; then
    echo "gate-affected: 记下本机门禁记录 —— ${head_sha:0:9} 上 $kind AFFECTED: OK（git notes $GATE_NOTES）"
  else
    echo "gate-affected: ⚠ 本机门禁记录没记下（HEAD 或工作树在门禁跑的时候变了，或 git notes 写不进）—— push-candidate.sh 会拒推这一提交"
  fi
  if [ "$mode" = full ]; then echo "AFFECTED: OK —— 全量，GATE: OK（可以出货的那种）"
  else echo "AFFECTED: OK —— 挑出的 $(echo $cells | wc -w) 格全绿（PARTIAL，不是出货用的 GATE: OK${trust:+；推送走 push-candidate.sh：先推 next、CI 全绿才快进 main}）"; fi
  exit 0
else echo "AFFECTED: 红 —— ${fails[*]}"; exit 1; fi
