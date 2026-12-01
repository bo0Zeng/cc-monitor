#!/usr/bin/env bash
# 用法（用户手敲）：在本仓任一棵树里 `bash tests/scripts/push-candidate.sh <发版名> [--rerun <原因>]`
#   推的是发版分支 w8/<名>：合并工作树的头压成的一个提交、父是 origin/main（做法见 src/doc/RELEASING.md §2）
#   ① w8/<名> 强推到 origin/next（候选分支；ci.yml 只在它上面跑，不打标签、不发版）
#   ② 用 gh 等这一提交在 next 上的那一趟 CI 跑完（next 早已是它 ⇒ 推送不起新 run：已绿的直接认；没绿的不自己重跑 ——
#      偶发红被重跑抹掉就没人知道：带 `--rerun <原因>` 才 `gh run rerun --failed` 再等，重跑之前把首趟结论 · 红的 job 名与链接 ·
#      原因接着记进那个提交的 git notes `refs/notes/ccm-push-rerun`（几棵树共用、不推远端；`git notes --ref=ccm-push-rerun show <提交>` 看）；
#      没带 ⇒ 印红的 job、退 1、main 不动；原因为空 ⇒ 拒）
#   ③ 全部 job 绿（照改到的路径没起的 job 记 skipped，也算过）⇒ 主仓 main `merge --ff-only w8/<名>` 并推 origin main；
#      有红 ⇒ 停下，打印红的 job、链接与失败日志落在哪；main 不动。main 上不再跑 CI（ci.yml 只认 next：同一个提交不白跑第二遍）。
# 主仓 = 这个仓的主工作树（`git worktree list` 的第一棵），它一直在 main 上，脚本不切分支。
# 私人扫描（要推的那一段提交的说明与改动）：私人词表与扫描脚本都不进仓，只认 PATH 上的 private-scan.sh；找不到 ⇒ 拒推。
# 依赖漏洞判据（`dep-advisories.mjs`，问 OSV）：判的是 w8/<名> 那个提交里的锁；红或判不了 ⇒ 拒推。
# 本机门禁记录：w8/<名> 那个提交上的记录够不够推，只问 `gate-affected.sh --recorded <提交> --check-push`（记录的格式与判法只住那一处；
#   补丁档要记着跑过的格、基是往前最近的标签）；它退非 0 ⇒ 拒推。它印的 Win11 真机手测要不要照转。
# 环境变量（一般不用设）：PUSH_FIND_MIN 每一趟等 run 出现的分钟数（默认 10）· PUSH_WAIT_MIN 每一趟等跑完的分钟数（默认 60）·
#   GATE_STATE_DIR 失败日志落在它下面的 logs/（默认 ${XDG_RUNTIME_DIR:-/tmp}/cc-monitor-gate）。
set -euo pipefail
case "${1:-}" in -h|--help) sed -n '2,17p' "$0"; exit 0 ;; esac
name=${1:?用法：bash tests/scripts/push-candidate.sh <发版名> [--rerun <原因>]（推的是 w8/<名>）}
shift
rerun_why= rerun_asked=
case "${1:-}" in
  '') ;;
  --rerun)
    [ $# -ge 2 ] || { echo "push: --rerun 后面要写原因" >&2; exit 2; }
    rerun_asked=1 rerun_why=$2
    [ -n "${rerun_why//[[:space:]]/}" ] || { echo "push: --rerun 的原因是空的 —— 写清为什么重跑（偶发 · 外部服务 · …）再来" >&2; exit 2; }
    [ $# -eq 2 ] || { echo "push: 多余的参数：${*:3}" >&2; exit 2; } ;;
  *) echo "push: 不认得的参数：$*（用法：push-candidate.sh <发版名> [--rerun <原因>]）" >&2; exit 2 ;;
esac
br="w8/$name"
scan=$(command -v private-scan.sh) \
  || { echo "push: PATH 上没有 private-scan.sh —— 要推的提交扫不了私人标识，不推；扫描脚本放上 PATH 再来" >&2; exit 1; }
find_min=${PUSH_FIND_MIN:-10}; wait_min=${PUSH_WAIT_MIN:-60}
logdir=${GATE_STATE_DIR:-${XDG_RUNTIME_DIR:-/tmp}/cc-monitor-gate}/logs
here=$(cd "$(dirname "$0")" && pwd)
main_tree=$(git worktree list --porcelain 2>/dev/null | sed -n '1s/^worktree //p')
[ -n "$main_tree" ] || { echo "push: 不在本仓的任一棵树里（git worktree list 没出主工作树）" >&2; exit 1; }
cd "$main_tree"

die() { echo "push: $*" >&2; exit 1; }
[ "$(git symbolic-ref --short HEAD 2>/dev/null)" = main ] || die "主仓不在 main 上（脚本不切分支），先回 main 再来"
sha=$(git rev-parse --verify --quiet "$br^{commit}") || die "没有分支 $br"
git merge-base --is-ancestor main "$sha" || die "$br 不是 main 的快进（照 RELEASING.md §2 在发版树里以 origin/main 为父重压一次）"
git fetch -q origin main
git merge-base --is-ancestor origin/main "$sha" || die "$br 不是 origin/main 的快进（远端 main 动过，照 RELEASING.md §2 在发版树里以新的 origin/main 为父重压）"
gh auth status >/dev/null 2>&1 || die "gh 没登录（gh auth status）"
# 本机门禁：CI 盖不到的格（tmux-default · 无网与私有 /tmp 下的 e2e · rotation-500 …）只有本机跑；这一提交要有 gate-affected 绿过的记录。
said=$(bash "$here/gate-affected.sh" --recorded "$sha" --check-push) \
  || die "本机门禁记录不够推（$br）：$said；main 没动"
[ -z "$said" ] || printf 'push: %s\n' "$said"
# 要推出去的这一段提交：说明与改动里不许有私人标识（树里干净不够——旧提交里的会跟着历史出去）
bash "$scan" --history "origin/main..$sha" || die "要推的提交历史里有私人标识（见上）；main 没动"
node "$here/dep-advisories.mjs" --root "$main_tree" --rev "$sha" || die "依赖漏洞判据没过（见上：红 ⇒ 升锁或登记豁免，判不了 ⇒ OSV 问不到）；main 没动"
short=${sha:0:9}

# <分支> 上 ci.yml 对 $sha 的 push run，新的在前，一行一个 id。
ci_runs() {
  gh run list --workflow ci.yml --branch "$1" --commit "$sha" --event push --json databaseId -q '.[].databaseId' 2>/dev/null || true
}

# 推 <分支> 之前调：记下远端 <分支> 此刻指哪个提交、这个提交在它上面已有哪几趟 run（推完只认更新的那一趟）。
ci_before() {
  ci_was=$(git ls-remote origin "refs/heads/$1" | cut -f1)
  ci_old=$(ci_runs "$1")
}

# 等 <分支> 上 ci.yml 对 $sha 的那一趟 push 跑完；全部 job 绿 ⇒ 返回 0，否则印红的 job · 链接 · 失败日志并返回 1。
#   推之前远端 <分支> 已经是 $sha ⇒ 那一推是空操作、GitHub 不起新 run：认它上面最新的那一趟，绿的直接认，
#   跑完没绿的：带了 --rerun ⇒ 先记 ccm-push-rerun、再 `gh run rerun --failed` 等重跑那一次，没带 ⇒ 带着 <没动的话> 退；否则只等 ci_before 之后新出现的那一趟（同一提交在这个分支上的旧 run 不算）。
# 找不到 run / 等超时 ⇒ 带着 <没动的话> 直接退。
wait_ci() {
  local branch=$1 untouched=$2 run= url st last= t_end jobs concl red log id attempt
  if [ "$ci_was" = "$sha" ]; then
    run=$(printf '%s\n' "$ci_old" | sed -n '1p')
    [ -n "$run" ] || die "$branch 早已是 $short，却查不到它的 CI run；$untouched。看 GitHub Actions 页面"
    st=$(gh run view "$run" --json status,conclusion -q '"\(.status) \(.conclusion)"')
    case "$st" in
      "completed success") echo "push: $branch 早已是 $short，它那一趟 CI（run $run）已全绿，直接认它" ;;
      completed\ *)
        url=$(gh run view "$run" --json url -q .url)
        red=$(gh run view "$run" --json jobs -q '.jobs[] | "\(.conclusion)\t\(.name)\t\(.url)"' \
          | awk -F'\t' 'NF && $1 != "success" && $1 != "skipped"')
        echo "push: $branch 早已是 $short，它那一趟 CI（run $run）结论 ${st#completed }：$url"
        printf '%s\n' "${red:-（job 清单是空的）}" | awk -F'\t' '{ printf "  %-10s %s\n             %s\n", $1, $2, $3 }'
        [ -n "$rerun_asked" ] \
          || die "不自己重跑（偶发红被重跑抹掉就没人知道）：看过红的是什么，要重跑就带 --rerun '<原因>' 再敲一次；$untouched"
        git notes --ref=ccm-push-rerun append -F - "$sha" <<EOF || die "重跑记录写不进 git notes（refs/notes/ccm-push-rerun）；$untouched"
run $run 首趟 ${st#completed } $url
$(printf '%s\n' "$red" | awk -F'\t' 'NF { print $1 " " $2 " " $3 }')
原因 $rerun_why
EOF
        echo "push: 重跑记录记在 $short 上（git notes --ref=ccm-push-rerun show $short）⇒ 重跑没绿的 job"
        attempt=$(gh run view "$run" --json attempt -q .attempt)
        gh run rerun "$run" --failed || die "重跑 run $run 没起来；$untouched"
        t_end=$(( SECONDS + find_min * 60 ))
        until [ "$(gh run view "$run" --json attempt -q .attempt 2>/dev/null || echo "$attempt")" -gt "$attempt" ]; do
          [ "$SECONDS" -lt "$t_end" ] || die "等了 $find_min 分钟还没看到 run $run 的重跑；$untouched"
          sleep 15
        done ;;
      *) echo "push: $branch 早已是 $short，它那一趟 CI（run $run）还在跑，等它" ;;
    esac
  else
    echo "push: 等 CI（ci.yml · $branch · $short）出现…"
    t_end=$(( SECONDS + find_min * 60 ))
    while :; do
      for id in $(ci_runs "$branch"); do
        printf '%s\n' "$ci_old" | grep -qx "$id" || { run=$id; break; }
      done
      [ -n "$run" ] && break
      [ "$SECONDS" -lt "$t_end" ] || die "等了 $find_min 分钟还没看到 CI run（$branch @ $short）；$untouched。看 GitHub Actions 页面"
      sleep 15
    done
  fi
  url=$(gh run view "$run" --json url -q .url)
  echo "push: CI run $run（$branch）  $url"
  t_end=$(( SECONDS + wait_min * 60 ))
  while :; do
    st=$(gh run view "$run" --json status,conclusion,jobs \
          -q '"\(.status) \(.conclusion) \([.jobs[] | select(.status == "completed")] | length)/\(.jobs | length)"' 2>/dev/null || echo "? ? ?")
    [ "$st" != "$last" ] && { echo "push:   $(date +%H:%M:%S)  $st（状态 结论 跑完的 job/全部）"; last=$st; }
    case "$st" in completed\ *) break ;; esac
    [ "$SECONDS" -lt "$t_end" ] || die "等 $branch 上的 CI 等了 $wait_min 分钟还没跑完；$untouched。$url"
    sleep 30
  done
  jobs=$(gh run view "$run" --json jobs -q '.jobs[] | "\(.conclusion)\t\(.name)\t\(.url)"')
  concl=$(gh run view "$run" --json conclusion -q .conclusion)
  red=$(printf '%s\n' "$jobs" | awk -F'\t' 'NF && $1 != "success" && $1 != "skipped"')
  if [ "$concl" = success ] && [ -z "$red" ] && [ -n "$jobs" ]; then
    echo "push: $branch 上的 CI 全绿（$(printf '%s\n' "$jobs" | wc -l) 个 job）"
    return 0
  fi
  mkdir -p "$logdir"; log="$logdir/push-$name-$branch-$run.log"
  gh run view "$run" --log-failed > "$log" 2>&1 || true
  echo
  printf '%s\n' "${red:-（job 清单是空的）}" | awk -F'\t' '{ printf "  %-10s %s\n             %s\n", $1, $2, $3 }'
  echo "  失败日志：$log（gh run view $run --log-failed）"
  echo "  整趟：$url（run 结论 $concl）"
  return 1
}

echo "push: $br @ $short → origin/next（强推）"
ci_before next
git push --force origin "$sha:refs/heads/next"
wait_ci next "main 没动" || { echo "PUSH: 红 —— CI 在 next @ $short 上没全绿，main 没动"; exit 1; }

echo "push: main 快进到 $br"
git merge --ff-only "$br"
git push origin main
echo "PUSH: OK —— main = $short（CI 在 next 上全绿）"
